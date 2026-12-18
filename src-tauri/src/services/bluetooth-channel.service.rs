//! The Bluetooth channel uses one shared managed `PeerLink`.
//! Plain identify frames and iroh share that owner and its scoped channels.
//! Independent incoming attempts reach Fini's existing pairing and session checks.
//! The iroh endpoint has no IP transports or relay.
//!
//! Native lifecycle and crossed BLE attempts belong to the core;
//! application eligibility, trust, channel switches and delivery belong to Fini.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use async_trait::async_trait;
// The driver of a desktop system: BlueZ on Linux, WinRT on Windows.
use ble_gatt::datagram::DatagramConfig;
#[cfg(target_os = "linux")]
use ble_gatt::drivers::linux::LinuxDriver as DesktopDriver;
#[cfg(target_os = "windows")]
use ble_gatt::drivers::windows::WindowsDriver as DesktopDriver;
use ble_gatt::{
    Adapter, CharacteristicUuid, PeerAddress, PeerChannel, PeerLink, PeerLinkConfig, ServiceUuid,
};
use uuid::Uuid;

use crate::models::{Event, Identity};
use crate::repositories::{ChannelRepository, DeviceRepository};
use crate::services::channel_service::iroh_link::{IrohDataLink, PEER_ALPN, SYNC_ALPN};
use crate::services::channel_service::{
    ChannelKind, ChannelProblem, ChannelService, DataLink, LinkHandlerSlot, LinkHandlers,
};
use crate::services::event_bus_service::EventBus;
use crate::services::space_sync_service::rejected_by_peer;

#[path = "bluetooth-channel/adapter.rs"]
mod adapter;
#[path = "bluetooth-channel/advertiser.rs"]
mod advertiser;
#[path = "bluetooth-channel/data-link.rs"]
mod data_link;
#[path = "bluetooth-channel/scanner.rs"]
mod scanner;

pub use adapter::BluetoothAdapter;
pub use data_link::*;

pub use advertiser::Advertiser;
pub use scanner::AvailableDevice;
pub use scanner::Scanner;

use scanner::Purpose;

/// The Bluetooth channel. It owns the scan and what the scan heard, the
/// advertisement, the delivery retry schedule and the iroh endpoint over
/// Bluetooth.
pub struct BluetoothChannelService {
    identity: Identity,
    devices: Arc<DeviceRepository>,
    channels: Arc<ChannelRepository>,
    bus: Arc<EventBus>,
    /// This object, for the tasks it starts.
    me: Weak<BluetoothChannelService>,
    handlers: LinkHandlerSlot,
    /// The one Bluetooth scan, the turns on the radio, and what the scan
    /// heard: the devices available for Add Device and the paired devices.
    pub(crate) scanner: Arc<Scanner>,
    /// What this device advertises over Bluetooth, and whether it does.
    pub(crate) advertiser: Arc<Advertiser>,
    /// When to search again for a paired device that a delivery search did
    /// not find.
    pub(crate) delivery: DeliverySchedule,
    /// The iroh endpoint and its `ble-gatt-iroh` transport, built on first
    /// use (`iroh_endpoint`).
    endpoint: tokio::sync::OnceCell<(iroh::Endpoint, ble_gatt_iroh::BleGattTransport)>,
    /// One managed BLE owner for plain frames and iroh.
    peer_link: tokio::sync::OnceCell<Arc<PeerLink>>,
    /// Stop work before draining the owners that already exist.
    stopping: tokio::sync::watch::Sender<bool>,
    initialization: tokio::sync::RwLock<()>,
    admission: std::sync::Mutex<()>,
    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    shutdown_result: tokio::sync::OnceCell<Result<(), String>>,
    /// Scoped pairing uses until each first session acquires the channel.
    pairing_links:
        std::sync::Mutex<std::collections::HashMap<String, (Uuid, iroh::EndpointId, PeerChannel)>>,
    /// When this device last rejected each paired device's session because
    /// the channel was off here (`note_refused`).
    refused_at: std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    other_version_peers: std::sync::Mutex<std::collections::HashSet<String>>,
}

/// When a delivery search does not find the device, the next one waits this
/// long, one step further each time and then the last step always: 1, 5 and
/// 15 minutes, then every 15 (ADR-0008 D12).
const DELIVERY_RETRY: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(15 * 60),
];

/// When the next delivery search is due after `misses` searches in a row
/// found nothing.
fn next_delivery_search(misses: usize, now: std::time::Instant) -> std::time::Instant {
    now + DELIVERY_RETRY[misses.saturating_sub(1).min(DELIVERY_RETRY.len() - 1)]
}

/// After the peer's gate rejects a session (its channel is off for this
/// pair), the next connection waits this long, also while the peer is heard.
/// The same wait as Network's `FAILURE_COOLDOWN`. The peer connects by
/// itself when it switches the channel on.
const REJECTED_WAIT_TIME: Duration = Duration::from_secs(30);

/// After a delivery search heard the peer but no connect to it finished,
/// the next search waits this long. Short: each connect is bounded by its
/// own timeout, so the retries do not run in a tight loop.
const FAILED_CONNECT_WAIT_TIME: Duration = Duration::from_secs(2);

/// How long the device with the higher device id waits for the peer's session
/// before it connects itself (`answers_first`). A connect and its handshake
/// took 1-5 s on hardware.
const ANSWER_FIRST_WAIT: Duration = Duration::from_secs(8);

/// Whether an exchange of the device that answers first waits
/// `ANSWER_FIRST_WAIT` before each connect (`peer_connected_first`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AnswerFirst {
    /// Wait for the peer's session first: the usual exchange.
    Wait,
    /// Connect at once: the peer is in its rejection wait and does not
    /// connect (`connect_once_after_switch_on`).
    Skip,
}

/// After a failed advertisement update, `run_server` tries again after this
/// wait, doubled after each failure in a row, up to
/// `ADVERTISING_RETRY_MAX_WAIT`.
const ADVERTISING_RETRY_WAIT: Duration = Duration::from_secs(1);
const ADVERTISING_RETRY_MAX_WAIT: Duration = Duration::from_secs(30);

/// The wait before the next advertisement update after `failed_updates`
/// failed updates in a row: 1, 2, 4, 8 and 16 s, then always 30 s.
fn advertising_retry_wait(failed_updates: u32) -> Duration {
    let doublings = failed_updates.saturating_sub(1).min(5);
    ADVERTISING_RETRY_WAIT
        .saturating_mul(1 << doublings)
        .min(ADVERTISING_RETRY_MAX_WAIT)
}

/// Per paired device: how many delivery searches in a row found nothing,
/// and when the next one is due; and until when a rejection stops the next
/// connection. In memory only, as ADR-0008 decided: a started app tries at
/// once.
pub struct DeliverySchedule {
    bus: Arc<EventBus>,
    schedule: std::sync::Mutex<std::collections::HashMap<String, (usize, std::time::Instant)>>,
    rejected_until: std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
}

impl DeliverySchedule {
    pub fn new(bus: Arc<EventBus>) -> Self {
        Self {
            bus,
            schedule: Default::default(),
            rejected_until: Default::default(),
        }
    }

