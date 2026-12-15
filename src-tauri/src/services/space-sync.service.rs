//! Version-vector sync for the spaces mapped to paired devices.
//! Each session carries Loro updates as opaque bytes. Device-only data stays local.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, Once, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::models::{Event, Identity};
use crate::repositories::{
    ChannelRepository, DeviceRepository, QuestRepository, ReminderRepository, SpaceDocDataSource,
    SpaceMappingRepository, SpaceRepository,
};
use crate::services::bluetooth_channel_service::BluetoothChannelService;
use crate::services::channel_service::{
    recv_frame, ChannelKind, ChannelService, CustomSpaceDescriptor, DataLink, DataLinkSender,
    PeerFrame, SessionHandler,
};
use crate::services::db::utc_now;
use crate::services::event_bus_service::EventBus;
use crate::services::network_channel_service::NetworkChannelService;

/// QUIC close codes of a session the peer rejected, which the connecting
/// side reads. There is no rejection frame (2026-10-13: TLS only).
pub const CLOSE_NOT_PAIRED: u32 = 1;
pub const CLOSE_CHANNEL_OFF: u32 = 2;
/// Both devices connected at once; the smaller device id's connection is
/// kept.
pub const CLOSE_CROSSED: u32 = 3;
pub const CLOSE_SESSION_ACTIVE: u32 = 4;
/// A session this device ended because its channel was switched off here:
/// QUIC's normal close, as iroh's own examples say "bye". Not a refusal:
/// the peer finds this device again the normal way once it advertises
/// again, as after a link lost out of range.
pub const CLOSE_BYE: u32 = 0;

/// Whether the peer closed a session with `close_code` because it did not
/// want it (not paired there, or the channel is off there): the
/// connecting side counts that as a failed attempt and waits before it
/// tries again. A crossing or an active session is no failure: the peer's
/// own session carries the work.
pub fn rejected_by_peer(close_code: Option<u32>) -> bool {
    matches!(close_code, Some(CLOSE_NOT_PAIRED | CLOSE_CHANNEL_OFF))
}

/// How long after this device's own connection to a peer became a session
/// a connection from that peer counts as a crossing. Later, it is a peer
/// that started again, and replaces the session.
pub const CROSSING_WINDOW: Duration = Duration::from_secs(3);

/// How long a new connection waits for the held session it replaces to
/// release its slot.
const HELD_SESSION_RELEASE_WAIT: Duration = Duration::from_secs(3);

/// The longest an idle, fully connected pair goes without a tick on
/// Android. Every moment that makes work possible wakes SpaceSync, so this
/// is a floor, not the time a change takes.
#[cfg(target_os = "android")]
const TICK_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// How long the keeper waits after a wake before it ticks: frames arrive
/// together, and each one wakes, so a burst becomes one tick.
const KEEPER_SETTLE: Duration = Duration::from_millis(150);

pub const EDIT_SETTLE: Duration = Duration::from_secs(2);
pub const COMPARE_INTERVAL: Duration = Duration::from_secs(30);
pub const UPDATES_COMPARE_INTERVAL: Duration = Duration::from_secs(1);

/// How soon to try again with frames that a full session mailbox did not
/// take (`forward_pending`).
const PENDING_RETRY: Duration = Duration::from_secs(1);
/// How soon after a held session ends the channel tries to connect again.
const HELD_SESSION_RECONNECT: Duration = Duration::from_secs(2);

/// How long after a session ends the keeper looks again for work it left
/// unfinished.
const EXCHANGE_END_RECHECK: Duration = Duration::from_secs(60);

/// Why a sync request was rejected: shown to the person as it is.
pub const PEER_NOT_REACHABLE: &str = "The other device is not reachable right now";

/// What can go through a running session's mailbox.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum SessionCommand {
    /// A frame for the peer.
    Forward(PeerFrame),
}