    /// Tells the bus once `after` has passed: a search or a connection to
    /// the peer is due again (ADR-0008 D12).
    fn publish_due_after(&self, peer_id: &str, after: Duration) {
        let bus = self.bus.clone();
        let event = Event::ConnectChanged {
            peer_device_id: peer_id.to_string(),
            kind: ChannelKind::Bluetooth,
        };
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(after).await;
            bus.publish(event);
        });
    }

    /// Whether a delivery search for this device is due. A device that
    /// rejected a session recently is not. A device heard recently is
    /// otherwise always due: it is reached by one connection.
    pub fn delivery_due(&self, scanner: &Scanner, peer_id: &str) -> bool {
        let rejected = self.rejected_until.lock().is_ok_and(|rejected| {
            rejected
                .get(peer_id)
                .is_some_and(|until| std::time::Instant::now() < *until)
        });
        if rejected {
            return false;
        }
        if scanner.heard_recently(peer_id) {
            return true;
        }
        match self.schedule.lock() {
            Ok(schedule) => schedule
                .get(peer_id)
                .is_none_or(|(_, next)| std::time::Instant::now() >= *next),
            Err(_) => true,
        }
    }

    pub fn note_delivery_missed(&self, peer_id: &str) {
        let now = std::time::Instant::now();
        let next = match self.schedule.lock() {
            Ok(mut schedule) => {
                let misses = schedule.get(peer_id).map_or(0, |(misses, _)| *misses) + 1;
                let next = next_delivery_search(misses, now);
                schedule.insert(peer_id.to_string(), (misses, next));
                next
            }
            Err(_) => return,
        };
        self.publish_due_after(peer_id, next.saturating_duration_since(now));
    }

    /// The peer was heard, but no connect to it finished: the next search
    /// is due after `FAILED_CONNECT_WAIT_TIME`, and it is not a miss.
    pub fn retry_after_failed_connect(&self, peer_id: &str) {
        self.publish_due_after(peer_id, FAILED_CONNECT_WAIT_TIME);
    }

    /// The peer rejected a session: the next connection waits
    /// `REJECTED_WAIT_TIME`.
    pub fn record_rejected(&self, peer_id: &str) {
        if let Ok(mut rejected) = self.rejected_until.lock() {
            rejected.insert(
                peer_id.to_string(),
                std::time::Instant::now() + REJECTED_WAIT_TIME,
            );
        }
        self.publish_due_after(peer_id, REJECTED_WAIT_TIME);
    }

    /// The device was reached, or see `ChannelService::forget_failures`: the
    /// next delivery search is due at once. Also used when a pair is removed.
    pub fn forget_delivery_misses(&self, peer_id: &str) {
        if let Ok(mut schedule) = self.schedule.lock() {
            schedule.remove(peer_id);
        }
        if let Ok(mut rejected) = self.rejected_until.lock() {
            rejected.remove(peer_id);
        }
    }
}

/// Fini's own GATT service/characteristic for the datagram tier. Fixed, not
/// user-configurable: both sync peers must advertise/expect the same UUIDs
/// to find each other's service. Distinct from any third-party device's own
/// UUIDs — this is Fini-to-Fini only, the app-to-app case `ble-gatt`'s
/// ADR-0003 describes.
const FINI_BLE_SERVICE_UUID: &str = "b1e6a000-f101-4000-8000-00805f9b34fb";
const FINI_BLE_CHARACTERISTIC_UUID: &str = "b1e6a001-f101-4000-8000-00805f9b34fb";

/// Fini's service and characteristic, for dialling and scanning. What this
/// device advertises adds its identity: `Advertiser::advertised_config`.
fn datagram_config() -> DatagramConfig {
    DatagramConfig::new(
        ServiceUuid(Uuid::parse_str(FINI_BLE_SERVICE_UUID).expect("valid UUID literal")),
        CharacteristicUuid(
            Uuid::parse_str(FINI_BLE_CHARACTERISTIC_UUID).expect("valid UUID literal"),
        ),
    )
}

/// Four bytes of FNV-1a over the `device_id`.
///
/// FNV-1a specifically, and **not** `std::collections::hash_map::DefaultHasher`:
/// that one's output is explicitly not guaranteed stable across Rust
/// releases, so two peers built with different toolchains would compute
/// different fingerprints for the same device and never recognise each
/// other. FNV-1a is a fixed, published algorithm, so the value is stable
/// for as long as the `device_id` is.
///
/// Not a security boundary and not meant to be one: the TLS handshake
/// against the pinned key is, and this only decides which advertiser is
/// worth dialling. A collision costs one wasted dial that the handshake
/// then fails.
///
/// ADR-0006 records the privacy limit this carries: a stable value
/// broadcast continuously is trackable, which is why the rotating,
/// secret-derived form is the intended successor once pairing establishes
/// key material (issue #162).
pub fn fingerprint_of(device_id: &str) -> [u8; FINGERPRINT_LEN] {
    const FNV_OFFSET_BASIS: u32 = 0x811c_9dc5;
    const FNV_PRIME: u32 = 0x0100_0193;

    let mut hash = FNV_OFFSET_BASIS;
    for byte in device_id.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash.to_be_bytes()
}

/// Reads the fingerprint out of a discovered peer's manufacturer data, or
/// `None` for an advertiser that carries none -- a peer running a build
/// from before ADR-0006's slice 2, which must stay dialable rather than
/// being filtered out for being old.
fn advertised_fingerprint(manufacturer_payload: Option<&[u8]>) -> Option<[u8; FINGERPRINT_LEN]> {
    let payload = manufacturer_payload?;
    payload.get(1..1 + FINGERPRINT_LEN)?.try_into().ok()
}

pub(crate) const FINGERPRINT_LEN: usize = 4;

/// `0xFFFF` is the Bluetooth SIG's own reserved value for "manufacturer
/// specific data" used for testing and non-market purposes — the
/// appropriate choice for a private, unregistered app like Fini rather
/// than picking an arbitrary value that could collide with a real vendor's
/// company ID some other nearby scanner is specifically watching for.
const FINI_MANUFACTURER_ID: u16 = 0xFFFF;
/// Bit 0 of the manufacturer payload's first byte: whether this device is
/// currently in add-mode.
///
/// The payload used to be exactly this one byte, present only while in
/// add-mode. ADR-0006's slice 2 made it a five-byte record — one flags
/// byte then four fingerprint bytes — advertised always, because the
/// fingerprint is how a scanner tells which peer it has found.
///
/// The record travels in ble-gatt's fast advertisement
/// (`DatagramConfig::fast_advertisement_company`, ble-gatt ADR-0012 §2):
/// the endpoint, a hash of the readable metadata and these five bytes, under
/// `0xFFFF`, in the Android scan response. A scanner gets the five bytes
/// back under `0xFFFF` and lists the phone with no connection. The short
/// name no longer fits there; it comes from one read later. Windows sends
/// the fast advertisement in a publisher advertisement of its own, from
/// another address than its GATT server; the scanner joins the two after
/// one read. Linux cannot send it; scanners read its record.
/// A build before this change reads the fast advertisement as a wrong
/// record (accepted: the two pull requests ship together).
const ADD_MODE_FLAG_BYTE: u8 = 0x01;

/// The Bluetooth half of the held connections (2026-10-13: green is a live
/// connection):
///
/// - **Green**: a held session with the peer (`is_green`).
/// - **Search** is one coordinator (`Scanner`, ADR-0008 D13) serving every
///   purpose with a single scan:
///   - delivery: a paired device with Bluetooth on and no session is
///     searched for up to `SEARCH_WINDOW` and connected to as soon as it is
///     heard; a device not found is tried again after `DELIVERY_RETRY`
///     steps, until it appears;
///   - setup, while the setup dialog is open, finds the peer for the hello.
/// - **Session**: the held link goes to `SpaceSync::hold_session`.
///
/// Nothing scans when there is no reason to: every session held, no setup
/// -- the radio only advertises and listens for connections.
const SEARCH_WINDOW: Duration = Duration::from_secs(60);

/// Per-candidate cap for one connect inside a delivery search: an
/// advertiser that accepts the connection and never finishes the handshake
/// must not hold the whole window.
const CONNECT_CANDIDATE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long one scan window listens before the wanted devices are read
/// again.
const SCAN_WINDOW: Duration = Duration::from_secs(20);

/// How long a pairing dial keeps retrying a refusal caused by the candidate
/// scan's cancelled probe still tearing down its connection.
const PAIRING_CONNECT_RETRY_WINDOW: Duration = Duration::from_secs(5);

/// How long a pairing dial may take once it has the radio: its retries, one
/// connect that runs to `SESSION_CONNECT_TIMEOUT`, and opening the stream.
/// Counted from after any candidate probe it waited out, so a probe that
/// held the radio does not eat the dial's own time.
const PAIRING_CONNECT_BUDGET: Duration = Duration::from_secs(
    PAIRING_CONNECT_RETRY_WINDOW.as_secs() + SESSION_CONNECT_TIMEOUT.as_secs() + 5,
);

/// How long a new inbound channel may take to send its first datagram,
/// which decides what it carries (`route_inbound`).
const FIRST_DATAGRAM_TIMEOUT: Duration = Duration::from_secs(15);

/// How long an iroh connection over Bluetooth may take to open. A GATT
/// connect alone was measured at up to ~28 s on hardware.
const SESSION_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a pairing's BLE link waits for the first session to use it
/// (`keep_pairing_link`).
const PAIRING_LINK_KEEP_TIME: Duration = Duration::from_secs(15);

#[async_trait]
impl ChannelService for BluetoothChannelService {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Bluetooth
    }

    fn channels(&self) -> &ChannelRepository {
        &self.channels
    }

    fn has_other_version(&self, peer_device_id: &str) -> bool {
        BluetoothChannelService::has_other_version(self, peer_device_id)
    }

    fn set_link_handlers(&self, handlers: LinkHandlers) {
        self.handlers.set(handlers);
    }

    fn set_add_device_mode(&self, on: bool) {
        if self.stopping() {
            return;
        }
        self.advertiser.set_add_mode(on);
        self.scanner.set_add_device_mode(on);
        tokio::task::block_in_place(|| self.set_advertising());
    }

    /// Linux, Windows and Android: the only builds with a Bluetooth channel.
    fn available(&self) -> bool {
        true
    }

    fn usable(&self) -> bool {
        !self.stopping() && !BluetoothAdapter::this_device().is_unavailable()
    }

    async fn probe(&self) -> bool {
        tokio::select! {
            biased;
            () = self.wait_until_stopping() => false,
            usable = BluetoothAdapter::this_device().probe(&self.scanner) => usable,
        }
    }

    fn start_serving(self: Arc<Self>) {
        // Desktop only (Linux and Windows), deliberately. Android starts the
        // same loop from `connect_paired_devices`, once its Activity context exists --
        // starting it here as well gave Android two accept loops racing each
        // other.
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        tauri::async_runtime::spawn(async move { self.run_server().await });
    }

    fn connect_paired_devices(self: Arc<Self>) {
        if self.stopping() {
            return;
        }
        // Android starts its peripheral lazily, from the first real tick:
        // the Activity context it needs does not exist when the app boots
        // (see `start_peripheral_once`). Gated on the Nearby Devices
        // permission, because this runs from a background tick rather than
        // a user action -- without it `startAdvertising` throws
        // SecurityException and the loop retries forever.
        #[cfg(target_os = "android")]
        if crate::services::ble_plugin::permission_granted() {
            self.start_peripheral_once();
        }
        tokio::task::block_in_place(|| self.set_advertising());
        // Hold a session with every paired device that has Bluetooth on
        // (2026-10-13: green is a live connection). `start_exchange` skips
        // a device that has one, or whose delivery search is not due.
        let peers = tokio::task::block_in_place(|| {
            self.channels.enabled_channel_peers(ChannelKind::Bluetooth)
        });
        for peer in peers {
            self.start_exchange(&peer);
        }
    }

    fn forget_failures(&self, peer_device_id: &str) {
        self.delivery.forget_delivery_misses(peer_device_id);
    }

    fn connecting(&self, peer_device_id: &str) -> bool {
        self.scanner.connecting(peer_device_id)
    }

    fn problem(&self) -> Option<ChannelProblem> {
        BluetoothAdapter::this_device()
            .is_unavailable()
            .then_some(ChannelProblem::BluetoothUnavailable)
    }
}

impl BluetoothChannelService {
    pub fn new(
        identity: Identity,
        devices: Arc<DeviceRepository>,
        channels: Arc<ChannelRepository>,
        bus: Arc<EventBus>,
    ) -> Arc<Self> {
        BluetoothAdapter::this_device().set_bus(bus.clone());
        let service = Arc::new_cyclic(|me| Self {
            scanner: Arc::new(Scanner::new(bus.clone(), me.clone())),
            advertiser: Arc::new(Advertiser::new(&identity)),
            delivery: DeliverySchedule::new(bus.clone()),
            endpoint: tokio::sync::OnceCell::new(),
            peer_link: tokio::sync::OnceCell::new(),
            stopping: tokio::sync::watch::channel(false).0,
            initialization: tokio::sync::RwLock::new(()),
            admission: std::sync::Mutex::new(()),
            #[cfg(any(target_os = "linux", target_os = "windows", test))]
            shutdown_result: tokio::sync::OnceCell::new(),
            pairing_links: std::sync::Mutex::default(),

            refused_at: std::sync::Mutex::default(),
            other_version_peers: std::sync::Mutex::default(),
            identity,
            devices,
            channels,
            bus,
            me: me.clone(),
            handlers: LinkHandlerSlot::default(),
        });
        let events = service.bus.subscribe();
        let stopping = service.stopping.subscribe();
        let owner = service.me.clone();
        tauri::async_runtime::spawn(async move {
            Self::receive_session_events(owner, events, stopping).await;
        });
        service
    }

    /// This object as an `Arc`, for a task it starts.
    fn arc(&self) -> Arc<Self> {
        self.me
            .upgrade()
            .expect("the Bluetooth channel lives as long as its tasks")
    }

    fn stopping(&self) -> bool {
        *self.stopping.borrow()
    }

    async fn wait_until_stopping(&self) {
        let mut stopping = self.stopping.subscribe();
        let _ = stopping.wait_for(|stopping| *stopping).await;
    }