#[derive(Clone)]
struct SessionSender {
    frames: mpsc::Sender<SessionCommand>,
    close: Arc<tokio::sync::Notify>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceSyncStatus {
    pub peer_device_id: Option<String>,
    pub mapped_space_ids: Vec<String>,
    pub last_synced_at: Option<String>,
    pub last_synced_at_by_space: BTreeMap<String, Option<String>>,
    pub end_of_sync_at_by_space: BTreeMap<String, Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncQueueSummary {
    pub peer_device_id: String,
    pub synced: bool,
    pub last_synced_at: Option<String>,
    pub other_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceSyncPeerComparison {
    pub peer_device_id: String,
    pub sent_vectors: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceSyncComparison {
    pub peers: Vec<SpaceSyncPeerComparison>,
    pub compared_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnresolvedCustomSpace {
    pub space_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceMappingApplyResult {
    pub mapped_space_ids: Vec<String>,
    pub unresolved_custom_spaces: Vec<UnresolvedCustomSpace>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpaceResolutionMode {
    CreateNew,
    UseExisting,
}

/// The sessions running now, the frames waiting for a session, and the
/// frames that arrived and wait for a tick.
#[derive(Default)]
struct Sessions {
    /// One session for each (peer, channel kind) at most (ADR-0008 D10).
    running: HashMap<(String, ChannelKind), SessionSender>,
    /// Frames that wait for the next session with each peer.
    pending_frames: HashMap<String, Vec<PeerFrame>>,
    peer_version_vectors: HashMap<(String, String), Vec<u8>>,
    incoming_updates: Vec<(String, String, Vec<u8>)>,
    incoming_vectors: Vec<(String, String, Vec<u8>)>,
    incoming_space_mapping_updates: HashMap<String, IncomingSpaceMappingUpdate>,
}

type LocalRows = (
    Vec<(String, i64)>,
    BTreeMap<String, Vec<crate::models::Reminder>>,
);

pub struct SpaceSyncInput {
    pub identity: Identity,
    pub docs: Arc<dyn SpaceDocDataSource>,
    pub quests: Arc<QuestRepository>,
    pub reminders: Arc<ReminderRepository>,
    pub spaces: Arc<SpaceRepository>,
    pub mappings: Arc<SpaceMappingRepository>,
    pub devices: Arc<DeviceRepository>,
    pub channels: Arc<ChannelRepository>,
    pub bus: Arc<EventBus>,
    pub network: Arc<NetworkChannelService>,
    pub bluetooth: Arc<BluetoothChannelService>,
}

pub struct SpaceSyncService {
    identity: Identity,
    docs: Arc<dyn SpaceDocDataSource>,
    quests: Arc<QuestRepository>,
    reminders: Arc<ReminderRepository>,
    spaces: Arc<SpaceRepository>,
    mappings: Arc<SpaceMappingRepository>,
    devices: Arc<DeviceRepository>,
    channels: Arc<ChannelRepository>,
    bus: Arc<EventBus>,
    network: Arc<NetworkChannelService>,
    bluetooth: Arc<BluetoothChannelService>,
    /// This object, for the tasks it starts.
    me: Weak<SpaceSyncService>,
    /// Raised when there is sync work, in either direction. `notify_one`: a
    /// wake raised while the keeper ticks waits until it next waits.
    wake: tokio::sync::Notify,
    /// When the last tick ran. `None` until the first.
    compared_at: Mutex<Option<Instant>>,
    /// For each paired device, the channels in the order a frame goes over
    /// them: the primary first (ADR-0007).
    channel_order: Mutex<HashMap<String, [ChannelKind; 2]>>,
    keeper_started: Once,
    stopping: tokio::sync::watch::Sender<bool>,
    #[cfg(feature = "ui-plane")]
    keeper_tasks: Mutex<Vec<tauri::async_runtime::JoinHandle<()>>>,
    /// Set when the webview starts to load its page. On Android the
    /// Activity context that the Bluetooth adapter and the foreground
    /// service need exists only from then on.
    activity_up: std::sync::atomic::AtomicBool,
    sessions: Mutex<Sessions>,
    comparison_lock: Mutex<()>,
    local_writes: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
    comparison_requested: std::sync::atomic::AtomicBool,
    edited_at: Mutex<Option<Instant>>,
    cli_rows: Mutex<Option<LocalRows>>,
    cli_before: Mutex<Option<state::SpaceState>>,
}

/// Releases the session claim when the exchange ends, including task cancellation.
struct SessionGuard<'a> {
    service: &'a SpaceSyncService,
    peer_device_id: &'a str,
    kind: ChannelKind,
}

impl Drop for SessionGuard<'_> {
    fn drop(&mut self) {
        self.service.release_session(self.peer_device_id, self.kind);
        // Durable document updates remain available for the next comparison.
        self.service.wake_after(EXCHANGE_END_RECHECK);
        self.service.wake_after(HELD_SESSION_RECONNECT);
    }
}

impl SpaceSyncService {
    pub fn new(input: SpaceSyncInput) -> Result<Arc<Self>, String> {
        let SpaceSyncInput {
            identity,
            docs,
            quests,
            reminders,
            spaces,
            mappings,
            devices,
            channels,
            bus,
            network,
            bluetooth,
        } = input;
        let cli_rows = Self::local_rows(&spaces)?;
        Ok(Arc::new_cyclic(|me| Self {
            identity,
            docs,
            quests,
            reminders,
            spaces,
            mappings,
            devices,
            channels,
            bus,
            network,
            bluetooth,
            me: me.clone(),
            wake: tokio::sync::Notify::new(),
            compared_at: Mutex::new(None),
            channel_order: Mutex::new(HashMap::new()),
            keeper_started: Once::new(),
            stopping: tokio::sync::watch::channel(false).0,
            #[cfg(feature = "ui-plane")]
            keeper_tasks: Mutex::new(Vec::new()),
            activity_up: std::sync::atomic::AtomicBool::new(false),
            sessions: Mutex::new(Sessions::default()),
            comparison_lock: Mutex::new(()),
            local_writes: Mutex::new(BTreeMap::new()),
            comparison_requested: std::sync::atomic::AtomicBool::new(true),
            edited_at: Mutex::new(None),
            cli_rows: Mutex::new(Some(cli_rows)),
            cli_before: Mutex::new(None),
        }))
    }

    fn arc(&self) -> Arc<Self> {
        self.me
            .upgrade()
            .expect("SpaceSync lives as long as its tasks")
    }

    fn channel(&self, kind: ChannelKind) -> Arc<dyn ChannelService> {
        match kind {
            ChannelKind::Network => self.network.clone(),
            ChannelKind::Bluetooth => self.bluetooth.clone(),
        }
    }

    // ---- When sync runs ----

    /// There is sync work: run a tick soon. A missed wake costs time, never
    /// data.
    pub fn wake(&self) {
        if let Ok(mut edited) = self.edited_at.lock() {
            *edited = Some(Instant::now());
        }
        self.comparison_requested
            .store(true, std::sync::atomic::Ordering::Release);
        self.wake.notify_one();
    }

    fn start_comparison(&self) {
        self.comparison_requested
            .store(true, std::sync::atomic::Ordering::Release);
        self.wake.notify_one();
    }

    /// Wakes once `after` has passed: work that is due later.
    pub fn wake_after(&self, after: Duration) {
        let space_sync = self.arc();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(after).await;
            space_sync.wake.notify_one();
        });
    }

    /// The webview started to load its page: on Android the Activity is up.
    pub fn record_activity_up(&self) {
        self.activity_up
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Whether a tick may use what needs the Android Activity (the Bluetooth
    /// channel, the foreground service). Always true off Android.
    fn activity_ready(&self) -> bool {
        cfg!(not(target_os = "android"))
            || self.activity_up.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[cfg(target_os = "android")]
    fn is_comparison_due(&self) -> bool {
        match self.compared_at.lock() {
            Ok(at) => at.is_none_or(|at| at.elapsed() >= TICK_INTERVAL),
            Err(_) => true,
        }
    }

    /// Starts the keeper: the task that ticks when woken, and on Android
    /// also when no tick ran in `TICK_INTERVAL`. And the task that wakes on
    /// the events that make sync work possible. Started at app start, so
    /// held connections come up while the frontend still loads.
    pub fn start(&self) {
        self.keeper_started.call_once(|| {
            let space_sync = self.arc();
            self.start_task(async move { space_sync.start_keeper().await });
            let space_sync = self.arc();
            self.start_task(async move { space_sync.receive_events().await });
        });
    }

    async fn start_keeper(self: Arc<Self>) {
        loop {
            // Registered before the wait, so a wake raised during a tick is
            // kept.
            let woken = self.wake.notified();
            #[cfg(target_os = "android")]
            {
                tokio::select! {
                    _ = tokio::time::sleep(TICK_INTERVAL) => {
                        if !self.is_comparison_due() {
                            continue;
                        }
                    }
                    _ = woken => {}
                }
            }
            #[cfg(not(target_os = "android"))]
            woken.await;
            tokio::time::sleep(KEEPER_SETTLE).await;
            // The tick is blocking (SQLite and the sessions it starts), so it
            // runs off the async workers.
            if let Err(err) = tokio::task::block_in_place(|| self.compare()) {
                log::warn!("[space_sync][keeper] tick failed: {err}");
            }
        }
    }

    /// Wakes, and closes sessions, on the events of the other services.
    async fn receive_events(self: Arc<Self>) {
        let mut events = self.bus.subscribe();
        loop {
            match events.recv().await {
                Ok(event) => self.receive_event(event),
                // Missed events: look at everything again.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    self.close_switched_off_sessions();
                    self.wake();
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
        }
    }

    fn receive_event(&self, event: Event) {
        match event {
            // A pair or a channel changed: a session on a channel that is
            // not on any more ends, a kept frame goes, and the channel order
            // may be different. A channel that is on
            // now needs its session: the tick starts it. A new pair's first
            // session must not wait for some other event.
            Event::PairedDevicesChanged | Event::ChannelsChanged { .. } => {
                self.close_switched_off_sessions();
                self.wake();
            }
            // Domain edits and channel changes can make sync work possible.
            Event::DeviceHeard { .. }
            | Event::ConnectChanged { .. }
            | Event::QuestCreated { .. }
            | Event::QuestUpdated { .. }
            | Event::QuestRestored { .. }
            | Event::QuestPurged { .. }
            | Event::SpaceUpdated { .. }
            | Event::SpaceDataChanged
            | Event::QuestDeleted { .. }
            | Event::AdapterChanged => self.wake(),
            _ => {}
        }
    }

    /// Ends every session whose pair or channel is not on any more.
    fn close_switched_off_sessions(&self) {
        let running: Vec<(String, ChannelKind)> = match self.sessions.lock() {
            Ok(sessions) => sessions.running.keys().cloned().collect(),
            Err(_) => return,
        };
        for (peer, kind) in running {
            let on = self.channels.is_enabled(&peer, kind);
            if !on {
                log::info!("[space_sync] {peer} {kind:?}: the channel is not on any more; ending its session");
                self.close_session_on(&peer, kind);
            }
        }
    }

    // ---- Sessions ----

    /// Registers a session (ADR-0008 D10). At most one for each (peer,
    /// channel kind); `false` means one runs already. Frames that wait for
    /// the peer go first.
    fn try_claim_session(
        &self,
        peer_device_id: &str,
        kind: ChannelKind,
        frames: mpsc::Sender<SessionCommand>,
    ) -> bool {
        let sender = SessionSender {
            frames,
            close: Arc::new(tokio::sync::Notify::new()),
        };
        let queued = {
            let Ok(mut sessions) = self.sessions.lock() else {
                return false;
            };
            if self.check_running().is_err() {
                return false;
            }
            let key = (peer_device_id.to_string(), kind);
            if sessions.running.contains_key(&key) {
                return false;
            }
            sessions.running.insert(key, sender.clone());
            sessions
                .pending_frames
                .remove(peer_device_id)
                .unwrap_or_default()
        };
        // What the new mailbox cannot take waits, before anything queued
        // since, for the next session.
        let mut left_over = Vec::new();
        for frame in queued {
            if !left_over.is_empty()
                || sender
                    .frames
                    .try_send(SessionCommand::Forward(frame.clone()))
                    .is_err()
            {
                left_over.push(frame);
            }
        }
        if !left_over.is_empty() {
            if let Ok(mut sessions) = self.sessions.lock() {
                sessions
                    .pending_frames
                    .entry(peer_device_id.to_string())
                    .or_default()
                    .splice(0..0, left_over);
            }
        }
        self.bus.publish(Event::SessionChanged {
            peer_device_id: peer_device_id.to_string(),
            kind,
            established: true,
        });
        // A session that comes up makes waiting work sendable.
        self.start_comparison();
        true
    }

    fn release_session(&self, peer_device_id: &str, kind: ChannelKind) {
        let removed = match self.sessions.lock() {
            Ok(mut sessions) => sessions
                .running
                .remove(&(peer_device_id.to_string(), kind))
                .is_some(),
            Err(_) => return,
        };
        if self.has_queued_frames(peer_device_id) {
            self.wake();
        }
        if removed {
            self.bus.publish(Event::SessionChanged {
                peer_device_id: peer_device_id.to_string(),
                kind,
                established: false,
            });
        }
    }

    /// The channel of a session that runs with this peer now, if any --
    /// Network first when both do.
    pub fn active_session_channel(&self, peer_device_id: &str) -> Option<ChannelKind> {
        let sessions = self.sessions.lock().ok()?;
        [ChannelKind::Network, ChannelKind::Bluetooth]
            .into_iter()
            .find(|kind| {
                sessions
                    .running
                    .contains_key(&(peer_device_id.to_string(), *kind))
            })
    }

    /// Whether a session runs with this peer on this channel kind.
    pub fn has_session_on(&self, peer_device_id: &str, kind: ChannelKind) -> bool {
        self.sessions.lock().is_ok_and(|sessions| {
            sessions
                .running
                .contains_key(&(peer_device_id.to_string(), kind))
        })
    }

    /// Whether a session runs with this peer on any channel.
    pub fn has_any_session(&self, peer_device_id: &str) -> bool {
        self.sessions
            .lock()
            .is_ok_and(|sessions| sessions.running.keys().any(|(id, _)| id == peer_device_id))
    }

    fn forward(
        sessions: &Sessions,
        peer_device_id: &str,
        frame: PeerFrame,
        order: [ChannelKind; 2],
    ) -> bool {
        order
            .into_iter()
            .filter_map(|kind| sessions.running.get(&(peer_device_id.to_string(), kind)))
            .next()
            .is_some_and(|sender| {
                sender
                    .frames
                    .try_send(SessionCommand::Forward(frame))
                    .is_ok()
            })
    }

    /// Sends a frame now or retains it in memory until a session can take it.
    pub fn queue_for_peer(&self, peer_device_id: &str, frame: PeerFrame) {
        let order = self.channel_order_for(peer_device_id);
        let sent = {
            let Ok(mut sessions) = self.sessions.lock() else {
                return;
            };
            let waiting = sessions
                .pending_frames
                .get(peer_device_id)
                .is_some_and(|q| !q.is_empty());
            let sent = !waiting && Self::forward(&sessions, peer_device_id, frame.clone(), order);
            if !sent {
                sessions
                    .pending_frames
                    .entry(peer_device_id.to_string())
                    .or_default()
                    .push(frame);
            }
            sent
        };
        if !sent {
            self.wake.notify_one();
        }
    }

    /// Sends the frames that wait for a peer into its running session, as
    /// far as its mailbox takes them, in order. A held session claims only
    /// once (`try_claim_session`), so without this, frames behind a full
    /// mailbox waited until the connection ended. Frames that still wait get
    /// another tick after `PENDING_RETRY`.
    fn forward_pending(&self) {
        let peers: Vec<String> = match self.sessions.lock() {
            Ok(sessions) => sessions
                .pending_frames
                .iter()
                .filter(|(_, queue)| !queue.is_empty())
                .map(|(peer_device_id, _)| peer_device_id.clone())
                .collect(),
            Err(_) => return,
        };
        let mut still_waiting = false;
        for peer_device_id in peers {
            let order = self.channel_order_for(&peer_device_id);
            let Ok(mut sessions) = self.sessions.lock() else {
                return;
            };
            let Some(sender) = order.into_iter().find_map(|kind| {
                sessions
                    .running
                    .get(&(peer_device_id.clone(), kind))
                    .cloned()
            }) else {
                continue;
            };
            let queue = sessions.pending_frames.entry(peer_device_id).or_default();
            while let Some(frame) = queue.first() {
                if sender
                    .frames
                    .try_send(SessionCommand::Forward(frame.clone()))
                    .is_err()
                {
                    break;
                }
                queue.remove(0);
            }
            still_waiting |= !queue.is_empty();
        }
        if still_waiting {
            self.wake_after(PENDING_RETRY);
        }
    }

    fn has_queued_frames(&self, peer_device_id: &str) -> bool {
        self.sessions.lock().is_ok_and(|sessions| {
            sessions
                .pending_frames
                .get(peer_device_id)
                .is_some_and(|q| !q.is_empty())
        })
    }

    /// Ends a running session on this channel. `false` if none ran.
    /// The close signal is independent of queued frames and blocked writes.
    pub fn close_session_on(&self, peer_device_id: &str, kind: ChannelKind) -> bool {
        let sender = match self.sessions.lock() {
            Ok(sessions) => match sessions.running.get(&(peer_device_id.to_string(), kind)) {
                Some(sender) => sender.clone(),
                None => return false,
            },
            Err(_) => return false,
        };
        if sender.frames.is_closed() {
            return false;
        }
        sender.close.notify_one();
        true
    }

    /// For the test switch (debug builds): ends every session on this
    /// channel.
    #[cfg(feature = "devtools")]
    pub fn end_sessions_on(&self, kind: ChannelKind) {
        let peers: Vec<String> = match self.sessions.lock() {
            Ok(sessions) => sessions
                .running
                .keys()
                .filter(|(_, k)| *k == kind)
                .map(|(p, _)| p.clone())
                .collect(),
            Err(_) => return,
        };
        for peer in peers {
            self.close_session_on(&peer, kind);
        }
    }

    /// The space mapping requests that arrived, oldest first, once.
    pub fn take_space_mapping_updates(&self) -> Vec<IncomingSpaceMappingUpdate> {
        let Ok(mut sessions) = self.sessions.lock() else {
            return Vec::new();
        };
        let mut updates: Vec<IncomingSpaceMappingUpdate> = sessions
            .incoming_space_mapping_updates
            .drain()
            .map(|(_, update)| update)
            .collect();
        updates.sort_by(|a, b| a.sent_at.cmp(&b.sent_at));
        updates
    }

    /// How many space mapping requests wait.
    pub fn space_mapping_update_count(&self) -> usize {
        self.sessions
            .lock()
            .map(|sessions| sessions.incoming_space_mapping_updates.len())
            .unwrap_or(0)
    }

    /// How many sessions run.
    pub fn session_count(&self) -> usize {
        self.sessions
            .lock()
            .map(|sessions| sessions.running.len())
            .unwrap_or(0)
    }

    /// Runs the session on a link to `peer_device_id` over `kind`, until it
    /// ends. `Err(link)` gives the link back when one runs already. Returns
    /// the close code the peer ended the link with, if it did.
    async fn hold_session(
        &self,
        link: Box<dyn DataLink>,
        peer_device_id: &str,
        kind: ChannelKind,
        on_held: Box<dyn FnOnce() + Send + '_>,
    ) -> Result<Option<u32>, Box<dyn DataLink>> {
        let (tx, rx) = mpsc::channel(64);
        if !self.try_claim_session(peer_device_id, kind, tx) {
            return Err(link);
        }
        on_held();
        let close_code = self.start_session(link, rx, peer_device_id).await;
        Ok(close_code)
    }

    /// Exchange vectors and updates until the link ends or the channel closes.
    async fn start_session(
        &self,
        mut link: Box<dyn DataLink>,
        rx: mpsc::Receiver<SessionCommand>,
        peer_device_id: &str,
    ) -> Option<u32> {
        let mut close_code = None;
        let kind = link.kind();
        let _session = SessionGuard {
            service: self,
            peer_device_id,
            kind,
        };
        let mut partial_updates = HashMap::new();
        let close = self
            .sessions
            .lock()
            .ok()
            .and_then(|sessions| {
                sessions
                    .running
                    .get(&(peer_device_id.to_string(), kind))
                    .map(|sender| sender.close.clone())
            })
            .unwrap_or_default();

        match link.remove_sender() {
            Ok(mut sender) => {
                // One writer future completes each frame before it reads the next queued frame.
                let outbound = self.send_session_frames(sender.as_mut(), rx, peer_device_id, kind);
                tokio::pin!(outbound);
                let mut comparison = tokio::time::interval(COMPARE_INTERVAL);
                loop {
                    tokio::select! {
                        _ = close.notified() => {
                            link.close(CLOSE_BYE, "bye");
                            break;
                        }
                        result = &mut outbound => {
                            if let Err(err) = result {
                                log::info!("[exchange] {peer_device_id} {kind:?}: send error: {err}");
                            }
                            link.close(CLOSE_BYE, "bye");
                            break;
                        }
                        _ = comparison.tick() => self.start_comparison(),
                        inbound = recv_frame(link.as_mut()) => {
                            let frame = match inbound {
                                Some(Ok(frame)) => frame,
                                Some(Err(err)) => {
                                    let from = link.peer_addr().unwrap_or_else(|| "?".to_string());
                                    log::info!("[exchange] {peer_device_id} {kind:?} from {from}: link error: {err}");
                                    link.close(CLOSE_BYE, "bye");
                                    break;
                                }
                                None => {
                                    let why = link.close_reason().unwrap_or_default();
                                    log::info!("[exchange] {peer_device_id} {kind:?}: peer closed the link {why}");
                                    close_code = link.close_code();
                                    break;
                                }
                            };
                            if !self.channels.is_enabled(peer_device_id, kind) {
                                link.close(CLOSE_BYE, "bye");
                                break;
                            }
                            self.receive_frame(frame, peer_device_id, &mut partial_updates).await;
                        }
                    }
                }
            }
            Err(err) => {
                log::warn!("[exchange] {peer_device_id} {kind:?}: sender error: {err}");
                link.close(CLOSE_BYE, "bye");
            }
        }

        close_code
    }

    async fn send_session_frames(
        &self,
        sender: &mut dyn DataLinkSender,
        mut rx: mpsc::Receiver<SessionCommand>,
        peer_device_id: &str,
        kind: ChannelKind,
    ) -> Result<(), String> {
        // Keep the diagnostic address before queued session frames.
        if kind == ChannelKind::Network {
            if let Some(address) = crate::services::device_service::local_bluetooth_address().await
            {
                sender
                    .send_frame(&PeerFrame::BluetoothAddressUpdate { address })
                    .await?;
            }
        }
        while let Some(SessionCommand::Forward(frame)) = rx.recv().await {
            // A queued frame cannot keep an ended local mapping alive.
            let allowed = self.channels.is_enabled(peer_device_id, kind)
                && match &frame {
                    PeerFrame::SpaceVersionVector { space_id, .. }
                    | PeerFrame::SpaceUpdates { space_id, .. } => self
                        .mappings
                        .is_active(peer_device_id, space_id)
                        .unwrap_or(false),
                    PeerFrame::SpaceMappingUpdate {
                        mapped_space_ids, ..
                    } => mapped_space_ids
                        .iter()
                        .all(|id| self.mappings.is_active(peer_device_id, id).unwrap_or(false)),
                    _ => true,
                };
            if allowed {
                sender.send_frame(&frame).await?;
            }
        }
        Ok(())
    }

    async fn receive_frame(
        &self,
        frame: PeerFrame,
        peer_device_id: &str,
        partial_updates: &mut HashMap<String, IncomingSpaceUpdates>,
    ) {
        match frame {
            PeerFrame::SpaceVersionVector { space_id, version_vector } => {
                if !self.mappings.is_active(peer_device_id, &space_id).unwrap_or(false) { return; }
                let Ok(bytes) = STANDARD.decode(version_vector) else { return; };
                if let Ok(mut sessions) = self.sessions.lock() {
                    sessions.incoming_vectors.push((peer_device_id.to_string(), space_id, bytes));
                }
                self.wake.notify_one();
            }
            PeerFrame::SpaceUpdates { space_id, updates, update_id, offset, total_len } => {
                if !self.mappings.is_active(peer_device_id, &space_id).unwrap_or(false) {
                    partial_updates.remove(&space_id);
                    return;
                }
                let Ok(bytes) = STANDARD.decode(updates) else { return; };
                if offset == 0 {
                    partial_updates.insert(space_id.clone(), IncomingSpaceUpdates {
                        update_id: update_id.clone(), total_len, bytes: Vec::new(),
                    });
                }
                let Some(partial) = partial_updates.get_mut(&space_id) else { return; };
                if partial.update_id != update_id { return; }
                if partial.total_len != total_len || partial.bytes.len() != offset
                    || bytes.is_empty() || bytes.len() > total_len.saturating_sub(offset)
                {
                    partial_updates.remove(&space_id);
                    return;
                }
                partial.bytes.extend_from_slice(&bytes);
                if partial.bytes.len() != total_len { return; }
                let bytes = partial_updates.remove(&space_id).unwrap().bytes;
                if let Ok(mut sessions) = self.sessions.lock() {
                    sessions.incoming_updates.push((peer_device_id.to_string(), space_id, bytes));
                }
                self.wake.notify_one();
            }
            PeerFrame::SpaceMappingUpdate { mapped_space_ids, custom_spaces, sent_at } => {
                let first_space_id = mapped_space_ids.first().cloned().unwrap_or_else(|| "none".to_string());
                let key = format!("{peer_device_id}:{first_space_id}:{sent_at}");
                let update = IncomingSpaceMappingUpdate {
                    from_device_id: peer_device_id.to_string(),
                    mapped_space_ids,
                    custom_spaces,
                    sent_at,
                };
                if let Ok(mut sessions) = self.sessions.lock() {
                    sessions.incoming_space_mapping_updates.insert(key, update);
                }
                // The frontend takes it.
                self.bus.publish(Event::SpaceMappingRequestsChanged);
            }
            PeerFrame::BluetoothAddressUpdate { address } => {
                let Some(address) = crate::services::device_service::normalize_bluetooth_address(&address) else {
                    return;
                };
                // Diagnostics only, onto a channel that exists.
                self.channels.record_address(peer_device_id, ChannelKind::Bluetooth, &address);
            }
            // Frames before a session go to `DeviceService`, never here.
            PeerFrame::PairStart(_)
            | PeerFrame::PairAccept(_)
            | PeerFrame::PairComplete(_)
            | PeerFrame::IdentifyDevice { .. }
            | PeerFrame::DeviceIdentified { .. }
            // A frame type this build does not know: skipped, so that the
            // session keeps running.
            | PeerFrame::Unknown => {}
        }
    }

    /// The checks of a sync connection a peer opened: who it is (the key
    /// TLS proved), whether the channel is on here, and whether it crosses
    /// this device's own connection. Then the session runs, or the
    /// connection closes with a code (`CLOSE_*`).
    async fn accept_session(&self, mut link: Box<dyn DataLink>) {
        let kind = link.kind();
        let from_addr = link.peer_addr().unwrap_or_default();
        let device_id = link.peer_key().and_then(|key| {
            self.devices
                .find(crate::repositories::DeviceFilter::PinnedKey(&key))
                .ok()
                .flatten()
                .map(|device| device.peer_device_id)
        });
        let Some(device_id) = device_id else {
            log::warn!("[space_sync][accept] {kind:?} session from {from_addr} rejected: its key is pinned for no pair");
            link.close(CLOSE_NOT_PAIRED, "not paired; pair the devices again");
            return;
        };
        log::info!("[space_sync][accept] {kind:?} session from {device_id} via {from_addr}");

        // ADR-0011 D3: a session needs the channel On here too. A peer whose
        // own switch is on keeps connecting. A missing or unreadable row is
        // Off.
        let on = self
            .channels
            .find(&device_id, kind)
            .is_some_and(|channel| channel.enabled);
        if !on {
            log::warn!("[space_sync][accept] {kind:?} session from {device_id} rejected: the channel is off for this pair");
            link.close(CLOSE_CHANNEL_OFF, "the channel is off for this pair");
            if kind == ChannelKind::Bluetooth {
                self.bluetooth.note_refused(&device_id);
            }
            return;
        }

        // Both devices connected at once: the connection from the smaller
        // device id is kept on both sides.
        let connecting = self.channel(kind).connecting(&device_id);
        if connecting && self.identity.device_id.as_str() < device_id.as_str() {
            log::info!("[space_sync][accept] {kind:?} session from {device_id} rejected: this device's connection is kept");
            link.close(
                CLOSE_CROSSED,
                "crossed connections: the other device's connection is kept",
            );
            return;
        }

        // A held session ends only when its connection drops, so a peer
        // that connects again started again, and the old connection is
        // dead: the old session goes. Wait until it released its slot.
        if self.close_session_on(&device_id, kind) {
            log::info!("[space_sync][accept] {kind:?} {device_id} connected again; closing its held session");
            let until = tokio::time::Instant::now() + HELD_SESSION_RELEASE_WAIT;
            while self.has_session_on(&device_id, kind) && tokio::time::Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }

        let held = self
            .hold_session(
                link,
                &device_id,
                kind,
                Box::new(|| {
                    log::info!("[space_sync][accept] {kind:?} session with {device_id} accepted");
                }),
            )
            .await;
        match held {
            // The BLE link closes in ble-gatt-iroh once no iroh connection
            // is left on it, after the close frame went out.
            Ok(_) => {}
            Err(mut link) => {
                log::warn!("[space_sync][accept] {kind:?} session from {device_id} rejected: a session is already active");
                link.close(
                    CLOSE_SESSION_ACTIVE,
                    "a session is already active on this channel",
                );
            }
        }
    }

    // ---- Channel order ----

    /// Reads, for each paired device, which channel a frame goes over
    /// first (the primary, ADR-0007).
    fn record_channel_order(&self, peer_device_ids: &[String]) {
        let orders: Vec<(String, [ChannelKind; 2])> = peer_device_ids
            .iter()
            .map(|peer| {
                (
                    peer.clone(),
                    Self::channel_order(self.channels.primary_kind(peer)),
                )
            })
            .collect();
        if let Ok(mut order) = self.channel_order.lock() {
            order.clear();
            order.extend(orders);
        }
    }

    /// The channels a frame for `peer_device_id` goes over, in order.
    pub fn channel_order_for(&self, peer_device_id: &str) -> [ChannelKind; 2] {
        self.channel_order
            .lock()
            .ok()
            .and_then(|order| order.get(peer_device_id).copied())
            .unwrap_or_else(|| Self::channel_order(None))
    }

    /// The primary first (ADR-0007), otherwise Network first.
    fn channel_order(primary: Option<ChannelKind>) -> [ChannelKind; 2] {
        match primary {
            Some(ChannelKind::Bluetooth) => [ChannelKind::Bluetooth, ChannelKind::Network],
            _ => [ChannelKind::Network, ChannelKind::Bluetooth],
        }
    }

    // ---- The tick ----

    /// Compare vectors independently of the selected quest values.
    pub fn compare(&self) -> Result<SpaceSyncComparison, String> {
        self.check_running()?;
        let _comparison = self.comparison_lock.lock().map_err(|e| e.to_string())?;
        self.check_running()?;
        if let Ok(mut at) = self.compared_at.lock() {
            *at = Some(Instant::now());
        }
        let peers = self.devices.ids();
        self.record_channel_order(&peers);
        self.forward_pending();
        self.network.clone().connect_paired_devices();
        if self.activity_ready() {
            self.bluetooth.clone().connect_paired_devices();
        }
        #[cfg(target_os = "android")]
        if self.activity_ready() {
            start_sync_service_once();
        }
        let (vectors, updates) = {
            let mut sessions = self.sessions.lock().map_err(|e| e.to_string())?;
            (
                std::mem::take(&mut sessions.incoming_vectors),
                std::mem::take(&mut sessions.incoming_updates),
            )
        };
        for (peer, space, bytes) in vectors {
            self.check_running()?;
            if !self.mappings.is_active(&peer, &space)? {
                continue;
            }
            let equal = self.docs.compare_version_vector(&space, &bytes)?;
            self.sessions
                .lock()
                .map_err(|e| e.to_string())?
                .peer_version_vectors
                .insert((peer.clone(), space.clone()), bytes.clone());
            self.bus.publish(Event::SyncQueueChanged);
            if equal {
                self.mappings.record_synced(&peer, &space, &utc_now())?;
            } else {
                let updates = self.docs.export_updates(&space, &bytes)?;
                if !updates.is_empty() {
                    let update_id = uuid::Uuid::new_v4().to_string();
                    // Encoding expands the bytes. Half the frame budget leaves
                    // room for base64 and the JSON envelope on both channels.
                    let chunk_len = crate::services::channel_service::iroh_link::MAX_FRAME_LEN / 2;
                    for (index, chunk) in updates.chunks(chunk_len).enumerate() {
                        self.queue_for_peer(
                            &peer,
                            PeerFrame::SpaceUpdates {
                                space_id: space.clone(),
                                updates: STANDARD.encode(chunk),
                                update_id: update_id.clone(),
                                offset: index * chunk_len,
                                total_len: updates.len(),
                            },
                        );
                    }
                }
                self.send_vector(&peer, &space)?;
            }
        }
        for (peer, space, bytes) in updates {
            self.check_running()?;
            if !self.mappings.is_active(&peer, &space)? {
                continue;
            }
            let before = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
            let first = self
                .mappings
                .rows(&peer)?
                .iter()
                .any(|(id, synced, _, _)| id == &space && synced.is_none());
            if let Err(error) = self.docs.import_updates(&space, &bytes) {
                log::warn!("[space-sync] import failed for {space}: {error}");
                continue;
            }
            self.mappings.record_synced(&peer, &space, &utc_now())?;
            let references_moved = self.quests.move_stored_quest_references()?;
            let after = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
            self.publish_changes(&before, &after, false);
            if first || references_moved {
                self.bus.publish(Event::SpaceDataChanged);
            } else if before.spaces.get(&space).map(|s| (&s.name, &s.created_at))
                != after.spaces.get(&space).map(|s| (&s.name, &s.created_at))
            {
                self.bus.publish(Event::SpaceUpdated {
                    space_id: space.clone(),
                });
            }
            self.bus.publish(Event::SyncQueueChanged);
            if before.vectors != after.vectors {
                self.wake();
            }
            self.send_vector(&peer, &space)?;
        }
        let mut comparisons = Vec::new();
        let settled = self
            .edited_at
            .lock()
            .map_err(|e| e.to_string())?
            .is_none_or(|at| at.elapsed() >= EDIT_SETTLE);
        if !settled {
            let remaining = self
                .edited_at
                .lock()
                .map_err(|e| e.to_string())?
                .map(|at| EDIT_SETTLE.saturating_sub(at.elapsed()))
                .unwrap_or_default();
            self.wake_after(remaining);
        }
        let requested = settled
            && self
                .comparison_requested
                .swap(false, std::sync::atomic::Ordering::AcqRel);
        for peer in peers {
            if !requested || !self.has_any_session(&peer) {
                continue;
            }
            let mut sent_vectors = 0;
            for space in self.mappings.active(&peer)? {
                self.send_vector(&peer, &space)?;
                sent_vectors += 1;
            }
            comparisons.push(SpaceSyncPeerComparison {
                peer_device_id: peer,
                sent_vectors,
            });
        }
        Ok(SpaceSyncComparison {
            peers: comparisons,
            compared_at: utc_now(),
        })
    }

    fn send_vector(&self, peer: &str, space: &str) -> Result<(), String> {
        self.queue_for_peer(
            peer,
            PeerFrame::SpaceVersionVector {
                space_id: space.to_string(),
                version_vector: STANDARD.encode(self.docs.version_vector(space)?),
            },
        );
        Ok(())
    }

    /// One desktop CLI-import pass. The caller schedules the returned reminder
    /// quest ids through ReminderService::schedule_reminders after this call.
    /// A failed pass retains its previous values for the next call.
    pub fn compare_cli_updates(&self) -> Result<Vec<String>, String> {
        let _comparison = self.comparison_lock.lock().map_err(|e| e.to_string())?;
        self.check_running()?;
        let mut previous_rows = self.cli_rows.lock().map_err(|e| e.to_string())?;
        let mut pending = self.cli_before.lock().map_err(|e| e.to_string())?;
        let next_rows = Self::local_rows(&self.spaces)?;
        if let Some((rows, _)) = previous_rows.as_ref() {
            for (id, _) in rows {
                if !next_rows.0.iter().any(|(next, _)| next == id) {
                    self.docs.release_space(id);
                }
            }
        }
        for (id, _) in &next_rows.0 {
            self.docs.space_status(id)?;
        }
        if pending.is_none() {
            let mut before = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
            if let Some((_, reminders)) = previous_rows.as_ref() {
                for (id, rows) in reminders {
                    before.reminders.insert(id.clone(), rows.clone());
                }
            }
            *pending = Some(before);
        }
        let before = pending.as_ref().ok_or("CLI comparison state is missing")?;
        let changed_spaces = self.docs.compare_update_files()?;
        let next_rows = Self::local_rows(&self.spaces)?;
        if changed_spaces.is_empty() && previous_rows.as_ref() == Some(&next_rows) {
            let spaces = self.docs.list_spaces()?;
            let mut same_vectors = before.vectors.len() == spaces.len();
            for space in spaces {
                if before.vectors.get(&space.id) != Some(&self.docs.version_vector(&space.id)?) {
                    same_vectors = false;
                    break;
                }
            }
            if same_vectors {
                return Ok(Vec::new());
            }
        }
        let references_moved = self.quests.move_stored_quest_references()?;
        let next_rows = Self::local_rows(&self.spaces)?;
        let after = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
        let local_spaces_changed = previous_rows
            .as_ref()
            .is_some_and(|(spaces, _)| spaces != &next_rows.0);
        let space_removed = previous_rows.as_ref().is_some_and(|(spaces, _)| {
            spaces
                .iter()
                .any(|(id, _)| !next_rows.0.iter().any(|(next, _)| next == id))
        });
        let changed_quests = before.publish(&after, &self.bus, space_removed);
        if local_spaces_changed || references_moved {
            self.bus.publish(Event::SpaceDataChanged);
        }
        for (id, space) in &after.spaces {
            if before
                .spaces
                .get(id)
                .is_some_and(|old| old.name != space.name || old.created_at != space.created_at)
            {
                self.bus.publish(Event::SpaceUpdated {
                    space_id: id.clone(),
                });
            }
        }
        let mut reminders_changed = BTreeSet::new();
        if let Some((_, old_reminders)) = previous_rows.as_ref() {
            for id in old_reminders.keys().chain(next_rows.1.keys()) {
                let rules = |rows: Option<&Vec<crate::models::Reminder>>| {
                    let mut values = rows
                        .into_iter()
                        .flatten()
                        .map(|row| {
                            (
                                row.id.clone(),
                                row.quest_id.clone(),
                                row.kind.clone(),
                                row.mm_offset,
                                (row.kind == crate::models::reminder::REMINDER_ABSOLUTE)
                                    .then(|| row.due_at_utc.clone())
                                    .flatten(),
                            )
                        })
                        .collect::<Vec<_>>();
                    values.sort();
                    values
                };
                if !changed_quests.contains(id)
                    && rules(old_reminders.get(id)) != rules(next_rows.1.get(id))
                {
                    reminders_changed.insert(id.clone());
                }
            }
        }
        if before.vectors != after.vectors || !changed_spaces.is_empty() {
            self.bus.publish(Event::SyncQueueChanged);
            self.wake();
        }
        *previous_rows = Some(next_rows);
        *pending = Some(after);
        Ok(reminders_changed.into_iter().collect())
    }

    /// Publish an app write or peer import and retain already published identities
    /// in the CLI comparison. Unrelated imported identities remain to be compared.
    pub fn publish_changes(
        &self,
        before: &state::SpaceState,
        after: &state::SpaceState,
        space_deleted: bool,
    ) -> BTreeSet<String> {
        self.publish_notification_changes(before, after, space_deleted, false)
    }

    fn publish_notification_changes(
        &self,
        before: &state::SpaceState,
        after: &state::SpaceState,
        space_deleted: bool,
        imported: bool,
    ) -> BTreeSet<String> {
        let changed = if imported {
            before.publish_import(after, &self.bus, space_deleted)
        } else {
            before.publish(after, &self.bus, space_deleted)
        };
        if let Ok(mut baseline) = self.cli_before.lock() {
            if let Some(baseline) = baseline.as_mut() {
                for id in &changed {
                    if let Some(value) = after.quests.get(id) {
                        baseline.quests.insert(id.clone(), value.clone());
                    } else {
                        baseline.quests.remove(id);
                    }
                    if let Some(rows) = after.reminders.get(id) {
                        baseline.reminders.insert(id.clone(), rows.clone());
                    } else {
                        baseline.reminders.remove(id);
                    }
                }
                for (id, value) in &after.spaces {
                    if before.spaces.get(id) != Some(value) {
                        baseline.spaces.insert(id.clone(), value.clone());
                    }
                }
                for id in before.spaces.keys() {
                    if !after.spaces.contains_key(id) {
                        baseline.spaces.remove(id);
                    }
                }
            }
        }
        if let Ok(mut rows) = self.cli_rows.lock() {
            if let Some((_, reminders)) = rows.as_mut() {
                for id in &changed {
                    if let Some(value) = after.reminders.get(id) {
                        reminders.insert(id.clone(), value.clone());
                    } else {
                        reminders.remove(id);
                    }
                }
            }
        }
        changed
    }

    /// Serialize a local write with peer and CLI imports, then publish selected facts.
    pub fn update_local<T>(
        &self,
        space_deleted: bool,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.update_local_notifications(space_deleted, false, write)
    }

    /// Keep backup events separate from normal notification cancellation.
    #[cfg(any(feature = "ui-plane", test))]
    pub(crate) fn import_local<T>(
        &self,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.update_local_notifications(false, true, write)
    }

    fn update_local_notifications<T>(
        &self,
        space_deleted: bool,
        imported: bool,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let _comparison = self
            .comparison_lock
            .lock()
            .map_err(|error| error.to_string())?;
        self.check_running()?;
        let order_before: BTreeMap<_, _> = Self::local_rows(&self.spaces)?.0.into_iter().collect();
        let before = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
        let result = write();
        let references_moved = self.quests.move_stored_quest_references()?;
        let after = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
        self.publish_notification_changes(
            &before,
            &after,
            space_deleted,
            imported && result.is_ok(),
        );
        for (id, value) in &after.spaces {
            if before
                .spaces
                .get(id)
                .is_some_and(|old| old.name != value.name || old.created_at != value.created_at)
            {
                self.bus.publish(Event::SpaceUpdated {
                    space_id: id.clone(),
                });
            }
        }
        let order_after: BTreeMap<_, _> = Self::local_rows(&self.spaces)?.0.into_iter().collect();
        self.record_local_spaces(&order_before, &order_after);
        if references_moved
            || order_before != order_after
            || before.spaces.keys().ne(after.spaces.keys())
        {
            self.bus.publish(Event::SpaceDataChanged);
        }
        if before.vectors != after.vectors {
            self.bus.publish(Event::SyncQueueChanged);
            self.wake();
        }
        result
    }

    pub fn record_local_spaces(
        &self,
        before: &BTreeMap<String, i64>,
        after: &BTreeMap<String, i64>,
    ) {
        if let Ok(mut rows) = self.cli_rows.lock() {
            if let Some((spaces, _)) = rows.as_mut() {
                for id in before.keys().chain(after.keys()) {
                    if before.get(id) == after.get(id) {
                        continue;
                    }
                    spaces.retain(|(existing, _)| existing != id);
                    if let Some(order) = after.get(id) {
                        spaces.push((id.clone(), *order));
                    }
                }
                spaces.sort();
            }
        }
    }

    fn local_rows(spaces: &SpaceRepository) -> Result<LocalRows, String> {
        spaces.local_data().read(|db| {
            let mut local_spaces = db
                .list_spaces()?
                .into_iter()
                .map(|row| (row.id, row.item_order))
                .collect::<Vec<_>>();
            local_spaces.sort();
            let mut reminders: BTreeMap<String, Vec<crate::models::Reminder>> = BTreeMap::new();
            for row in db.list_reminders()? {
                reminders.entry(row.quest_id.clone()).or_default().push(row);
            }
            for rows in reminders.values_mut() {
                rows.sort_by(|a, b| a.id.cmp(&b.id));
            }
            Ok((local_spaces, reminders))
        })
    }

    // ---- Space mappings ----

    pub fn list_mappings(&self, peer: &str) -> Result<Vec<String>, String> {
        self.mappings.active(peer)
    }

    pub fn update_mappings(&self, peer: &str, ids: Vec<String>) -> Result<Vec<String>, String> {
        let before: BTreeSet<_> = self.mappings.active(peer)?.into_iter().collect();
        let desired = mapping::normalized_space_ids(ids);
        let requested: Vec<_> = desired
            .iter()
            .filter(|id| !before.contains(*id))
            .cloned()
            .collect();
        if !requested.is_empty() && !self.is_peer_reachable(peer) {
            return Err(PEER_NOT_REACHABLE.to_string());
        }
        let mapped =
            mapping::set_mappings(&self.devices, &self.spaces, &self.mappings, peer, desired)?;
        if let Ok(mut sessions) = self.sessions.lock() {
            if let Some(frames) = sessions.pending_frames.get_mut(peer) {
                frames.retain(|frame| match frame {
                    PeerFrame::SpaceVersionVector { space_id, .. }
                    | PeerFrame::SpaceUpdates { space_id, .. } => mapped.contains(space_id),
                    _ => true,
                });
            }
        }
        let custom = mapping::custom_space_descriptors(&self.spaces, &requested)?;
        for id in requested {
            let descriptors = custom
                .iter()
                .filter(|space| space.space_id == id)
                .cloned()
                .collect::<Vec<_>>();
            self.send_mapping_update(peer, &[id], &descriptors)?;
        }
        self.wake();
        self.bus.publish(Event::SyncQueueChanged);
        Ok(mapped)
    }

    pub fn accept_remote_mappings(
        &self,
        peer: &str,
        ids: Vec<String>,
        custom: Vec<CustomSpaceDescriptor>,
    ) -> Result<SpaceMappingApplyResult, String> {
        let (resolved, unresolved_custom_spaces) =
            mapping::partition_remote_mapped_spaces(&self.spaces, ids, custom)?;
        let mut desired = self.mappings.active(peer)?;
        desired.extend(resolved);
        let mapped_space_ids =
            mapping::set_mappings(&self.devices, &self.spaces, &self.mappings, peer, desired)?;
        self.bus.publish(Event::SpaceDataChanged);
        self.bus.publish(Event::SyncQueueChanged);
        self.wake();
        Ok(SpaceMappingApplyResult {
            mapped_space_ids,
            unresolved_custom_spaces,
        })
    }

    pub fn set_custom_space_mapping(
        &self,
        peer: &str,
        remote_space_id: String,
        remote_space_name: Option<String>,
        resolution_mode: SpaceResolutionMode,
        existing_space_id: Option<String>,
    ) -> Result<SpaceMappingApplyResult, String> {
        let _comparison = self
            .comparison_lock
            .lock()
            .map_err(|error| error.to_string())?;
        self.check_running()?;
        let order_before: BTreeMap<_, _> = Self::local_rows(&self.spaces)?.0.into_iter().collect();
        if mapping::is_builtin_space_id(&remote_space_id) {
            return Err("expected a custom space id".to_string());
        }
        let before = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
        match resolution_mode {
            SpaceResolutionMode::CreateNew => {
                let name = remote_space_name
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| mapping::placeholder_space_name(&remote_space_id));
                mapping::create_space(self.docs.as_ref(), &self.spaces, &remote_space_id, &name)?;
            }
            SpaceResolutionMode::UseExisting => mapping::move_space(
                self.docs.as_ref(),
                &self.spaces,
                &self.quests,
                &self.mappings,
                existing_space_id
                    .as_deref()
                    .ok_or("existing_space_id is required")?,
                &remote_space_id,
                remote_space_name.as_deref(),
            )?,
        }
        let mut desired = self.mappings.active(peer)?;
        desired.push(remote_space_id);
        let mapped_space_ids =
            mapping::set_mappings(&self.devices, &self.spaces, &self.mappings, peer, desired)?;
        let after = state::SpaceState::get(self.docs.as_ref(), &self.reminders)?;
        self.publish_changes(&before, &after, true);
        for (id, value) in &after.spaces {
            if before
                .spaces
                .get(id)
                .is_some_and(|old| old.name != value.name || old.created_at != value.created_at)
            {
                self.bus.publish(Event::SpaceUpdated {
                    space_id: id.clone(),
                });
            }
        }
        let order_after: BTreeMap<_, _> = Self::local_rows(&self.spaces)?.0.into_iter().collect();
        self.record_local_spaces(&order_before, &order_after);
        self.bus.publish(Event::SpaceDataChanged);
        self.bus.publish(Event::SyncQueueChanged);
        self.wake();
        self.send_mapping_update(
            peer,
            &mapped_space_ids,
            &mapping::custom_space_descriptors(&self.spaces, &mapped_space_ids)?,
        )?;
        Ok(SpaceMappingApplyResult {
            mapped_space_ids,
            unresolved_custom_spaces: Vec::new(),
        })
    }

    fn send_mapping_update(
        &self,
        peer: &str,
        ids: &[String],
        custom: &[CustomSpaceDescriptor],
    ) -> Result<(), String> {
        if !self.is_peer_reachable(peer) {
            return Err(PEER_NOT_REACHABLE.to_string());
        }
        self.queue_for_peer(
            peer,
            PeerFrame::SpaceMappingUpdate {
                mapped_space_ids: ids.to_vec(),
                custom_spaces: custom.to_vec(),
                sent_at: utc_now(),
            },
        );
        Ok(())
    }

    fn is_peer_reachable(&self, peer: &str) -> bool {
        [ChannelKind::Network, ChannelKind::Bluetooth]
            .into_iter()
            .any(|kind| self.channels.is_enabled(peer, kind) && self.has_session_on(peer, kind))
    }

    pub fn status(&self, peer_device_id: Option<String>) -> Result<SpaceSyncStatus, String> {
        let mut status = SpaceSyncStatus {
            peer_device_id: peer_device_id.clone(),
            mapped_space_ids: Vec::new(),
            last_synced_at: None,
            last_synced_at_by_space: BTreeMap::new(),
            end_of_sync_at_by_space: BTreeMap::new(),
        };
        if let Some(peer) = peer_device_id {
            for (space, synced, ended, _) in self.mappings.rows(&peer)? {
                if ended.is_none() {
                    status.mapped_space_ids.push(space.clone());
                    status.last_synced_at_by_space.insert(space, synced);
                } else {
                    status.end_of_sync_at_by_space.insert(space, ended);
                }
            }
            status.last_synced_at = status
                .last_synced_at_by_space
                .values()
                .flatten()
                .max()
                .cloned();
        }
        Ok(status)
    }

    pub fn queue_summary(&self, peer_device_id: String) -> Result<SyncQueueSummary, String> {
        let mapped = self.mappings.active(&peer_device_id)?;
        let mut synced;
        let vectors = self
            .sessions
            .lock()
            .map_err(|e| e.to_string())?
            .peer_version_vectors
            .clone();
        synced = vectors.keys().any(|(peer, _)| peer == &peer_device_id);
        for space in &mapped {
            let equal = match vectors.get(&(peer_device_id.clone(), space.clone())) {
                Some(vector) => self.docs.compare_version_vector(space, vector)?,
                None => false,
            };
            synced &= equal;
        }
        let last_synced_at = self
            .mappings
            .rows(&peer_device_id)?
            .into_iter()
            .filter(|(_, _, ended, _)| ended.is_none())
            .filter_map(|(_, at, _, _)| at)
            .max();
        let other_version = (self.channel(ChannelKind::Network).has_other_version(&peer_device_id) || self.channel(ChannelKind::Bluetooth).has_other_version(&peer_device_id)).then(|| {
            use crate::services::update_recovery::{detect_install_channel, InstallChannel};
            match detect_install_channel() {
                InstallChannel::AppImage => "Update Fini on both devices. Download and replace the AppImage, then open Fini again.",
                InstallChannel::Flatpak => "Update Fini on both devices. Run `flatpak update`, then open Fini again.",
                InstallChannel::LinuxPackage => "Update Fini on both devices through the system package manager, then open Fini again.",
                InstallChannel::DevBuild => "Rebuild both devices with the same version of Fini, then open Fini again.",
                _ => "Install the same current Fini release on both devices, then open Fini again.",
            }.to_string()
        });
        Ok(SyncQueueSummary {
            peer_device_id,
            synced,
            last_synced_at,
            other_version,
        })
    }
}

#[async_trait]
impl SessionHandler for SpaceSyncService {
    fn has_session(&self, peer_device_id: &str, kind: ChannelKind) -> bool {
        self.has_session_on(peer_device_id, kind)
    }

    async fn hold<'a>(
        &'a self,
        link: Box<dyn DataLink>,
        peer_device_id: &'a str,
        kind: ChannelKind,
        on_held: Box<dyn FnOnce() + Send + 'a>,
    ) -> Result<Option<u32>, Box<dyn DataLink>> {
        self.hold_session(link, peer_device_id, kind, on_held).await
    }

    async fn accept(&self, link: Box<dyn DataLink>) {
        self.accept_session(link).await;
    }
}

/// Starts the Android foreground service that keeps this process alive in
/// the background, once. Only with the Nearby Devices permission: Android
/// 14 and later need it for a `connectedDevice` service, and the start
/// would end the process without it. Without the permission, or when the
/// call does not get to Kotlin, the next tick tries again. When Android
/// refuses the start, Kotlin tries again (`SyncForegroundService.startIfRefused`).
#[cfg(target_os = "android")]
fn start_sync_service_once() {
    if !crate::services::ble_plugin::permission_granted() {
        return;
    }
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    start_until_success(&STARTED, || {
        crate::utils::android_context::call_static_context_void(
            "com.fini.app.SyncForegroundService",
            "start",
        )
    });
}

/// Runs `start` while `done` is false, and sets `done` only when `start`
/// succeeds, so that a failed start runs again on the next call. Two calls
/// at the same time do not both run `start`.
#[cfg(any(target_os = "android", test))]
fn start_until_success(
    done: &std::sync::atomic::AtomicBool,
    start: impl FnOnce() -> Result<(), String>,
) -> bool {
    use std::sync::atomic::Ordering;
    if done
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    match start() {
        Ok(()) => true,
        Err(err) => {
            log::warn!("[space-sync] foreground service start failed; trying again on the next tick: {err}");
            done.store(false, Ordering::Release);
            false
        }
    }
}

#[path = "space-sync/mapping.rs"]
mod mapping;
#[path = "space-sync/state.rs"]
pub mod state;

// ---- What the sessions receive, waiting for a tick ----

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncomingSpaceMappingUpdate {
    pub from_device_id: String,
    pub mapped_space_ids: Vec<String>,
    pub custom_spaces: Vec<CustomSpaceDescriptor>,
    pub sent_at: String,
}

/// A session owns its partial transfers. Disconnecting discards them; the
/// next version-vector comparison resends the still-missing durable updates.
struct IncomingSpaceUpdates {
    update_id: String,
    total_len: usize,
    bytes: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repositories::{DbDataSource, DieselDbDataSource, LoroSpaceDocDataSource};
    use crate::services::db::DbPool;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
    use uuid::Uuid;

    #[test]
    fn foreground_service_start_runs_again_only_after_a_failure() {
        let started = AtomicBool::new(false);
        let mut calls = 0;
        let ran = start_until_success(&started, || {
            calls += 1;
            Err("loading com.fini.app.SyncForegroundService failed".to_string())
        });
        assert!(!ran);
        let ran = start_until_success(&started, || {
            calls += 1;
            Ok(())
        });
        assert!(ran);
        let ran = start_until_success(&started, || {
            calls += 1;
            Ok(())
        });
        assert!(!ran);
        assert_eq!(calls, 2);
    }

    struct Fixture {
        service: Arc<SpaceSyncService>,
        app_dir: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir =
                std::env::temp_dir().join(format!("fini-space-sync-specs-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self::open(&dir)
        }

        fn open(dir: &Path) -> Self {
            let db: Arc<dyn DbDataSource> = Arc::new(DieselDbDataSource::new(
                DbPool::open_for_test(&dir.join("fini.db")),
            ));
            let docs: Arc<dyn SpaceDocDataSource> =
                Arc::new(LoroSpaceDocDataSource::new(dir).unwrap());
            let devices = Arc::new(DeviceRepository::new(db.clone()));
            if !devices.is_paired("peer-a") {
                devices.update("peer-a", "Peer A", None).unwrap();
            }
            let identity = devices.update_identity(dir).unwrap();
            let channels = Arc::new(ChannelRepository::new(db.clone()));
            let quests = Arc::new(QuestRepository::new(docs.clone(), db.clone()));
            let reminders = Arc::new(ReminderRepository::new(db.clone(), docs.clone()));
            let spaces = Arc::new(SpaceRepository::new(docs.clone(), db.clone()));
            let mappings = Arc::new(SpaceMappingRepository::new(db));
            let bus = Arc::new(EventBus::default());
            let network = Arc::new(NetworkChannelService::create(
                identity.clone(),
                devices.clone(),
                channels.clone(),
                bus.clone(),
                0,
            ));
            let bluetooth = BluetoothChannelService::new(
                identity.clone(),
                devices.clone(),
                channels.clone(),
                bus.clone(),
            );
            let service = SpaceSyncService::new(SpaceSyncInput {
                identity,
                docs,
                quests,
                reminders,
                spaces,
                mappings,
                devices,
                channels,
                bus,
                network,
                bluetooth,
            })
            .unwrap();
            Self {
                service,
                app_dir: dir.to_path_buf(),
            }
        }

        fn reachable(&self) -> mpsc::Receiver<SessionCommand> {
            let (tx, rx) = mpsc::channel(16);
            assert!(self
                .service
                .try_claim_session("peer-a", ChannelKind::Bluetooth, tx));
            rx
        }

        fn map(&self, space: &str, synced: Option<&str>) {
            self.service
                .mappings
                .start("peer-a", &[space.to_string()])
                .unwrap();
            if let Some(at) = synced {
                self.service
                    .mappings
                    .record_synced("peer-a", space, at)
                    .unwrap();
            }
        }
    }

    #[derive(Default, Clone)]
    struct Link {
        frames: Arc<Mutex<Vec<PeerFrame>>>,
        closed: Arc<Mutex<Option<u32>>>,
        key: Option<String>,
    }

    #[async_trait]
    impl DataLink for Link {
        fn kind(&self) -> ChannelKind {
            ChannelKind::Bluetooth
        }
        async fn send(&mut self, payload: Vec<u8>) -> Result<(), String> {
            self.frames.lock().unwrap().push(
                crate::services::channel_service::codec::decode_frame(&payload)?,
            );
            Ok(())
        }
        fn remove_sender(&mut self) -> Result<Box<dyn DataLinkSender>, String> {
            Ok(Box::new(self.clone()))
        }
        async fn recv(&mut self) -> Option<Result<Vec<u8>, String>> {
            None
        }
        fn peer_key(&self) -> Option<String> {
            self.key.clone()
        }
        fn close(&mut self, code: u32, _reason: &str) {
            *self.closed.lock().unwrap() = Some(code);
        }
    }

    #[async_trait]
    impl DataLinkSender for Link {
        async fn send(&mut self, payload: Vec<u8>) -> Result<(), String> {
            DataLink::send(self, payload).await
        }
    }

    struct PipeSender {
        write: WriteHalf<DuplexStream>,
        started: Arc<tokio::sync::Notify>,
        dropped: Arc<AtomicBool>,
        fail: bool,
    }

    impl Drop for PipeSender {
        fn drop(&mut self) {
            self.dropped
                .store(true, std::sync::atomic::Ordering::Release);
        }
    }

    #[async_trait]
    impl DataLinkSender for PipeSender {
        async fn send(&mut self, payload: Vec<u8>) -> Result<(), String> {
            self.started.notify_one();
            if self.fail {
                return Err("test write failed".to_string());
            }
            self.write
                .write_all(&(payload.len() as u32).to_be_bytes())
                .await
                .map_err(|err| err.to_string())?;
            self.write
                .write_all(&payload)
                .await
                .map_err(|err| err.to_string())
        }
    }

    struct PipeLink {
        read: ReadHalf<DuplexStream>,
        sender: Option<PipeSender>,
        buffer: Vec<u8>,
        closed: Arc<Mutex<Option<u32>>>,
    }

    impl PipeLink {
        fn new(pipe: DuplexStream) -> Self {
            let (read, write) = tokio::io::split(pipe);
            Self {
                read,
                sender: Some(PipeSender {
                    write,
                    started: Arc::new(tokio::sync::Notify::new()),
                    dropped: Arc::new(AtomicBool::new(false)),
                    fail: false,
                }),
                buffer: Vec::new(),
                closed: Arc::default(),
            }
        }

        fn chunk(index: usize, value: u8) -> PeerFrame {
            const CHUNK_LEN: usize = 128 * 1024;
            PeerFrame::SpaceUpdates {
                space_id: "1".to_string(),
                updates: STANDARD.encode(vec![value; CHUNK_LEN]),
                update_id: "test-update".to_string(),
                offset: index * CHUNK_LEN,
                total_len: 3 * CHUNK_LEN,
            }
        }
    }

    #[async_trait]
    impl DataLink for PipeLink {
        fn kind(&self) -> ChannelKind {
            ChannelKind::Bluetooth
        }

        async fn send(&mut self, payload: Vec<u8>) -> Result<(), String> {
            self.sender
                .as_mut()
                .ok_or("test sender removed")?
                .send(payload)
                .await
        }

        fn remove_sender(&mut self) -> Result<Box<dyn DataLinkSender>, String> {
            Ok(Box::new(self.sender.take().ok_or("test sender removed")?))
        }

        async fn recv(&mut self) -> Option<Result<Vec<u8>, String>> {
            loop {
                if self.buffer.len() >= 4 {
                    let len = u32::from_be_bytes(self.buffer[..4].try_into().unwrap()) as usize;
                    if self.buffer.len() >= 4 + len {
                        let frame = self.buffer[4..4 + len].to_vec();
                        self.buffer.drain(..4 + len);
                        return Some(Ok(frame));
                    }
                }
                match self.read.read_buf(&mut self.buffer).await {
                    Ok(0) => return None,
                    Ok(_) => {}
                    Err(err) => return Some(Err(err.to_string())),
                }
            }
        }

        fn close(&mut self, code: u32, _reason: &str) {
            *self.closed.lock().unwrap() = Some(code);
        }
    }

    #[tokio::test]
    async fn sessions_receive_ordered_chunks_while_both_writes_exceed_pipe_capacity() {
        let a = Fixture::new();
        let b = Fixture::new();
        let mut queues = Vec::new();
        for fixture in [&a, &b] {
            fixture.map("1", None);
            fixture
                .service
                .channels
                .update("peer-a", ChannelKind::Bluetooth, true, None)
                .unwrap();
            let (tx, rx) = mpsc::channel(1);
            assert!(fixture.service.try_claim_session(
                "peer-a",
                ChannelKind::Bluetooth,
                tx.clone()
            ));
            queues.push((tx, rx));
        }
        let (a_tx, a_rx) = queues.remove(0);
        let (b_tx, b_rx) = queues.remove(0);
        // Every encoded chunk exceeds each byte pipe's capacity, in both directions.
        let (a_pipe, b_pipe) = tokio::io::duplex(64);
        let drive = async {
            for index in 0..3 {
                a_tx.send(SessionCommand::Forward(PipeLink::chunk(index, index as u8)))
                    .await
                    .unwrap();
                b_tx.send(SessionCommand::Forward(PipeLink::chunk(
                    index,
                    10 + index as u8,
                )))
                .await
                .unwrap();
            }
            for fixture in [&a, &b] {
                loop {
                    let wake = fixture.service.wake.notified();
                    if !fixture
                        .service
                        .sessions
                        .lock()
                        .unwrap()
                        .incoming_updates
                        .is_empty()
                    {
                        break;
                    }
                    wake.await;
                }
            }
            assert!(a.service.close_session_on("peer-a", ChannelKind::Bluetooth));
            assert!(b.service.close_session_on("peer-a", ChannelKind::Bluetooth));
        };
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(
                a.service
                    .start_session(Box::new(PipeLink::new(a_pipe)), a_rx, "peer-a"),
                b.service
                    .start_session(Box::new(PipeLink::new(b_pipe)), b_rx, "peer-a"),
                drive,
            );
        })
        .await
        .expect("both sessions must receive while their writes wait");
        for (fixture, first) in [(&a, 10u8), (&b, 0u8)] {
            let sessions = fixture.service.sessions.lock().unwrap();
            assert!(sessions.running.is_empty());
            assert_eq!(sessions.incoming_updates.len(), 1);
            let expected: Vec<u8> = (first..first + 3)
                .flat_map(|value| vec![value; 128 * 1024])
                .collect();
            assert_eq!(sessions.incoming_updates[0].2, expected);
        }
    }

    #[tokio::test]
    async fn a_close_signal_stops_a_blocked_write_with_a_full_mailbox() {
        let f = Fixture::new();
        f.map("1", None);
        f.service
            .channels
            .update("peer-a", ChannelKind::Bluetooth, true, None)
            .unwrap();
        let (tx, rx) = mpsc::channel(1);
        assert!(f
            .service
            .try_claim_session("peer-a", ChannelKind::Bluetooth, tx.clone()));
        tx.send(SessionCommand::Forward(PipeLink::chunk(0, 1)))
            .await
            .unwrap();
        let (pipe, _peer) = tokio::io::duplex(64);
        let link = PipeLink::new(pipe);
        let started = link.sender.as_ref().unwrap().started.clone();
        let dropped = link.sender.as_ref().unwrap().dropped.clone();
        let closed = link.closed.clone();
        let close = async {
            started.notified().await;
            tx.try_send(SessionCommand::Forward(PipeLink::chunk(1, 2)))
                .unwrap();
            assert_eq!(tx.capacity(), 0);
            assert!(f.service.close_session_on("peer-a", ChannelKind::Bluetooth));
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(f.service.start_session(Box::new(link), rx, "peer-a"), close);
        })
        .await
        .expect("close must not wait for the byte pipe or mailbox");
        assert_eq!(*closed.lock().unwrap(), Some(CLOSE_BYE));
        assert!(dropped.load(std::sync::atomic::Ordering::Acquire));
        assert_eq!(f.service.session_count(), 0);
        assert!(f
            .service
            .sessions
            .lock()
            .unwrap()
            .incoming_updates
            .is_empty());
    }

    #[tokio::test]
    async fn canceling_a_session_releases_its_blocked_writer_and_claim() {
        let f = Fixture::new();
        f.map("1", None);
        f.service
            .channels
            .update("peer-a", ChannelKind::Bluetooth, true, None)
            .unwrap();
        let (tx, rx) = mpsc::channel(1);
        assert!(f
            .service
            .try_claim_session("peer-a", ChannelKind::Bluetooth, tx.clone()));
        tx.send(SessionCommand::Forward(PipeLink::chunk(0, 1)))
            .await
            .unwrap();
        let (pipe, _peer) = tokio::io::duplex(64);
        let link = PipeLink::new(pipe);
        let started = link.sender.as_ref().unwrap().started.clone();
        let dropped = link.sender.as_ref().unwrap().dropped.clone();
        let mut session = Box::pin(f.service.start_session(Box::new(link), rx, "peer-a"));
        tokio::time::timeout(Duration::from_secs(2), async {
            tokio::select! {
                _ = started.notified() => {},
                _ = &mut session => panic!("the session must wait for the byte pipe"),
            }
        })
        .await
        .expect("the writer must start");
        drop(session);
        assert!(dropped.load(std::sync::atomic::Ordering::Acquire));
        assert_eq!(f.service.session_count(), 0);
        assert!(tx.is_closed());
    }

    #[tokio::test]
    async fn session_errors_release_the_writer_and_session() {
        for write_error in [false, true] {
            let f = Fixture::new();
            f.map("1", None);
            f.service
                .channels
                .update("peer-a", ChannelKind::Bluetooth, true, None)
                .unwrap();
            let (tx, rx) = mpsc::channel(1);
            assert!(f
                .service
                .try_claim_session("peer-a", ChannelKind::Bluetooth, tx.clone()));
            tx.send(SessionCommand::Forward(PipeLink::chunk(0, 1)))
                .await
                .unwrap();
            let (pipe, mut peer) = tokio::io::duplex(64);
            let mut link = PipeLink::new(pipe);
            link.sender.as_mut().unwrap().fail = write_error;
            let started = link.sender.as_ref().unwrap().started.clone();
            let dropped = link.sender.as_ref().unwrap().dropped.clone();
            let closed = link.closed.clone();
            let fail = async {
                started.notified().await;
                if !write_error {
                    // Invalid JSON arrives while the outgoing partial frame is blocked.
                    peer.write_all(&3u32.to_be_bytes()).await.unwrap();
                    peer.write_all(b"bad").await.unwrap();
                }
            };
            tokio::time::timeout(Duration::from_secs(2), async {
                tokio::join!(f.service.start_session(Box::new(link), rx, "peer-a"), fail);
            })
            .await
            .expect("a frame error must end the session");
            assert_eq!(*closed.lock().unwrap(), Some(CLOSE_BYE));
            assert!(dropped.load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(f.service.session_count(), 0);
            assert!(f
                .service
                .sessions
                .lock()
                .unwrap()
                .incoming_updates
                .is_empty());
        }
    }

    #[test]
    fn the_primary_channel_is_tried_first() {
        let order = SpaceSyncService::channel_order;
        assert_eq!(order(None), [ChannelKind::Network, ChannelKind::Bluetooth]);
        assert_eq!(
            order(Some(ChannelKind::Network)),
            [ChannelKind::Network, ChannelKind::Bluetooth]
        );
        assert_eq!(
            order(Some(ChannelKind::Bluetooth)),
            [ChannelKind::Bluetooth, ChannelKind::Network]
        );
    }

    #[test]
    fn the_status_gives_the_last_sync_of_each_space() {
        let f = Fixture::new();
        f.map("1", Some("2026-04-07T10:01:00Z"));
        f.map("2", Some("2026-04-07T10:06:00Z"));
        let status = f.service.status(Some("peer-a".to_string())).unwrap();
        assert_eq!(status.peer_device_id.as_deref(), Some("peer-a"));
        assert_eq!(status.mapped_space_ids, vec!["1", "2"]);
        assert_eq!(
            status.last_synced_at.as_deref(),
            Some("2026-04-07T10:06:00Z")
        );
        assert_eq!(
            status.last_synced_at_by_space.get("1"),
            Some(&Some("2026-04-07T10:01:00Z".to_string()))
        );
        assert_eq!(
            status.last_synced_at_by_space.get("2"),
            Some(&Some("2026-04-07T10:06:00Z".to_string()))
        );
    }

    /// D3 and step 6 discard an inactive-space frame; approval needs a new exchange.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_incoming_update_is_discarded_until_its_peer_and_space_are_mapped() {
        let f = Fixture::new();
        let remote = Fixture::new();
        let quest = crate::models::Quest {
            id: "q-gated".to_string(),
            space_id: "1".to_string(),
            title: "Blocked until approval".to_string(),
            description: None,
            status: "active".to_string(),
            energy: crate::models::ENERGY_MEDIUM,
            priority: crate::models::PRIORITY_MEDIUM,
            due: None,
            due_time: None,
            repeat_rule: None,
            completed_at: None,
            order_rank: "a0".to_string(),
            focus_enter_count: 0,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-04-11T20:00:00Z".to_string(),
            is_checklist: false,
            deleted_at: None,
            moved_to: None,
        };
        remote.service.docs.write_quest("1", &quest).unwrap();
        let initial = f.service.docs.version_vector("1").unwrap();
        let updates = remote.service.docs.export_updates("1", &initial).unwrap();
        let frame = || PeerFrame::SpaceUpdates {
            space_id: "1".to_string(),
            updates: STANDARD.encode(&updates),
            update_id: "update".to_string(),
            offset: 0,
            total_len: updates.len(),
        };
        f.service
            .receive_frame(frame(), "peer-a", &mut HashMap::new())
            .await;
        f.service.compare().unwrap();
        assert_eq!(f.service.docs.version_vector("1").unwrap(), initial);
        assert!(f.service.quests.find_stored(&quest.id).unwrap().is_none());
        assert!(f
            .service
            .sessions
            .lock()
            .unwrap()
            .incoming_updates
            .is_empty());
        f.map("1", None);
        f.service.compare().unwrap();
        assert!(f.service.quests.find_stored(&quest.id).unwrap().is_none());
        f.service.devices.update("peer-b", "Peer B", None).unwrap();
        f.service
            .receive_frame(frame(), "peer-b", &mut HashMap::new())
            .await;
        f.service.compare().unwrap();
        assert_eq!(f.service.docs.version_vector("1").unwrap(), initial);
        assert!(f.service.quests.find_stored(&quest.id).unwrap().is_none());
        let other_space = f.service.docs.version_vector("2").unwrap();
        f.service
            .receive_frame(frame(), "peer-a", &mut HashMap::new())
            .await;
        assert_eq!(f.service.sessions.lock().unwrap().incoming_updates.len(), 1);
        f.service.compare().unwrap();
        assert_eq!(f.service.quests.get(&quest.id).unwrap(), quest);
        assert_ne!(f.service.docs.version_vector("1").unwrap(), initial);
        assert_eq!(f.service.docs.version_vector("2").unwrap(), other_space);
        assert!(f.service.docs.list_quests("2").unwrap().is_empty());
        assert!(f
            .service
            .status(Some("peer-a".to_string()))
            .unwrap()
            .last_synced_at
            .is_some());
    }

    #[test]
    fn a_sync_request_to_an_unreachable_peer_changes_nothing() {
        let f = Fixture::new();
        let err = f
            .service
            .update_mappings("peer-a", vec!["1".into()])
            .unwrap_err();
        assert_eq!(err, PEER_NOT_REACHABLE);
        assert!(f.service.list_mappings("peer-a").unwrap().is_empty());
        assert!(f.service.mappings.rows("peer-a").unwrap().is_empty());
        assert!(!f.service.has_queued_frames("peer-a"));
    }

    /// A device keeps its local permission after restart without changing its peer.
    #[tokio::test(flavor = "multi_thread")]
    async fn ending_a_sync_is_local_and_survives_restart() {
        let f = Fixture::new();
        let session = f.reachable();
        f.service
            .channels
            .update("peer-a", ChannelKind::Bluetooth, true, None)
            .unwrap();
        f.service
            .update_mappings("peer-a", vec!["1".into()])
            .unwrap();
        drop(session);
        f.service.release_session("peer-a", ChannelKind::Bluetooth);
        f.service.update_mappings("peer-a", vec![]).unwrap();
        let rows = f.service.mappings.rows("peer-a").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "1");
        assert!(rows[0].2.is_some());
        assert!(f.service.list_mappings("peer-a").unwrap().is_empty());
        let reopened = Fixture::open(&f.app_dir);
        assert_eq!(reopened.service.mappings.rows("peer-a").unwrap(), rows);
        assert!(!reopened.service.has_queued_frames("peer-a"));
        let rx = reopened.reachable();
        let link = Link::default();
        let frames = link.frames.clone();
        reopened
            .service
            .start_session(Box::new(link), rx, "peer-a")
            .await;
        let frames = frames.lock().unwrap();
        assert!(frames.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn syncing_a_space_again_clears_its_local_end() {
        let f = Fixture::new();
        let session = f.reachable();
        f.service
            .channels
            .update("peer-a", ChannelKind::Bluetooth, true, None)
            .unwrap();
        f.service
            .update_mappings("peer-a", vec!["1".into()])
            .unwrap();
        f.service.update_mappings("peer-a", vec![]).unwrap();
        let rows = f.service.mappings.rows("peer-a").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "1");
        assert!(rows[0].2.is_some());
        f.service
            .update_mappings("peer-a", vec!["1".into()])
            .unwrap();
        let rows = f.service.mappings.rows("peer-a").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "1");
        assert_eq!(rows[0].2, None);
        assert_eq!(f.service.list_mappings("peer-a").unwrap(), vec!["1"]);
        drop(session);
        f.service.release_session("peer-a", ChannelKind::Bluetooth);
        let reopened = Fixture::open(&f.app_dir);
        assert_eq!(reopened.service.mappings.rows("peer-a").unwrap()[0].2, None);
        let rx = reopened.reachable();
        let link = Link::default();
        let frames = link.frames.clone();
        reopened
            .service
            .start_session(Box::new(link), rx, "peer-a")
            .await;
        assert!(
            frames.lock().unwrap().is_empty(),
            "session start must not change the peer's permission"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_comparison_sends_vectors_not_a_mapping_snapshot_when_a_session_starts() {
        let f = Fixture::new();
        f.map("1", None);
        let mut rx = f.reachable();
        let comparison = f.service.compare().unwrap();
        assert_eq!(comparison.peers.len(), 1);
        assert_eq!(comparison.peers[0].peer_device_id, "peer-a");
        assert_eq!(comparison.peers[0].sent_vectors, 1);
        let frames: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(frames.len(), 1);
        assert!(
            matches!(&frames[0], SessionCommand::Forward(PeerFrame::SpaceVersionVector { space_id, version_vector })
            if space_id == "1" && STANDARD.decode(version_vector).unwrap() == f.service.docs.version_vector("1").unwrap())
        );
        assert!(!frames.iter().any(|frame| matches!(
            frame,
            SessionCommand::Forward(PeerFrame::SpaceMappingUpdate { .. })
        )));
    }
}