    /// True owner shutdown only. Each drain has a bound; errors remain in the result.
    /// Android does not use it: the Activity does not own the channel.
    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    pub async fn shutdown(&self) -> Result<(), String> {
        {
            let _admission = self.admission.lock().unwrap_or_else(|err| err.into_inner());
            self.stopping.send_replace(true);
        }
        self.scanner.stop();
        self.shutdown_result
            .get_or_init(|| async {
                let mut errors = Vec::new();
                let initialization =
                    match tokio::time::timeout(Duration::from_secs(2), self.initialization.write())
                        .await
                    {
                        Ok(guard) => Some(guard),
                        Err(err) => {
                            errors.push(format!("Bluetooth initialization drain timed out: {err}"));
                            None
                        }
                    };
                if let Some((endpoint, _)) = self.endpoint.get() {
                    if let Err(err) =
                        tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await
                    {
                        errors.push(format!("Bluetooth endpoint close timed out: {err}"));
                    }
                }
                let held = self
                    .pairing_links
                    .lock()
                    .map(|mut links| {
                        links
                            .drain()
                            .map(|(_, (_, _, channel))| channel)
                            .collect::<Vec<_>>()
                    })
                    .map_err(|err| err.to_string());
                match held {
                    Ok(held) => {
                        let drain = async {
                            let mut releases = futures_util::stream::FuturesUnordered::new();
                            for channel in held {
                                releases.push(async move { channel.release().await });
                            }
                            use futures_util::StreamExt;
                            while let Some(result) = releases.next().await {
                                if let Err(err) = result {
                                    errors
                                        .push(format!("Bluetooth held use release failed: {err}"));
                                }
                            }
                        };
                        if let Err(err) = tokio::time::timeout(Duration::from_secs(2), drain).await
                        {
                            errors.push(format!("Bluetooth held use drain timed out: {err}"));
                        }
                    }
                    Err(err) => errors.push(format!("Bluetooth held use lock failed: {err}")),
                }
                // Always attempt managed close, even when an earlier drain failed.
                if let Some(link) = self.peer_link.get() {
                    match tokio::time::timeout(Duration::from_secs(6), link.close()).await {
                        Ok(Ok(())) => {}
                        Ok(Err(err)) => errors.push(format!("Bluetooth owner close failed: {err}")),
                        Err(err) => errors.push(format!("Bluetooth owner close timed out: {err}")),
                    }
                }
                drop(initialization);
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors.join("; "))
                }
            })
            .await
            .clone()
    }

    /// Whether a session with the peer runs on Bluetooth now.
    pub fn has_session(&self, peer_id: &str) -> bool {
        self.handlers.has_session(peer_id, ChannelKind::Bluetooth)
    }

    pub fn has_other_version(&self, peer_id: &str) -> bool {
        self.other_version_peers
            .lock()
            .is_ok_and(|peers| peers.contains(peer_id))
    }

    fn set_other_version(&self, peer_id: &str, value: bool) {
        let changed = self.other_version_peers.lock().is_ok_and(|mut peers| {
            if value {
                peers.insert(peer_id.to_string())
            } else {
                peers.remove(peer_id)
            }
        });
        if changed {
            self.bus.publish(Event::SyncQueueChanged);
        }
    }

    async fn receive_session_events(
        owner: Weak<Self>,
        mut events: tokio::sync::broadcast::Receiver<Event>,
        mut stopping: tokio::sync::watch::Receiver<bool>,
    ) {
        loop {
            let event = tokio::select! {
                biased;
                _ = stopping.wait_for(|stopping| *stopping) => return,
                event = events.recv() => event,
            };
            let Some(service) = owner.upgrade() else {
                return;
            };
            match event {
                Ok(Event::SessionChanged {
                    peer_device_id,
                    established: true,
                    ..
                }) => service.set_other_version(&peer_device_id, false),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    let peers = service
                        .other_version_peers
                        .lock()
                        .map(|peers| peers.iter().cloned().collect::<Vec<_>>())
                        .unwrap_or_default();
                    for peer in peers {
                        if service.has_session(&peer)
                            || service.handlers.has_session(&peer, ChannelKind::Network)
                        {
                            service.set_other_version(&peer, false);
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                _ => {}
            }
        }
    }

    /// The iroh key pinned for the pair, if any.
    fn pinned_key(&self, peer_id: &str) -> Option<String> {
        tokio::task::block_in_place(|| self.devices.pinned_key(peer_id))
    }

    /// Follow advertisement state. Incoming requests have their own task.
    async fn run_server(&self) {
        if self.stopping() || !self.advertiser.claim_peripheral_role() {
            return;
        }
        let mut wanted = self.advertiser.watch_wanted();
        let mut add_mode = self.advertiser.watch_add_mode();
        let mut events = self.bus.subscribe();
        let mut link = None;
        let mut uncertain = false;
        let mut failed_updates: u32 = 0;
        loop {
            let visible = *wanted.borrow_and_update();
            let _ = *add_mode.borrow_and_update();
            if self.stopping() {
                return;
            }
            if visible || link.is_some() {
                let apply = async {
                    if link.is_none() {
                        // No managed owner means no advertisement: try again
                        // like after a failed update.
                        match self.peer_link().await {
                            Ok(shared) => link = Some(shared),
                            Err(err) => {
                                if !self.stopping() {
                                    uncertain = true;
                                    BluetoothAdapter::this_device().note_unreachable();
                                }
                                return Err(err);
                            }
                        }
                    }
                    let shared = link.as_ref().expect("the managed owner exists");
                    self.advertiser
                        .update(shared, visible, &mut uncertain)
                        .await
                };
                tokio::select! {
                    biased;
                    () = self.wait_until_stopping() => return,
                    result = apply => if let Err(err) = result {
                        log::warn!("[transport][ble] advertisement update failed: {err}");
                    },
                }
                failed_updates = if uncertain {
                    failed_updates.saturating_add(1)
                } else {
                    0
                };
            } else {
                // Not wanted and no owner: nothing to try again.
                uncertain = false;
                failed_updates = 0;
            }
            // A failed update leaves the advertisement hidden or old: try it
            // again after a wait that grows, or when the adapter changes.
            let retry = tokio::time::sleep(advertising_retry_wait(failed_updates));
            tokio::pin!(retry);
            loop {
                tokio::select! {
                    biased;
                    () = self.wait_until_stopping() => return,
                    result = wanted.changed() => {
                        if result.is_err() { return; }
                        break;
                    },
                    result = add_mode.changed() => {
                        if result.is_err() { return; }
                        break;
                    },
                    () = &mut retry, if uncertain => break,
                    event = events.recv(), if (visible && link.is_none()) || uncertain => {
                        match event {
                            Ok(Event::AdapterChanged) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                if self.peer_link.get().is_some() || !BluetoothAdapter::this_device().is_unavailable() {
                                    break;
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                            _ => {}
                        }
                    },
                }
            }
        }
    }

    /// Starts the Bluetooth peripheral acceptor loop once. Android only: on
    /// Linux `start_serving` starts it at app start. On Android the Activity
    /// context it needs exists only after the webview loads, so the first
    /// call comes from a SpaceSync tick. The claim in `run_server` is the
    /// rule; this check only keeps the regular path quiet.
    #[cfg(target_os = "android")]
    fn start_peripheral_once(&self) {
        if !self.advertiser.peripheral_running() {
            let channel = self.arc();
            tauri::async_runtime::spawn(async move { channel.run_server().await });
        }
    }

    /// The shared managed owner. Claim incoming requests before any advertisement.
    fn peer_link(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Arc<PeerLink>, String>> + Send + '_>,
    > {
        Box::pin(async move {
            let _initialization = self.initialization.write().await;
            if self.stopping() {
                return Err("Bluetooth is stopping".to_string());
            }
            if let Some(link) = self.peer_link.get() {
                return Ok(link.clone());
            }
            use futures_util::StreamExt;

            let adapter = tokio::select! {
                biased;
                () = self.wait_until_stopping() => return Err("Bluetooth is stopping".to_string()),
                adapter = BluetoothAdapter::this_device().adapter() => adapter?,
            };
            let _admission = self.admission.lock().map_err(|err| err.to_string())?;
            if self.stopping() {
                return Err("Bluetooth is stopping".to_string());
            }
            let link = PeerLink::with_driver(
                adapter.driver(),
                PeerLinkConfig::new(self.advertiser.advertised_config()),
            );
            let mut incoming = link.incoming().map_err(|err| err.to_string())?;
            self.peer_link
                .set(link.clone())
                .map_err(|_| "Bluetooth owner already initialized".to_string())?;
            let owner = self.me.clone();
            tokio::spawn(async move {
                loop {
                    let Some(owner) = owner.upgrade() else { return };
                    let request = tokio::select! {
                        biased;
                        () = owner.wait_until_stopping() => return,
                        request = incoming.next() => match request { Some(request) => request, None => return },
                    };
                    // Admission is independent of any outgoing attempt.
                    tokio::spawn(async move {
                        if owner.stopping()
                            || (!owner.advertiser.in_add_mode() && !owner.advertiser.wanted())
                        {
                            if let Err(err) = request.reject().await {
                                log::warn!("[transport][ble] request rejection failed: {err}");
                            }
                            return;
                        }
                        let accepted = tokio::select! {
                            biased;
                            () = owner.wait_until_stopping() => return,
                            accepted = request.accept() => accepted,
                        };
                        match accepted {
                            Ok(channel) => {
                                if let Some(handled) = owner.route_inbound(channel).await {
                                    let _ = handled.await;
                                }
                            }
                            Err(err) => {
                                log::info!("[transport][ble] incoming attempt ended: {err}");
                            }
                        }
                    });
                }
            });
            // The shared owner is ready, also when the scanner initialized it.
            self.bus.publish(Event::AdapterChanged);
            Ok::<_, String>(link)
        })
    }

    /// Start an exchange with this peer over Bluetooth unless one is running
    /// or being attempted (ADR-0008 D10). Called when there is work for the
    /// peer.
    pub fn start_exchange(&self, peer_id: &str) {
        self.start_exchange_with(peer_id, AnswerFirst::Wait);
    }

    fn start_exchange_with(&self, peer_id: &str, answer_first: AnswerFirst) {
        if self.stopping()
            || self.has_session(peer_id)
            || !self.delivery.delivery_due(&self.scanner, peer_id)
        {
            return;
        }
        // While a device is being added, the adapter belongs to that search --
        // except for the device just paired over a link that is still up.
        if self.advertiser.in_add_mode() && !self.has_pairing_link(peer_id) {
            return;
        }

        if !self.scanner.begin_exchange(peer_id) {
            return;
        }
        let bluetooth = self.arc();
        let peer_id = peer_id.to_string();
        tauri::async_runtime::spawn(async move {
            tokio::select! {
                biased;
                () = bluetooth.wait_until_stopping() => {},
                () = bluetooth.exchange_with(&peer_id, answer_first) => {},
            }
            bluetooth.scanner.end_exchange(&peer_id);
        });
    }

    /// Connect after switch-on when the peer can still be in its rejection wait.
    /// This connect does not wait `ANSWER_FIRST_WAIT`: the peer does not connect
    /// during its `REJECTED_WAIT_TIME`, so a wait here only made green later.
    pub fn connect_once_after_switch_on(&self, peer_id: &str) {
        let refused_recently = self
            .refused_at
            .lock()
            .ok()
            .and_then(|mut refused| refused.remove(peer_id))
            .is_some_and(|at| at.elapsed() < REJECTED_WAIT_TIME);
        if !refused_recently {
            return;
        }
        log::info!(
            "[transport][ble] {peer_id} was rejected a short time ago; connecting to it once"
        );
        self.delivery.forget_delivery_misses(peer_id);
        self.start_exchange_with(peer_id, AnswerFirst::Skip);
    }

    /// This device rejected `peer_id`'s session: the channel is off here.
    pub fn note_refused(&self, peer_id: &str) {
        if let Ok(mut refused) = self.refused_at.lock() {
            refused.insert(peer_id.to_string(), std::time::Instant::now());
        }
    }

    /// One delivery (ADR-0008 D8, D12): a present peer is one dial to where
    /// it was last heard; otherwise a delivery search of up to
    /// `SEARCH_WINDOW` connects the moment the peer is heard. Then
    /// authenticate and run the exchange to its idle end.
    async fn exchange_with(&self, peer_id: &str, answer_first: AnswerFirst) {
        if !self.is_on(peer_id) {
            return;
        }
        // Just paired over Bluetooth: the pairing's BLE link is still up, so
        // the session goes over it, with no search and no new connect.
        if let Some(channel) = self.remove_pairing_link(peer_id) {
            let address = channel.peer().0;
            let guard = match self.scanner.acquire_connect().await {
                Ok(guard) => guard,
                Err(error) => {
                    log::warn!("[transport][ble] discovery stop failed: {error}");
                    if let Err(error) = channel.release().await {
                        log::warn!("[transport][ble] pairing channel release failed: {error}");
                    }
                    return;
                }
            };
            let connected = self.connect_session(peer_id, &address).await;
            if let Err(err) = channel.release().await {
                log::warn!("[transport][ble] pairing channel release failed: {err}");
            }
            match connected {
                Ok(link) => {
                    drop(guard);
                    log::info!(
                        "[transport][ble] first session with {peer_id} over the pairing link"
                    );
                    return self.start_link_exchange(peer_id, link, &address).await;
                }
                Err(err) => {
                    log::info!("[transport][ble] the pairing link to {address} is gone: {err}");
                }
            }
        }
        let deadline = tokio::time::Instant::now() + SEARCH_WINDOW;
        let mut last_error = None;

        if let Some(address) = self.scanner.last_heard_address(peer_id) {
            if self.peer_connected_first(peer_id, answer_first).await {
                return;
            }
            let guard = match self.scanner.acquire_connect().await {
                Ok(guard) => guard,
                Err(error) => {
                    log::warn!("[transport][ble] discovery stop failed: {error}");
                    return;
                }
            };
            match self.connect_session(peer_id, &address).await {
                Ok(link) => {
                    drop(guard);
                    return self.start_link_exchange(peer_id, link, &address).await;
                }
                Err(err) => last_error = Some(err),
            }
        }

        loop {
            // The pair or the channel can go while the search runs. A search
            // that went on dialled a device that was not paired any more, and
            // its connect stopped the Add Device scan until it timed out.
            if !self.is_on(peer_id) {
                return;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let found = if remaining.is_zero() {
                None
            } else {
                // A search that went on after an unpair kept this exchange,
                // so the first session of the next pair did not start.
                tokio::select! {
                    biased;
                    found = self.scanner.find(peer_id, Purpose::Delivery, remaining) => found,
                    () = self.wait_until_off(peer_id) => {
                        log::info!("[transport][ble] stopped the delivery search for {peer_id}: it has no Bluetooth channel any more");
                        return;
                    }
                }
            };
            let Some(found) = found else {
                match last_error {
                    // The peer was heard, but no connect to it finished. That
                    // is not an absent peer: waiting `DELIVERY_RETRY` after it
                    // kept the devices grey for 60 s more. A refusal by the
                    // peer is not here: `start_link_exchange` records it.
                    Some(err) => {
                        log::info!("[transport][ble] no connect to {peer_id} finished: {err}");
                        self.delivery.retry_after_failed_connect(peer_id);
                    }
                    None => {
                        log::info!("[transport][ble] {peer_id} not heard within the search window");
                        self.delivery.note_delivery_missed(peer_id);
                    }
                }
                return;
            };
            // The peer's session can arrive while this search runs: it carries
            // the work, and a dial now would only cross it.
            if !self.is_on(peer_id)
                || self.has_session(peer_id)
                || self.peer_connected_first(peer_id, answer_first).await
            {
                return;
            }
            match self.connect_session(peer_id, &found.address).await {
                Ok(link) => {
                    let address = found.address.clone();
                    drop(found);
                    return self.start_link_exchange(peer_id, link, &address).await;
                }
                Err(err) => last_error = Some(err),
            }
        }
    }

    /// Crossed session connects: when both paired devices have work, both
    /// start an exchange and connect at once. On hardware the two links then
    /// ended each other: ble-gatt's arbitration kept one managed attempt, but
    /// the iroh path of the other side moved to the losing link and its
    /// handshake was aborted, so neither side turned green
    /// (peer-sync-over-ble). Only one side connects first: the device with the
    /// smaller device id, whose connection the session accept keeps on a
    /// crossing anyway (`space_sync_service`, "the connection from the smaller
    /// device id is kept"). The other answers first: it waits
    /// `ANSWER_FIRST_WAIT` for the session that the peer's connect opens, and
    /// connects itself only when none came (the peer has no work, or cannot
    /// hear this device). Either side can still start a session. The connect
    /// after switch-on (`connect_once_after_switch_on`) does not wait.
    fn answers_first(&self, peer_id: &str) -> bool {
        self.identity.device_id.as_str() > peer_id
    }

    /// Before each connect of the device that answers first: waits up to
    /// `ANSWER_FIRST_WAIT` for the session the peer opens. True when one runs,
    /// so this device does not connect. The wait is per connect, not once per
    /// exchange: on hardware the phone's exchange started 12 s before the PC
    /// app was up, and a wait at its start had ended when the PC connected.
    /// `AnswerFirst::Skip` connects at once.
    async fn peer_connected_first(&self, peer_id: &str, answer_first: AnswerFirst) -> bool {
        if answer_first == AnswerFirst::Skip || !self.answers_first(peer_id) {
            return false;
        }
        let connected = self.wait_for_peer_session(peer_id).await;
        if connected {
            log::info!("[transport][ble] {peer_id} connected first; no connect from here");
        }
        connected
    }

    /// Waits up to `ANSWER_FIRST_WAIT` for a session with `peer_id` that the
    /// peer opened. True when one runs. Wakes on each event of the bus, for
    /// example `SessionChanged`, which SpaceSync sends after it records the
    /// session.
    async fn wait_for_peer_session(&self, peer_id: &str) -> bool {
        let mut events = self.bus.subscribe();
        let wait = async {
            while !self.has_session(peer_id) {
                // Any event, or an overrun, reads the sessions again.
                if let Err(tokio::sync::broadcast::error::RecvError::Closed) = events.recv().await {
                    std::future::pending::<()>().await;
                }
            }
        };
        tokio::select! {
            biased;
            () = self.wait_until_stopping() => false,
            () = self.wait_until_off(peer_id) => false,
            waited = tokio::time::timeout(ANSWER_FIRST_WAIT, wait) => waited.is_ok(),
        }
    }

    /// Connect a session to `peer_id` at `address`, bounded so an
    /// advertiser that accepts the connection and never finishes the
    /// handshake cannot hold the search. One real `connect()` was measured
    /// at ~28s. TLS proves the peer; its gate may still refuse by closing
    /// the connection (`run_session_gate`).
    ///
    /// The connect also stops when the pair or the channel goes while it
    /// runs: a connect that went on to its timeout after an unpair stopped
    /// the Add Device scan for up to 20 s.
    async fn connect_session(
        &self,
        peer_id: &str,
        address: &str,
    ) -> Result<Box<dyn DataLink>, String> {
        let _connect_mark = self.scanner.begin_session_connect(peer_id);
        let connect = tokio::time::timeout(
            CONNECT_CANDIDATE_TIMEOUT,
            self.connect(peer_id, address, SYNC_ALPN),
        );
        let attempt = tokio::select! {
            biased;
            () = self.wait_until_stopping() => return Err("Bluetooth is stopping".to_string()),
            attempt = connect => attempt,
            () = self.wait_until_off(peer_id) => {
                log::info!("[transport][ble] stopped the connect to {address}: {peer_id} has no Bluetooth channel any more");
                // Shared carrier users must stay valid.
                return Err("the pair or the channel is gone".to_string());
            }
        };
        match attempt {
            Ok(Ok(link)) => Ok(link),
            Ok(Err(err)) => {
                log::info!("[transport][ble] candidate {address} is not {peer_id}: {err}");
                self.scanner.note_connect_failed(address);

                Err(err)
            }
            Err(_elapsed) => {
                log::info!(
                    "[transport][ble] candidate {address} did not finish the connect in time"
                );
                self.scanner.note_connect_failed(address);

                Err("connect timed out".to_string())
            }
        }
    }

    /// Returns when the pair with `peer_id` has no Bluetooth channel that is
    /// on: the pair was removed, or the channel was switched off or removed.
    async fn wait_until_off(&self, peer_id: &str) {
        while self.is_on(peer_id) {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    async fn start_link_exchange(&self, peer_id: &str, link: Box<dyn DataLink>, address: &str) {
        self.delivery.forget_delivery_misses(peer_id);
        // The switch could have been turned off during the search.
        if !self.is_on(peer_id) {
            return;
        }
        let Some(handlers) = self.handlers.get().cloned() else {
            return;
        };
        // Diagnostics only: nothing connects to a stored address.
        tokio::task::block_in_place(|| {
            self.channels
                .record_address(peer_id, ChannelKind::Bluetooth, address);
        });
        let held = handlers
            .session
            .hold(
                link,
                peer_id,
                ChannelKind::Bluetooth,
                Box::new(|| {
                    self.set_other_version(peer_id, false);
                    self.scanner.note_connected(peer_id);
                    log::info!("[transport][ble] holding a session with {peer_id} via {address}");
                }),
            )
            .await;
        // Rejected by the peer: the next connection waits
        // `REJECTED_WAIT_TIME`, though the peer is still heard.
        if matches!(held, Ok(close_code) if rejected_by_peer(close_code)) {
            self.delivery.record_rejected(peer_id);
        }
        // Endpoint hooks release only the ended iroh user.
    }

    /// Set advertisement visibility from the channel switches and Add Device mode.
    pub fn set_advertising(&self) {
        let any_channel_on = !self
            .channels
            .enabled_channel_peers(ChannelKind::Bluetooth)
            .is_empty();
        let advertiser = &self.advertiser;
        let wanted = any_channel_on || advertiser.in_add_mode();
        advertiser.set_wanted(wanted);
    }

    // ---- iroh endpoint ----

    /// Opens an iroh connection to `peer_key` for a pairing step --
    /// `address` is only where to reach it first (ADR-0009 D2/D7: Bluetooth
    /// carries iroh, and iroh dials by key) -- and hands back the link plus
    /// the registrations that keep it clear of the scan: no scan runs until
    /// the caller drops the returned guards.
    ///
    /// Waits out a candidate probe already dialling, then dials within
    /// `PAIRING_CONNECT_BUDGET`.
    ///
    /// The peer's key is not pinned yet, so TLS proves only that whoever
    /// answers holds `peer_key`; pairing pins it (D8).
    pub async fn connect_for_pairing(
        &self,
        peer_key: &str,
        address: &str,
    ) -> Result<(Box<dyn DataLink>, impl Sized), String> {
        let peer_key: iroh::EndpointId = peer_key
            .parse()
            .map_err(|err| format!("invalid key for the pairing peer: {err}"))?;
        let scanner = &self.scanner;
        let step = scanner.begin_pairing_step();
        // A candidate probe already dialling is let finish, not cancelled;
        // wait for it so this dial never overlaps one to the same peer.
        drop(scanner.candidate_probe().await);
        tokio::time::timeout(PAIRING_CONNECT_BUDGET, async {
            let connect_guard = scanner
                .acquire_connect()
                .await
                .map_err(|error| error.to_string())?;
            let (endpoint, transport) = self.iroh_endpoint().await?;
            let peer = PeerAddress(address.to_string());
            transport.set_peer_address(peer_key, peer.clone());
            let addr = iroh::EndpointAddr::from_parts(
                peer_key,
                [iroh::TransportAddr::Custom(ble_gatt_iroh::custom_addr(
                    &peer,
                ))],
            );
            let started = tokio::time::Instant::now();
            loop {
                let attempt = tokio::time::timeout(
                    SESSION_CONNECT_TIMEOUT,
                    endpoint.connect(addr.clone(), PEER_ALPN),
                )
                .await;
                match attempt {
                    Ok(Ok(connection)) => {
                        let link = IrohDataLink::open(
                            ChannelKind::Bluetooth,
                            connection,
                            Some(address.to_string()),
                        )
                        .await?;
                        return Ok((Box::new(link) as Box<dyn DataLink>, connect_guard));
                    }
                    // The probe's connection may still be closing.
                    Ok(Err(_)) if started.elapsed() < PAIRING_CONNECT_RETRY_WINDOW => {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                    Ok(Err(err)) => {
                        return Err(format!("bluetooth connect to {address} failed: {err}"))
                    }
                    Err(_) => return Err(format!("bluetooth connect to {address} timed out")),
                }
            }
        })
        .await
        .map_err(|_| format!("bluetooth pairing connection to {address} timed out"))?
        .map(|(link, connect_guard)| (link, (step, connect_guard)))
    }

    /// The channel's iroh endpoint over Bluetooth (ADR-0009 D2, D3): the
    /// `ble-gatt-iroh` transport only, no IP, relays off. Built on first
    /// use, which on Android has to come after the Activity is up
    /// (`BluetoothAdapter::adapter`). Its `Router` hands every connection to
    /// the handler of its ALPN.
    pub(crate) async fn iroh_endpoint(
        &self,
    ) -> Result<(iroh::Endpoint, ble_gatt_iroh::BleGattTransport), String> {
        let shared = self.peer_link().await?;
        let _initialization = self.initialization.write().await;
        if self.stopping() {
            return Err("Bluetooth is stopping".to_string());
        }
        if let Some(endpoint) = self.endpoint.get() {
            return Ok(endpoint.clone());
        }
        let transport = ble_gatt_iroh::BleGattTransport::builder()
            .dialer(ble_gatt_iroh::dial_with(shared))
            .build();
        let bind = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(self.identity.secret_key.clone())
            .relay_mode(iroh::RelayMode::Disabled)
            .alpns(vec![PEER_ALPN.to_vec(), SYNC_ALPN.to_vec()])
            .transport_config(crate::services::channel_service::iroh_link::transport_config())
            .clear_ip_transports()
            .add_custom_transport(Arc::new(transport.clone()))
            .hooks(transport.hooks())
            .address_lookup(transport.address_lookup())
            .bind();
        let endpoint = tokio::select! {
            biased;
            () = self.wait_until_stopping() => return Err("Bluetooth is stopping".to_string()),
            endpoint = bind => endpoint,
        }
        .map_err(|err| format!("binding the Bluetooth endpoint failed: {err}"))?;
        let published = {
            let _admission = self.admission.lock().map_err(|err| err.to_string())?;
            if self.stopping() {
                false
            } else {
                self.endpoint
                    .set((endpoint.clone(), transport.clone()))
                    .map_err(|_| "Bluetooth endpoint already initialized".to_string())?;
                match self.handlers.get().cloned() {
                    Some(handlers) => {
                        tokio::spawn(crate::services::channel_service::LinkAcceptor::serve(
                            ChannelKind::Bluetooth,
                            endpoint.clone(),
                            handlers,
                            Arc::new(|| false),
                        ));
                    }
                    None => {
                        log::warn!(
                            "[transport][ble] no link handlers; the endpoint answers nobody"
                        );
                    }
                }
                true
            }
        };
        if !published {
            return match tokio::time::timeout(Duration::from_secs(2), endpoint.close()).await {
                Ok(()) => Err("Bluetooth stopped during endpoint initialization".to_string()),
                Err(err) => Err(format!(
                    "Bluetooth endpoint initialization close timed out: {err}"
                )),
            };
        }
        Ok((endpoint, transport))
    }

    /// Opens an authenticated link to paired `peer_id` at `address`: an iroh
    /// connection over Bluetooth to the key pinned for the pair, which TLS
    /// proves (ADR-0009 D8). A device at that address holding another key
    /// fails the handshake, so this also confirms the candidate is the peer.
    /// `alpn`: `SYNC_ALPN` for a session, `PEER_ALPN` for paired-device identify.
    pub async fn connect(
        &self,
        peer_id: &str,
        address: &str,
        alpn: &[u8],
    ) -> Result<Box<dyn DataLink>, String> {
        let peer_key: iroh::EndpointId = self
            .pinned_key(peer_id)
            .ok_or_else(|| format!("{peer_id} has no key pinned; pair the devices again"))?
            .parse()
            .map_err(|err| format!("invalid key pinned for {peer_id}: {err}"))?;
        let (endpoint, transport) = self.iroh_endpoint().await?;
        let peer = PeerAddress(address.to_string());
        transport.set_peer_address(peer_key, peer.clone());
        let addr = iroh::EndpointAddr::from_parts(
            peer_key,
            [iroh::TransportAddr::Custom(ble_gatt_iroh::custom_addr(
                &peer,
            ))],
        );
        let connection =
            tokio::time::timeout(SESSION_CONNECT_TIMEOUT, endpoint.connect(addr, alpn))
                .await
                .map_err(|_| format!("bluetooth connect to {address} timed out"))?
                .map_err(|err| {
                    use iroh::endpoint::{
                        ConnectError, ConnectingError, ConnectionError, TransportErrorCode,
                    };
                    let connection_error = match &err {
                        ConnectError::Connecting {
                            source: ConnectingError::ConnectionError { source, .. },
                            ..
                        }
                        | ConnectError::Connection { source, .. } => Some(source),
                        _ => None,
                    };
                    if alpn == SYNC_ALPN
                        && matches!(connection_error,
                            Some(ConnectionError::ConnectionClosed(close))
                                if close.error_code == TransportErrorCode::crypto(0x78))
                    {
                        self.set_other_version(peer_id, true);
                    }
                    format!("bluetooth connect to {address} failed: {err}")
                })?;
        let link = IrohDataLink::open(
            ChannelKind::Bluetooth,
            connection,
            Some(address.to_string()),
        )
        .await?;
        Ok(Box::new(link))
    }

    /// Closes the BLE links to `peer_key`: at its current address and at the
    /// addresses it had before. A BLE link outlives the iroh connection on
    /// it until it is idle (about 25 s), and while a link to a phone's old
    /// address is up, BlueZ aborts every connect to its new one
    /// (`le-connection-abort-by-local`). Android changes the address when it
    /// leaves Add Device, so the first session after a pairing failed so.
    pub(crate) fn close_links_to(&self, peer_key: iroh::EndpointId) {
        let held = self
            .pairing_links
            .lock()
            .ok()
            .map(|mut links| {
                let peers: Vec<_> = links
                    .iter()
                    .filter(|(_, (_, key, _))| *key == peer_key)
                    .map(|(peer, _)| peer.clone())
                    .collect();
                peers
                    .into_iter()
                    .filter_map(|peer| links.remove(&peer).map(|(_, _, channel)| channel))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for channel in held {
            tauri::async_runtime::spawn(async move {
                if let Err(err) = channel.disconnect().await {
                    log::warn!("[transport][ble] pairing channel disconnect failed: {err}");
                }
                if let Err(err) = channel.release().await {
                    log::warn!("[transport][ble] pairing use release failed: {err}");
                }
            });
        }
        let Some((_, transport)) = self.endpoint.get().cloned() else {
            return;
        };
        log::info!("[transport][ble] closing the links to {peer_key}");
        transport.close_links(&peer_key);
        transport.forget_peer(&peer_key);
    }

    /// Keep a scoped use until the first session acquires the pairing channel.
    pub(crate) fn keep_pairing_link(
        &self,
        peer_id: &str,
        address: &str,
        peer_key: iroh::EndpointId,
    ) {
        if self.stopping() {
            return;
        }
        let Some(channel) = self
            .peer_link
            .get()
            .and_then(|link| link.channel(&PeerAddress(address.to_string())))
        else {
            log::warn!("[transport][ble] pairing channel is already closed");
            return;
        };
        let token = Uuid::new_v4();
        let previous = self.pairing_links.lock().ok().and_then(|mut links| {
            if self.stopping() {
                return None;
            }
            links.insert(peer_id.to_string(), (token, peer_key, channel))
        });
        if let Some((_, _, channel)) = previous {
            tauri::async_runtime::spawn(async move {
                if let Err(err) = channel.release().await {
                    log::warn!("[transport][ble] old pairing use release failed: {err}");
                }
            });
        }
        self.delivery.forget_delivery_misses(peer_id);
        self.bus.publish(Event::DeviceHeard {
            peer_device_id: peer_id.to_string(),
            kind: ChannelKind::Bluetooth,
        });
        let owner = self.me.clone();
        let peer_id = peer_id.to_string();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(PAIRING_LINK_KEEP_TIME).await;
            let Some(owner) = owner.upgrade() else { return };
            let expired = owner.pairing_links.lock().ok().and_then(|mut links| {
                if links
                    .get(&peer_id)
                    .is_some_and(|(current, _, _)| *current == token)
                {
                    links.remove(&peer_id).map(|(_, _, channel)| channel)
                } else {
                    None
                }
            });
            if let Some(channel) = expired {
                if let Err(err) = channel.release().await {
                    log::warn!("[transport][ble] pairing use release failed: {err}");
                }
            }
        });
    }

    pub(crate) fn has_pairing_link(&self, peer_id: &str) -> bool {
        self.pairing_links
            .lock()
            .is_ok_and(|links| links.contains_key(peer_id))
    }

    pub(crate) fn remove_pairing_link(&self, peer_id: &str) -> Option<PeerChannel> {
        self.pairing_links
            .lock()
            .ok()?
            .remove(peer_id)
            .map(|(_, _, channel)| channel)
    }

    /// An identify step answered with the peer's key: its plain link goes to
    /// the iroh transport, so that the pairing connection that follows runs
    /// on it. A second BLE connection cost about 5 s (pair-1: 2 s waiting
    /// for the first link to go, then connect and subscribe again).
    pub(crate) async fn keep_identify_link(&self, link: BleDataLink, endpoint_id: &str) {
        let Ok(peer_key) = endpoint_id.parse::<iroh::EndpointId>() else {
            return;
        };
        let Ok((_, transport)) = self.iroh_endpoint().await else {
            return;
        };
        let address = PeerAddress(link.peer_addr().unwrap_or_default());
        let Some(channel) = link.into_channel() else {
            return;
        };
        log::info!(
            "[transport][ble] keeping the identify link to {} for the pairing connection",
            address.0
        );
        transport.set_peer_address(peer_key, address);
        transport.attach(channel);
    }

    /// Routes a channel a central opened by its first datagram: a QUIC
    /// Initial goes to the iroh transport (an authenticated session),
    /// anything else is one of Fini's own pre-pairing frames on a plain
    /// link.
    async fn route_inbound(&self, channel: PeerChannel) -> Option<tokio::task::JoinHandle<()>> {
        let step = self.scanner.begin_pairing_step();
        let first = match tokio::time::timeout(FIRST_DATAGRAM_TIMEOUT, channel.recv()).await {
            Ok(Some(Ok(first))) => first,
            outcome => {
                log::info!(
                    "[transport][ble] first frame ended: {outcome:?}; reason {:?}",
                    channel.close_reason()
                );
                if let Err(err) = channel.release().await {
                    log::warn!("[transport][ble] incoming channel release failed: {err}");
                }
                return None;
            }
        };
        // A session's payload task must not hold a pairing step for its whole lifetime.
        // Plain pairing frames keep the step until their handler returns.
        if ble_gatt_iroh::is_quic_initial(&first) {
            match self.iroh_endpoint().await {
                Ok((_, transport)) => Some(transport.attach_after(channel, first)),
                Err(err) => {
                    log::warn!("[transport][ble] cannot take a session: {err}");
                    if let Err(err) = channel.release().await {
                        log::warn!("[transport][ble] incoming channel release failed: {err}");
                    }
                    None
                }
            }
        } else {
            let session = self
                .iroh_endpoint()
                .await
                .ok()
                .map(|(_, transport)| transport);
            let link: Box<dyn DataLink> = Box::new(BleDataLink::after(channel, first, session));
            let handlers = self.handlers.get().cloned()?;
            Some(tokio::spawn(async move {
                let _step = step;
                handlers.peer.accept(link).await;
            }))
        }
    }
}

#[cfg(test)]
#[path = "bluetooth-channel/tests.rs"]
mod tests;
