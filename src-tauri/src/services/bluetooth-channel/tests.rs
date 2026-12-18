use super::*;
use crate::repositories::{DbDataSource, DieselDbDataSource};
use crate::services::db::DbPool;
use ble_gatt::drivers::mock::{MockDriver, MockNetwork};
use futures_util::StreamExt;
use tokio::sync::{mpsc, Semaphore};

/// ADR-0008 D12: a device not found is searched for again after 1, 5 and
/// 15 minutes, then every 15 minutes.
#[test]
fn delivery_searches_back_off_one_five_fifteen_then_every_fifteen() {
    let now = std::time::Instant::now();
    let waits: Vec<u64> = (1..=5)
        .map(|misses| {
            next_delivery_search(misses, now)
                .duration_since(now)
                .as_secs()
        })
        .collect();
    assert_eq!(waits, vec![60, 300, 900, 900, 900]);
}

/// Switching Bluetooth on tries again at once, whatever retry delay
/// earlier misses left behind.
#[tokio::test]
async fn forgetting_delivery_misses_makes_the_next_search_due_now() {
    let schedule = DeliverySchedule::new(Arc::new(EventBus::default()));
    let scanner = Scanner::default();
    let peer = "peer-forget-delivery-misses";
    schedule.note_delivery_missed(peer);
    assert!(
        !schedule.delivery_due(&scanner, peer),
        "a miss delays the next search"
    );
    schedule.forget_delivery_misses(peer);
    assert!(schedule.delivery_due(&scanner, peer));
}

/// The fingerprint must be exactly FNV-1a, because both peers compute it
/// independently from the same `device_id` and any divergence means they
/// stop recognising each other -- a failure that would only appear across
/// an app-version boundary and would look like a radio problem.
///
/// Checked against the published algorithm spelled out here rather than
/// against a captured constant: this catches a silent swap to a different
/// hash (`DefaultHasher`, whose output is explicitly unstable across Rust
/// releases, being the tempting one) without needing a magic number whose
/// provenance a later reader cannot verify.
#[test]
fn fingerprint_is_fnv1a_over_the_device_id() {
    fn reference_fnv1a(input: &str) -> [u8; FINGERPRINT_LEN] {
        let mut hash: u32 = 2_166_136_261;
        for byte in input.as_bytes() {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(16_777_619);
        }
        hash.to_be_bytes()
    }

    for id in ["75700b2e-c970-482f-aa16-63ebdde0a91c", "peer-a", ""] {
        assert_eq!(
            fingerprint_of(id),
            reference_fnv1a(id),
            "mismatch for {id:?}"
        );
    }
    assert_ne!(fingerprint_of("peer-a"), fingerprint_of("peer-b"));
}

const PEER: &str = "peer-a";
const PEER_ADDRESS: &str = "AA:00:00:00:00:20";
/// Larger than `PEER`: this device answers first (`answers_first`).
const LARGER_DEVICE_ID: &str = "zz-this-device";

/// Sessions that the test starts by hand.
#[derive(Default)]
struct TestSessions(std::sync::atomic::AtomicBool);

#[async_trait]
impl crate::services::channel_service::SessionHandler for TestSessions {
    fn has_session(&self, _peer_device_id: &str, _kind: ChannelKind) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    async fn hold<'a>(
        &'a self,
        link: Box<dyn DataLink>,
        _peer_device_id: &'a str,
        _kind: ChannelKind,
        _on_held: Box<dyn FnOnce() + Send + 'a>,
    ) -> Result<Option<u32>, Box<dyn DataLink>> {
        Err(link)
    }

    async fn accept(&self, _link: Box<dyn DataLink>) {}
}

struct NoPeerLinks;

#[async_trait]
impl crate::services::channel_service::PeerLinkHandler for NoPeerLinks {
    async fn accept(&self, _link: Box<dyn DataLink>) {}
}

pub(super) struct Fixture {
    pub(super) service: Arc<BluetoothChannelService>,
    sessions: Arc<TestSessions>,
    db_path: std::path::PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.db_path);
    }
}

/// A Bluetooth channel with `device_id` on a temporary database, paired
/// with `PEER`, Bluetooth on. The pair has no pinned key, so a session
/// connect to `PEER` fails at once and marks its address as failed: the
/// mark shows that a connect ran.
fn fixture(label: &str, device_id: &str) -> Fixture {
    let db_path = crate::services::db::temp_db_path(label);
    let db: Arc<dyn DbDataSource> =
        Arc::new(DieselDbDataSource::new(DbPool::open_for_test(&db_path)));
    let devices = Arc::new(DeviceRepository::new(db.clone()));
    let channels = Arc::new(ChannelRepository::new(db));
    pair_with_peer(&devices, &channels);
    let secret_key = iroh::SecretKey::generate();
    let identity = Identity {
        device_id: device_id.to_string(),
        hostname: "host".to_string(),
        endpoint_id: secret_key.public().to_string(),
        secret_key,
    };
    let service =
        BluetoothChannelService::new(identity, devices, channels, Arc::new(EventBus::default()));
    let sessions = Arc::new(TestSessions::default());
    service.handlers.set(LinkHandlers {
        peer: Arc::new(NoPeerLinks),
        session: sessions.clone(),
    });
    Fixture {
        service,
        sessions,
        db_path,
    }
}

/// Pairs with `PEER`, with its Bluetooth channel on.
fn pair_with_peer(devices: &DeviceRepository, channels: &ChannelRepository) {
    devices.update(PEER, "Peer A", None).unwrap();
    channels
        .update(PEER, ChannelKind::Bluetooth, true, None)
        .unwrap();
}

async fn wait_until(what: &str, within: Duration, done: impl Fn() -> bool) {
    let wait = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(within, wait)
        .await
        .unwrap_or_else(|_| panic!("{what} within {within:?}"));
}

/// The device with the larger id does not connect while it waits for the
/// peer's session, and when that session starts, its exchange ends with
/// no connect, before `ANSWER_FIRST_WAIT` has passed.
#[tokio::test(flavor = "multi_thread")]
async fn the_device_that_answers_first_waits_for_the_peer_session() {
    let fixture = fixture("answer-first", LARGER_DEVICE_ID);
    let service = &fixture.service;
    service.scanner.record_paired_heard(PEER, PEER_ADDRESS);

    service.start_exchange(PEER);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(
        !service.scanner.connect_recently_failed(PEER_ADDRESS),
        "no connect while it waits for the peer's session"
    );

    fixture.sessions.0.store(true, Ordering::SeqCst);
    service.bus.publish(Event::SessionChanged {
        peer_device_id: PEER.to_string(),
        kind: ChannelKind::Bluetooth,
        established: true,
    });
    wait_until("the exchange ends", Duration::from_secs(2), || {
        let ended = service.scanner.begin_exchange(PEER);
        if ended {
            service.scanner.end_exchange(PEER);
        }
        ended
    })
    .await;
    assert!(
        !service.scanner.connect_recently_failed(PEER_ADDRESS),
        "the peer's session carries the work: no connect from here"
    );
    service.shutdown().await.unwrap();
}

/// After switch-on, the connect to a peer that this device rejected a
/// short time ago starts at once, also on the device with the larger id:
/// the peer is in its rejection wait and does not connect.
#[tokio::test(flavor = "multi_thread")]
async fn the_connect_after_switch_on_does_not_wait_for_the_peer() {
    let fixture = fixture("connect-once", LARGER_DEVICE_ID);
    let service = &fixture.service;
    service.scanner.record_paired_heard(PEER, PEER_ADDRESS);
    service.note_refused(PEER);

    service.connect_once_after_switch_on(PEER);
    wait_until(
        "a connect to the peer starts",
        Duration::from_secs(2),
        || service.scanner.connect_recently_failed(PEER_ADDRESS),
    )
    .await;
    service.shutdown().await.unwrap();
}

/// An unpair stops a delivery search that runs: the exchange ends at
/// once, not at the end of `SEARCH_WINDOW`. Then the exchange of a new
/// pair with the same device starts and connects.
#[tokio::test(flavor = "multi_thread")]
async fn an_unpair_stops_the_delivery_search() {
    // Smaller than `PEER`: this device connects first, with no wait.
    let fixture = fixture("unpair-search", "aa-this-device");
    let service = &fixture.service;

    // Not heard yet: the exchange starts a delivery search.
    service.start_exchange(PEER);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !service.scanner.begin_exchange(PEER),
        "the exchange runs its delivery search"
    );

    service.devices.delete(PEER).unwrap();
    wait_until("the exchange ends", Duration::from_secs(3), || {
        let ended = service.scanner.begin_exchange(PEER);
        if ended {
            service.scanner.end_exchange(PEER);
        }
        ended
    })
    .await;

    pair_with_peer(&service.devices, &service.channels);
    service.scanner.record_paired_heard(PEER, PEER_ADDRESS);
    service.start_exchange(PEER);
    wait_until(
        "the exchange of the new pair connects",
        Duration::from_secs(3),
        || service.scanner.connect_recently_failed(PEER_ADDRESS),
    )
    .await;
    service.shutdown().await.unwrap();
}

pub(super) fn scanner_probe_fixture(label: &str, device_id: &str) -> Fixture {
    scanner_identify_peer_fixture(label, device_id, Arc::new(NoPeerLinks))
}

pub(super) fn scanner_identify_peer_fixture(
    label: &str,
    device_id: &str,
    peer: Arc<dyn crate::services::channel_service::PeerLinkHandler>,
) -> Fixture {
    let parent = std::env::temp_dir().join(format!("fini-scanner-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&parent).unwrap();
    let db_path = parent.join("fini.db");
    let db: Arc<dyn DbDataSource> =
        Arc::new(DieselDbDataSource::new(DbPool::open_for_test(&db_path)));
    let devices = Arc::new(DeviceRepository::new(db.clone()));
    let channels = Arc::new(ChannelRepository::new(db));
    pair_with_peer(&devices, &channels);
    let secret_key = iroh::SecretKey::generate();
    let identity = Identity {
        device_id: device_id.to_string(),
        hostname: "host".to_string(),
        endpoint_id: secret_key.public().to_string(),
        secret_key,
    };
    let service =
        BluetoothChannelService::new(identity, devices, channels, Arc::new(EventBus::default()));
    let sessions = Arc::new(TestSessions::default());
    service.handlers.set(LinkHandlers {
        peer,
        session: sessions.clone(),
    });
    eprintln!("scanner fixture label={label} db={}", db_path.display());
    Fixture {
        service,
        sessions,
        db_path,
    }
}

struct ProbeControl {
    events: std::sync::Mutex<Vec<&'static str>>,
    sightings:
        std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<ble_gatt::DiscoveredPeer>>>,
    entered: tokio::sync::Notify,
    release: tokio::sync::Semaphore,
    outcome: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<bool>>>,
    scan_stopped: tokio::sync::Notify,
    scan_entered: tokio::sync::Notify,
    connects: std::sync::atomic::AtomicUsize,
    gatt: Option<Arc<IdentifyGattControl>>,
}

struct IdentifyGattControl {
    read_entered: tokio::sync::Notify,
    read_release: tokio::sync::Semaphore,
    disconnect_entered: tokio::sync::Notify,
    disconnect_release: tokio::sync::Semaphore,
    fail_disconnect: std::sync::atomic::AtomicBool,
}

struct IdentifyConnection {
    inner: Box<dyn ble_gatt::GattConnection>,
    control: Arc<IdentifyGattControl>,
}

#[async_trait]
impl ble_gatt::GattConnection for IdentifyConnection {
    fn peer(&self) -> PeerAddress {
        self.inner.peer()
    }
    fn session(&self) -> Option<u64> {
        self.inner.session()
    }
    fn att_mtu(&self) -> u16 {
        self.inner.att_mtu()
    }
    async fn read(&mut self, characteristic: CharacteristicUuid) -> ble_gatt::Result<Vec<u8>> {
        self.control.read_entered.notify_one();
        self.control.read_release.acquire().await.unwrap().forget();
        self.inner.read(characteristic).await
    }
    async fn write_with_type(
        &mut self,
        characteristic: CharacteristicUuid,
        value: Vec<u8>,
        write_type: ble_gatt::WriteType,
    ) -> ble_gatt::Result<()> {
        self.inner
            .write_with_type(characteristic, value, write_type)
            .await
    }
    async fn subscribe(
        &mut self,
        characteristic: CharacteristicUuid,
    ) -> ble_gatt::Result<ble_gatt::BoxStream<ble_gatt::Result<Vec<u8>>>> {
        self.inner.subscribe(characteristic).await
    }
    async fn disconnect(&mut self) -> ble_gatt::Result<()> {
        self.control.disconnect_entered.notify_one();
        self.control
            .disconnect_release
            .acquire()
            .await
            .unwrap()
            .forget();
        self.inner.disconnect().await?;
        if self.control.fail_disconnect.swap(false, Ordering::SeqCst) {
            return Err(ble_gatt::BleError::Gatt(
                "controlled disconnect failure".into(),
            ));
        }
        Ok(())
    }
}

struct ProbeResult {
    control: Arc<ProbeControl>,
    finished: bool,
}

impl Drop for ProbeResult {
    fn drop(&mut self) {
        self.control.events.lock().unwrap().push(if self.finished {
            "native-connect-finished"
        } else {
            "native-connect-dropped-pending"
        });
        if let Some(reply) = self.control.outcome.lock().unwrap().take() {
            let _ = reply.send(self.finished);
        }
    }
}

struct LiveSightings {
    receiver: tokio::sync::mpsc::UnboundedReceiver<ble_gatt::DiscoveredPeer>,
    control: Arc<ProbeControl>,
}

impl futures_util::Stream for LiveSightings {
    type Item = ble_gatt::Result<ble_gatt::DiscoveredPeer>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.receiver.poll_recv(context).map(|item| item.map(Ok))
    }
}

impl Drop for LiveSightings {
    fn drop(&mut self) {
        self.control
            .events
            .lock()
            .unwrap()
            .push("native-scan-dropped");
        self.control.scan_stopped.notify_one();
    }
}

/// A mock radio that refuses the first start of the advertisement.
struct FirstAdvertiseFails {
    driver: Arc<dyn ble_gatt::Driver>,
    probe: Option<Arc<ProbeControl>>,
    /// Calls of `advertise`, the refused one too.
    advertise_calls: std::sync::atomic::AtomicUsize,
    /// Starts of the advertisement that the radio accepted.
    started: std::sync::atomic::AtomicUsize,
}

impl FirstAdvertiseFails {
    fn new() -> Self {
        use ble_gatt::drivers::mock::{MockDriver, MockNetwork};
        Self {
            driver: Arc::new(MockDriver::new(
                PeerAddress("AA:00:00:00:00:30".to_string()),
                MockNetwork::new(),
                ble_gatt::CapabilityReport {
                    central: true,
                    peripheral: true,
                },
            )),
            probe: None,
            advertise_calls: Default::default(),
            started: Default::default(),
        }
    }
}

#[async_trait]
impl ble_gatt::Driver for FirstAdvertiseFails {
    async fn capabilities(&self) -> ble_gatt::CapabilityReport {
        self.driver.capabilities().await
    }

    async fn scan(
        &self,
        service: ServiceUuid,
    ) -> ble_gatt::Result<ble_gatt::BoxStream<ble_gatt::Result<ble_gatt::DiscoveredPeer>>> {
        if let Some(control) = &self.probe {
            control.events.lock().unwrap().push("native-scan-admitted");
            control.scan_entered.notify_one();
            let receiver = control.sightings.lock().unwrap().take().ok_or_else(|| {
                ble_gatt::BleError::GattBusy("the controlled scan is already used".into())
            })?;
            return Ok(Box::pin(LiveSightings {
                receiver,
                control: control.clone(),
            }));
        }
        self.driver.scan(service).await
    }

    async fn connect(
        &self,
        peer: &PeerAddress,
    ) -> ble_gatt::Result<Box<dyn ble_gatt::GattConnection>> {
        if let Some(control) = &self.probe {
            if control.connects.fetch_add(1, Ordering::SeqCst) == 0 {
                let mut result = ProbeResult {
                    control: control.clone(),
                    finished: false,
                };
                control
                    .events
                    .lock()
                    .unwrap()
                    .push("native-connect-entered");
                control.entered.notify_one();
                control.release.acquire().await.unwrap().forget();
                let connected = self.driver.connect(peer).await;
                result.finished = true;
                return connected.map(|inner| match &control.gatt {
                    Some(gatt) => Box::new(IdentifyConnection {
                        inner,
                        control: gatt.clone(),
                    }) as Box<dyn ble_gatt::GattConnection>,
                    None => inner,
                });
            }
        }
        self.driver.connect(peer).await
    }

    async fn advertise(&self, service: ble_gatt::GattServiceSpec) -> ble_gatt::Result<()> {
        if self.advertise_calls.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(ble_gatt::BleError::AdapterUnavailable(
                "the test radio refuses the first advertisement".into(),
            ));
        }
        self.driver.advertise(service).await?;
        self.started.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn update_advertisement(
        &self,
        service: ble_gatt::GattServiceSpec,
    ) -> ble_gatt::Result<()> {
        self.driver.update_advertisement(service).await
    }

    fn served_service(&self) -> Option<ble_gatt::GattServiceSpec> {
        self.driver.served_service()
    }

    async fn set_characteristic_value(
        &self,
        characteristic: CharacteristicUuid,
        value: Vec<u8>,
    ) -> ble_gatt::Result<()> {
        self.driver
            .set_characteristic_value(characteristic, value)
            .await
    }

    async fn set_advertising_enabled(&self, enabled: bool) -> ble_gatt::Result<()> {
        self.driver.set_advertising_enabled(enabled).await
    }

    async fn stop_advertising(&self) -> ble_gatt::Result<()> {
        self.driver.stop_advertising().await
    }

    async fn close(&self) -> ble_gatt::Result<()> {
        self.driver.close().await
    }

    async fn notify(
        &self,
        characteristic: CharacteristicUuid,
        value: Vec<u8>,
    ) -> ble_gatt::Result<()> {
        self.driver.notify(characteristic, value).await
    }

    async fn notify_peer(
        &self,
        peer: &PeerAddress,
        session: Option<u64>,
        characteristic: CharacteristicUuid,
        value: Vec<u8>,
    ) -> ble_gatt::Result<()> {
        self.driver
            .notify_peer(peer, session, characteristic, value)
            .await
    }

    async fn disconnect_peer(
        &self,
        peer: &PeerAddress,
        session: Option<u64>,
    ) -> ble_gatt::Result<()> {
        self.driver.disconnect_peer(peer, session).await
    }

    async fn notify_max_len(&self, peer: &PeerAddress, session: Option<u64>) -> Option<usize> {
        self.driver.notify_max_len(peer, session).await
    }

    fn events(&self) -> ble_gatt::BoxStream<ble_gatt::GattEvent> {
        self.driver.events()
    }

    fn lifecycle_events(&self) -> ble_gatt::BoxStream<ble_gatt::GattEvent> {
        self.driver.lifecycle_events()
    }

    async fn radio_status(&self) -> ble_gatt::RadioStatus {
        self.driver.radio_status().await
    }
}

async fn check_scanner_probe_is_not_cancelled(completion: bool) {
    use ble_gatt::drivers::mock::{MockDriver, MockNetwork};
    use ble_gatt::Driver;
    use futures_util::StreamExt;

    let local_fixture = scanner_probe_fixture("owner", "scanner-local");
    let remote_fixture = scanner_probe_fixture("remote", "scanner-remote");
    let service = local_fixture.service.clone();
    let remote_service = remote_fixture.service.clone();
    remote_service.advertiser.set_add_mode(true);
    let network = MockNetwork::new();
    let capabilities = ble_gatt::CapabilityReport {
        central: true,
        peripheral: true,
    };
    let remote_driver = Arc::new(MockDriver::new(
        PeerAddress("AA:00:00:00:00:41".into()),
        network.clone(),
        capabilities,
    ));
    let remote = PeerLink::with_driver(
        remote_driver,
        PeerLinkConfig::new(remote_service.advertiser.advertised_config()),
    );
    let _remote_incoming = remote.incoming().unwrap();
    remote.set_advertising(true).await.unwrap();
    let inner = Arc::new(MockDriver::new(
        PeerAddress("AA:00:00:00:00:40".into()),
        network,
        capabilities,
    ));
    let fast = inner
        .scan(service.advertiser.advertised_config().service)
        .await
        .unwrap()
        .next()
        .await
        .unwrap()
        .unwrap();
    let mut initial = fast.clone();
    initial.manufacturer_data.clear();
    initial.service_data.clear();
    initial.name = None;
    let (sightings, receiver) = tokio::sync::mpsc::unbounded_channel();
    let (outcome, completed) = tokio::sync::oneshot::channel();
    let control = Arc::new(ProbeControl {
        events: Default::default(),
        sightings: std::sync::Mutex::new(Some(receiver)),
        entered: Default::default(),
        release: tokio::sync::Semaphore::new(0),
        outcome: std::sync::Mutex::new(Some(outcome)),
        scan_stopped: Default::default(),
        scan_entered: Default::default(),
        connects: Default::default(),
        gatt: None,
    });
    let driver = Arc::new(FirstAdvertiseFails {
        driver: inner,
        probe: Some(control.clone()),
        advertise_calls: std::sync::atomic::AtomicUsize::new(1),
        started: Default::default(),
    });
    let link = PeerLink::with_driver(
        driver,
        PeerLinkConfig::new(service.advertiser.advertised_config()),
    );
    let _incoming = link.incoming().unwrap();
    assert!(service.peer_link.set(link.clone()).is_ok());
    let mut events = service.bus.subscribe();
    service.scanner.set_add_device_mode(true);
    let scan = tokio::spawn(service.scanner.clone().run_for_test());
    sightings
        .send(if completion { fast.clone() } else { initial })
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), control.entered.notified())
        .await
        .expect("the real SDK metadata probe enters native connect");
    if !completion {
        sightings.send(fast).unwrap();
    }
    let fingerprint = fingerprint_of("scanner-remote");
    tokio::time::timeout(Duration::from_secs(2), async {
        while service
            .scanner
            .available
            .heard_address(fingerprint)
            .is_none()
        {
            events.recv().await.unwrap();
        }
    })
    .await
    .expect("the production scanner records the fast advertisement");
    assert_eq!(control.connects.load(Ordering::SeqCst), 1);
    control.events.lock().unwrap().push("identify-started");
    let identify = tokio::spawn({
        let service = service.clone();
        let control = control.clone();
        async move {
            let result = service.scanner.connect_heard_device(fingerprint).await;
            match &result {
                Ok(_) => eprintln!("scanner completion={completion} Identify=Ok"),
                Err(error) => {
                    eprintln!("scanner completion={completion} Identify=Err({error})");
                }
            }
            control.events.lock().unwrap().push("identify-returned");
            drop(result);
        }
    });
    tokio::time::timeout(Duration::from_secs(2), control.scan_stopped.notified())
        .await
        .expect("the native listening pass gives way to Identify");
    assert_eq!(
        control.connects.load(Ordering::SeqCst),
        1,
        "Identify must not bypass the pending native probe"
    );
    control.events.lock().unwrap().push("gate-released");
    control.release.add_permits(1);
    let finished = tokio::time::timeout(Duration::from_secs(2), completed)
        .await
        .expect("the gated native probe reports its actual lifetime")
        .unwrap();
    scan.abort();
    identify.abort();
    let _ = scan.await;
    let _ = identify.await;
    control.events.lock().unwrap().push("test-tasks-joined");
    eprintln!(
        "scanner completion={completion} finished={finished} native_connects={} events={:?}",
        control.connects.load(Ordering::SeqCst),
        control.events.lock().unwrap()
    );
    let local_close = service.shutdown().await;
    control
        .events
        .lock()
        .unwrap()
        .push("local-owner-close-returned");
    let remote_close = remote.close().await;
    control
        .events
        .lock()
        .unwrap()
        .push("remote-owner-close-returned");
    eprintln!("scanner completion={completion} local_close={local_close:?} remote_close={remote_close:?} native_connects={} events={:?}",
        control.connects.load(Ordering::SeqCst), control.events.lock().unwrap());
    local_close.unwrap();
    remote_close.unwrap();
    assert!(finished,
        "actual Scanner Identify dropped the pending native metadata connect before its gate completed; completion={completion}");
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_keeps_a_pending_metadata_probe_when_identify_starts() {
    check_scanner_probe_is_not_cancelled(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_keeps_a_pending_completion_probe_when_identify_starts() {
    check_scanner_probe_is_not_cancelled(true).await;
}

struct ScannerIdentifyFixture {
    local: Fixture,
    remote: Arc<PeerLink>,
    incoming: ble_gatt::BoxStream<ble_gatt::ConnectionRequest>,
    control: Arc<ProbeControl>,
    sightings: tokio::sync::mpsc::UnboundedSender<ble_gatt::DiscoveredPeer>,
    fast: ble_gatt::DiscoveredPeer,
}

impl ScannerIdentifyFixture {
    async fn new(label: &str) -> Self {
        use ble_gatt::drivers::mock::{MockDriver, MockNetwork};
        use ble_gatt::Driver;
        use futures_util::StreamExt;
        let local = scanner_probe_fixture(label, "scanner-local");
        let remote_fixture = scanner_probe_fixture("controlled-remote", "scanner-remote");
        remote_fixture.service.advertiser.set_add_mode(true);
        let network = MockNetwork::new();
        let capabilities = ble_gatt::CapabilityReport {
            central: true,
            peripheral: true,
        };
        let remote = PeerLink::with_driver(
            Arc::new(MockDriver::new(
                PeerAddress("AA:00:00:00:00:51".into()),
                network.clone(),
                capabilities,
            )),
            PeerLinkConfig::new(remote_fixture.service.advertiser.advertised_config()),
        );
        let incoming = remote.incoming().unwrap();
        remote.set_advertising(true).await.unwrap();
        let inner = Arc::new(MockDriver::new(
            PeerAddress("AA:00:00:00:00:50".into()),
            network,
            capabilities,
        ));
        let fast = inner
            .scan(local.service.advertiser.advertised_config().service)
            .await
            .unwrap()
            .next()
            .await
            .unwrap()
            .unwrap();
        let (sightings, receiver) = tokio::sync::mpsc::unbounded_channel();
        let control = Arc::new(ProbeControl {
            events: Default::default(),
            sightings: std::sync::Mutex::new(Some(receiver)),
            entered: Default::default(),
            release: tokio::sync::Semaphore::new(0),
            outcome: Default::default(),
            scan_stopped: Default::default(),
            scan_entered: Default::default(),
            connects: Default::default(),
            gatt: Some(Arc::new(IdentifyGattControl {
                read_entered: Default::default(),
                read_release: tokio::sync::Semaphore::new(0),
                disconnect_entered: Default::default(),
                disconnect_release: tokio::sync::Semaphore::new(0),
                fail_disconnect: Default::default(),
            })),
        });
        let driver = Arc::new(FirstAdvertiseFails {
            driver: inner,
            probe: Some(control.clone()),
            advertise_calls: std::sync::atomic::AtomicUsize::new(1),
            started: Default::default(),
        });
        let link = PeerLink::with_driver(
            driver,
            PeerLinkConfig::new(local.service.advertiser.advertised_config()),
        );
        let _incoming = link.incoming().unwrap();
        assert!(local.service.peer_link.set(link.clone()).is_ok());
        remote_fixture.service.shutdown().await.unwrap();
        Self {
            local,
            remote,
            incoming,
            control,
            sightings,
            fast,
        }
    }

    fn scan_count(&self) -> usize {
        self.control
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| **event == "native-scan-admitted")
            .count()
    }

    async fn wait(&self, entered: &tokio::sync::Notify) {
        tokio::time::timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
    }

    async fn close(&self) {
        self.local.service.shutdown().await.unwrap();
        self.remote.close().await.unwrap();
    }
}

async fn check_scanner_admission_after_scan_lock(change: u8) {
    let fixture = ScannerIdentifyFixture::new("admission").await;
    let scanner = fixture.local.service.scanner.clone();
    scanner.set_add_device_mode(true);
    let held = scanner.scan_lock().await;
    let run = scanner.clone().run_for_test();
    tokio::pin!(run);
    assert!(
        futures_util::poll!(&mut run).is_pending(),
        "Scanner waits for the actual scan lock"
    );
    let mut step = None;
    let mut connection = None;
    let acquire = scanner.acquire_connect();
    tokio::pin!(acquire);
    match change {
        0 => {
            assert!(futures_util::poll!(&mut acquire).is_pending());
        }
        1 => {
            step = Some(scanner.begin_pairing_step());
        }
        2 => {
            scanner.set_add_device_mode(false);
        }
        _ => unreachable!(),
    }
    drop(held);
    let barrier = scanner.scan_lock();
    tokio::pin!(barrier);
    tokio::time::timeout(Duration::from_secs(2), async {
        tokio::select! {
            () = &mut run => panic!("Scanner remains live"),
            () = async {
                if change == 0 { connection = Some((&mut acquire).await); }
                tokio::select! {
                    scan_lock = &mut barrier => drop(scan_lock),
                    () = fixture.control.scan_entered.notified() => {
                        scanner.set_add_device_mode(false);
                        drop((&mut barrier).await);
                    },
                }
            } => {},
        }
    })
    .await
    .unwrap();
    let before_resume = fixture.scan_count();
    if before_resume > 0 {
        fixture.close().await;
    }
    assert_eq!(before_resume, 0, "a changed guard or wanted set must prevent SDK discovery admission under the scan lock; change={change}");
    scanner.set_add_device_mode(true);
    drop(step);
    drop(connection);
    fixture.sightings.send(fixture.fast.clone()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        tokio::select! {
            () = &mut run => panic!("Scanner remains live"),
            () = fixture.control.entered.notified() => {},
        }
    })
    .await
    .unwrap();
    fixture.control.release.add_permits(1);
    let gatt = fixture.control.gatt.as_ref().unwrap();
    gatt.read_release.add_permits(1);
    gatt.disconnect_release.add_permits(1);
    scanner.set_add_device_mode(false);
    tokio::time::timeout(Duration::from_secs(2), async {
        tokio::select! {
            () = &mut run => panic!("Scanner remains live"),
            () = async { fixture.wait(&fixture.control.scan_stopped).await; drop(scanner.scan_lock().await); } => {},
        }
    }).await.unwrap();
    fixture.close().await;
    assert_eq!(before_resume, 0, "a changed guard or wanted set must prevent SDK discovery admission under the scan lock; change={change}");
    assert_eq!(fixture.control.connects.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_rechecks_connect_after_scan_lock() {
    check_scanner_admission_after_scan_lock(0).await;
}
#[tokio::test(flavor = "multi_thread")]
async fn scanner_rechecks_pairing_after_scan_lock() {
    check_scanner_admission_after_scan_lock(1).await;
}
#[tokio::test(flavor = "multi_thread")]
async fn scanner_rechecks_add_mode_after_scan_lock() {
    check_scanner_admission_after_scan_lock(2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_returns_discovery_stop_error_before_identify() {
    use futures_util::StreamExt;
    let mut fixture = ScannerIdentifyFixture::new("stop-error").await;
    let scanner = fixture.local.service.scanner.clone();
    let gatt = fixture.control.gatt.as_ref().unwrap().clone();
    gatt.fail_disconnect.store(true, Ordering::SeqCst);
    scanner.set_add_device_mode(true);
    let scan = tokio::spawn(scanner.clone().run_for_test());
    fixture.sightings.send(fixture.fast.clone()).unwrap();
    fixture.wait(&fixture.control.entered).await;
    fixture.control.release.add_permits(1);
    fixture.wait(&gatt.read_entered).await;
    let fingerprint = fingerprint_of("scanner-remote");
    assert!(scanner.available.heard_address(fingerprint).is_some());
    let mut identify = tokio::spawn({
        let scanner = scanner.clone();
        async move { scanner.connect_heard_device(fingerprint).await.err() }
    });
    fixture.wait(&fixture.control.scan_stopped).await;
    assert!(
        !identify.is_finished(),
        "Identify waits for the metadata Read"
    );
    gatt.read_release.add_permits(1);
    fixture.wait(&gatt.disconnect_entered).await;
    assert!(
        !identify.is_finished(),
        "Identify waits for actual acquired Disconnect"
    );
    assert_eq!(fixture.control.connects.load(Ordering::SeqCst), 1);
    // Prepare the next live scan without changing the active scope.
    let (next, receiver) = tokio::sync::mpsc::unbounded_channel();
    *fixture.control.sightings.lock().unwrap() = Some(receiver);
    scanner.set_add_device_mode(false);
    gatt.disconnect_release.add_permits(1);
    let result = tokio::time::timeout(Duration::from_secs(2), &mut identify).await;
    let error = match result {
        Ok(result) => result.unwrap(),
        Err(_) => {
            identify.abort();
            let _ = identify.await;
            None
        }
    };
    let connects = fixture.control.connects.load(Ordering::SeqCst);
    drop(scanner.scan_lock().await);
    let typed_error = scanner.acquire_connect().await.err();
    let no_request = tokio::time::timeout(Duration::from_millis(50), fixture.incoming.next())
        .await
        .is_err();
    if typed_error.is_none() || connects != 1 || error.is_none() || !no_request {
        scan.abort();
        let _ = scan.await;
        let _ = fixture.local.service.shutdown().await;
        fixture.remote.close().await.unwrap();
        assert!(
            typed_error.is_some(),
            "a failed SDK drain must reach the waiting connect guard as a typed failure"
        );
        assert_eq!(
            connects, 1,
            "Identify must not call request after a failed scoped drain"
        );
        assert!(
            no_request,
            "no outgoing request or accept after failed discovery stop"
        );
        panic!("Identify must return the SDK stop error");
    }
    // A later clean Scanner scope clears only its own completed drain result.
    scanner.set_add_device_mode(true);
    fixture.wait(&fixture.control.scan_entered).await;
    next.send(fixture.fast.clone()).unwrap();
    wait_until(
        "the resumed scan reads valid metadata",
        Duration::from_secs(2),
        || {
            scanner
                .available
                .in_add_device(fingerprint_of("scanner-local"))
                .iter()
                .any(|candidate| candidate.name.as_deref() == Some("host"))
        },
    )
    .await;
    scanner.set_add_device_mode(false);
    drop(
        tokio::time::timeout(Duration::from_secs(2), scanner.scan_lock())
            .await
            .unwrap(),
    );
    let recovered = scanner.acquire_connect().await.is_ok();
    scan.abort();
    let _ = scan.await;
    let close = fixture.local.service.shutdown().await;
    fixture.remote.close().await.unwrap();
    assert!(
        close
            .as_ref()
            .is_err_and(|error| error.contains("controlled disconnect failure")),
        "owner close retains the real cleanup error: {close:?}"
    );
    assert!(typed_error.as_deref().is_some_and(|error| matches!(error, ble_gatt::BleError::Gatt(message) if message.contains("controlled disconnect failure"))), "the connect guard returns the typed SDK drain failure: {typed_error:?}");
    assert!(
        no_request,
        "no outgoing request or accept after failed discovery stop"
    );
    assert_eq!(
        connects, 1,
        "Identify must not call request after a failed scoped drain"
    );
    assert!(
        error
            .as_deref()
            .is_some_and(|error| error.contains("controlled disconnect failure")),
        "Identify must return the actual SDK stop error, not continue or wait forever: {error:?}"
    );
    assert!(
        scanner.try_scan_lock().is_some(),
        "the scan lock is released after failure"
    );
    assert!(
        recovered,
        "a later clean Scanner scope permits connections again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_stops_for_pairing_and_resumes_after_the_step() {
    let fixture = ScannerIdentifyFixture::new("pairing-resume").await;
    let scanner = fixture.local.service.scanner.clone();
    scanner.set_add_device_mode(true);
    let scan = tokio::spawn(scanner.clone().run_for_test());
    fixture.sightings.send(fixture.fast.clone()).unwrap();
    fixture.wait(&fixture.control.entered).await;
    fixture.wait(&fixture.control.scan_entered).await;
    fixture.control.release.add_permits(1);
    let gatt = fixture.control.gatt.as_ref().unwrap();
    fixture.wait(&gatt.read_entered).await;
    let step = scanner.begin_pairing_step();
    fixture.wait(&fixture.control.scan_stopped).await;
    assert!(
        scanner.try_scan_lock().is_none(),
        "the scan lock protects the admitted Read"
    );
    gatt.read_release.add_permits(1);
    fixture.wait(&gatt.disconnect_entered).await;
    assert!(
        scanner.try_scan_lock().is_none(),
        "the scan lock protects actual Disconnect"
    );
    let (next, receiver) = tokio::sync::mpsc::unbounded_channel();
    *fixture.control.sightings.lock().unwrap() = Some(receiver);
    gatt.disconnect_release.add_permits(1);
    drop(
        tokio::time::timeout(Duration::from_secs(2), scanner.scan_lock())
            .await
            .unwrap(),
    );
    assert_eq!(
        fixture.scan_count(),
        1,
        "pairing alone stops metadata admission"
    );
    assert_eq!(fixture.control.connects.load(Ordering::SeqCst), 1);
    drop(step);
    fixture.wait(&fixture.control.scan_entered).await;
    next.send(fixture.fast.clone()).unwrap();
    scanner.set_add_device_mode(false);
    drop(
        tokio::time::timeout(Duration::from_secs(2), scanner.scan_lock())
            .await
            .unwrap(),
    );
    let guard = scanner.acquire_connect().await.unwrap();
    drop(guard);
    scan.abort();
    let _ = scan.await;
    fixture.close().await;
    assert_eq!(
        fixture.scan_count(),
        2,
        "the existing Scanner resumes when the pairing step ends"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_identify_connects_only_after_read_and_disconnect() {
    use futures_util::StreamExt;
    let mut fixture = ScannerIdentifyFixture::new("identify-success").await;
    let scanner = fixture.local.service.scanner.clone();
    scanner.set_add_device_mode(true);
    let scan = tokio::spawn(scanner.clone().run_for_test());
    fixture.sightings.send(fixture.fast.clone()).unwrap();
    fixture.wait(&fixture.control.entered).await;
    let identify = tokio::spawn({
        let scanner = scanner.clone();
        async move {
            let (mut link, _address, _guards) = scanner
                .connect_heard_device(fingerprint_of("scanner-remote"))
                .await
                .unwrap();
            link.send(b"identify-out".to_vec()).await.unwrap();
            assert_eq!(link.recv().await.unwrap().unwrap(), b"identify-in");
        }
    });
    fixture.wait(&fixture.control.scan_stopped).await;
    assert!(!identify.is_finished());
    assert_eq!(fixture.control.connects.load(Ordering::SeqCst), 1);
    fixture.control.release.add_permits(1);
    let gatt = fixture.control.gatt.as_ref().unwrap();
    fixture.wait(&gatt.read_entered).await;
    assert!(scanner.try_scan_lock().is_none());
    gatt.read_release.add_permits(1);
    fixture.wait(&gatt.disconnect_entered).await;
    assert!(scanner.try_scan_lock().is_none());
    assert_eq!(fixture.control.connects.load(Ordering::SeqCst), 1);
    gatt.disconnect_release.add_permits(1);
    let request = tokio::time::timeout(Duration::from_secs(2), fixture.incoming.next())
        .await
        .unwrap()
        .unwrap();
    let channel = tokio::time::timeout(Duration::from_secs(2), request.accept())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), channel.recv())
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        b"identify-out"
    );
    channel.send(b"identify-in".to_vec()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), identify)
        .await
        .unwrap()
        .unwrap();
    channel.release().await.unwrap();
    scanner.set_add_device_mode(false);
    scan.abort();
    let _ = scan.await;
    fixture.close().await;
    assert_eq!(
        fixture.control.connects.load(Ordering::SeqCst),
        2,
        "one metadata connection followed by one outgoing Identify connection"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn scanner_pairing_step_keeps_delivery_discovery_available() {
    let fixture = ScannerIdentifyFixture::new("pairing-delivery").await;
    let scanner = fixture.local.service.scanner.clone();
    let step = scanner.begin_pairing_step();
    let search = scanner.find(
        "scanner-remote",
        scanner::Purpose::Delivery,
        Duration::from_secs(5),
    );
    tokio::pin!(search);
    assert!(futures_util::poll!(&mut search).is_pending());
    let scan = tokio::spawn(scanner.clone().run_for_test());
    let mut initial = fixture.fast.clone();
    initial.manufacturer_data.clear();
    initial.service_data.clear();
    initial.name = None;
    fixture.sightings.send(initial).unwrap();
    let admitted = tokio::time::timeout(Duration::from_secs(2), fixture.control.entered.notified())
        .await
        .is_ok();
    fixture.control.release.add_permits(1);
    let gatt = fixture.control.gatt.as_ref().unwrap();
    gatt.read_release.add_permits(1);
    gatt.disconnect_release.add_permits(1);
    let found = if admitted { (&mut search).await } else { None };
    let heard = found.is_some();
    drop(found);
    drop(step);
    scan.abort();
    let _ = scan.await;
    fixture.close().await;
    assert!(admitted, "a pairing step excludes Add Device available device identification, not independent delivery discovery");
    assert!(
        heard,
        "delivery still receives the discovered address after metadata drain"
    );
}

/// A failed advertisement update is tried again with no change of state:
/// the radio refused the first start, and the next one is accepted.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_advertisement_update_is_tried_again() {
    let fixture = fixture("advertising-retry", LARGER_DEVICE_ID);
    let service = fixture.service.clone();
    let driver = Arc::new(FirstAdvertiseFails::new());
    let link = PeerLink::with_driver(
        driver.clone(),
        PeerLinkConfig::new(service.advertiser.advertised_config()),
    );
    let _incoming = link.incoming().unwrap();
    assert!(service.peer_link.set(link).is_ok());
    service.advertiser.set_wanted(true);

    tokio::spawn({
        let service = service.clone();
        async move { service.run_server().await }
    });
    wait_until(
        "the advertisement starts after the refused start",
        Duration::from_secs(5),
        || driver.started.load(Ordering::SeqCst) > 0,
    )
    .await;
    assert!(driver.advertise_calls.load(Ordering::SeqCst) >= 2);
    let _ = service.shutdown().await;
}

/// The wait between advertisement retries grows, and has a limit.
#[test]
fn advertisement_retries_wait_longer_up_to_a_limit() {
    let waits: Vec<u64> = (1..=8)
        .map(|failed| advertising_retry_wait(failed).as_secs())
        .collect();
    assert_eq!(waits, vec![1, 2, 4, 8, 16, 30, 30, 30]);
}

struct HeldPayload {
    accepted: mpsc::UnboundedSender<Box<dyn DataLink>>,
    release: Semaphore,
    finished: tokio::sync::Notify,
}

#[async_trait]
impl crate::services::channel_service::PeerLinkHandler for HeldPayload {
    async fn accept(&self, link: Box<dyn DataLink>) {
        assert!(self.accepted.send(link).is_ok());
        self.release.acquire().await.unwrap().forget();
        self.finished.notify_one();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn incoming_quic_payload_keeps_scanner_pairing_available() {
    let (accepted, mut payloads) = mpsc::unbounded_channel();
    let held = Arc::new(HeldPayload {
        accepted,
        release: Semaphore::new(0),
        finished: Default::default(),
    });
    let local = scanner_identify_peer_fixture("quic-local", "quic-local", held.clone());
    let remote = scanner_probe_fixture("quic-remote", "quic-remote");
    let target = scanner_probe_fixture("quic-target", "quic-target");
    target.service.advertiser.set_add_mode(true);
    let network = MockNetwork::new();
    let capabilities = ble_gatt::CapabilityReport {
        central: true,
        peripheral: true,
    };
    let local_link = PeerLink::with_driver(
        Arc::new(MockDriver::new(
            PeerAddress("AA:00:00:00:00:61".into()),
            network.clone(),
            capabilities,
        )),
        PeerLinkConfig::new(local.service.advertiser.advertised_config()),
    );
    let mut incoming = local_link.incoming().unwrap();
    local_link.set_advertising(true).await.unwrap();
    assert!(local.service.peer_link.set(local_link).is_ok());
    let remote_link = PeerLink::with_driver(
        Arc::new(MockDriver::new(
            PeerAddress("AA:00:00:00:00:62".into()),
            network.clone(),
            capabilities,
        )),
        PeerLinkConfig::new(remote.service.advertiser.advertised_config()),
    );
    let _remote_incoming = remote_link.incoming().unwrap();
    remote_link.set_advertising(true).await.unwrap();
    assert!(remote.service.peer_link.set(remote_link).is_ok());
    let target_link = PeerLink::with_driver(
        Arc::new(MockDriver::new(
            PeerAddress("AA:00:00:00:00:63".into()),
            network,
            capabilities,
        )),
        PeerLinkConfig::new(target.service.advertiser.advertised_config()),
    );
    let mut pairing_incoming = target_link.incoming().unwrap();
    target_link.set_advertising(true).await.unwrap();
    assert!(target.service.peer_link.set(target_link).is_ok());
    let ((mut sender, guards), (incoming_task,)) =
        tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(
                async {
                    remote
                        .service
                        .connect_for_pairing(
                            &local.service.identity.endpoint_id,
                            "AA:00:00:00:00:61",
                        )
                        .await
                        .unwrap()
                },
                async {
                    let channel = incoming.next().await.unwrap().accept().await.unwrap();
                    (local.service.route_inbound(channel).await.unwrap(),)
                },
            )
        })
        .await
        .expect("the actual incoming QUIC connection opens");
    drop(guards);
    let mut payload = tokio::time::timeout(Duration::from_secs(2), payloads.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        payload.peer_key().as_deref(),
        Some(remote.service.identity.endpoint_id.as_str())
    );
    sender.send(b"before-pairing".to_vec()).await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), payload.recv())
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        b"before-pairing"
    );
    payload.send(b"payload-held".to_vec()).await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), sender.recv())
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        b"payload-held"
    );
    assert!(
        !incoming_task.is_finished(),
        "the incoming QUIC task is still live"
    );
    assert_eq!(held.release.available_permits(), 0);

    let scanner = local.service.scanner.clone();
    let mut events = local.service.bus.subscribe();
    scanner.set_add_device_mode(true);
    let scan = tokio::spawn(scanner.clone().run_for_test());
    let fingerprint = fingerprint_of("quic-target");
    let heard = tokio::time::timeout(Duration::from_secs(2), async {
        while scanner.available.heard_address(fingerprint).is_none() {
            events.recv().await.unwrap();
        }
    })
    .await
    .is_ok();
    assert!(
        !incoming_task.is_finished(),
        "the QUIC payload task remains live during discovery"
    );
    assert_eq!(held.release.available_permits(), 0);
    if heard {
        let ((mut identify, address, identify_guards), channel) =
            tokio::time::timeout(Duration::from_secs(2), async {
                tokio::join!(
                    async { scanner.connect_heard_device(fingerprint).await.unwrap() },
                    async {
                        pairing_incoming
                            .next()
                            .await
                            .unwrap()
                            .accept()
                            .await
                            .unwrap()
                    },
                )
            })
            .await
            .expect("Scanner Identify opens before the QUIC payload is released");
        assert_eq!(address, "AA:00:00:00:00:63");
        identify.send(b"identify-out".to_vec()).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), channel.recv())
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
            b"identify-out"
        );
        channel.send(b"identify-in".to_vec()).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), identify.recv())
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
            b"identify-in"
        );
        drop(identify);
        drop(identify_guards);
        channel.release().await.unwrap();
        sender.send(b"after-pairing".to_vec()).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), payload.recv())
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
            b"after-pairing"
        );
        payload.send(b"still-held".to_vec()).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), sender.recv())
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
            b"still-held"
        );
        assert!(
            !incoming_task.is_finished(),
            "Identify did not end the incoming QUIC payload task"
        );
        assert_eq!(held.release.available_permits(), 0);
    }
    scanner.set_add_device_mode(false);
    scan.abort();
    let _ = scan.await;
    drop(sender);
    drop(payload);
    held.release.add_permits(1);
    tokio::time::timeout(Duration::from_secs(2), held.finished.notified())
        .await
        .unwrap();
    let local_close = local.service.shutdown().await;
    let remote_close = remote.service.shutdown().await;
    let target_close = target.service.shutdown().await;
    let task_close = tokio::time::timeout(Duration::from_secs(2), incoming_task).await;
    eprintln!("incoming QUIC heard={heard} local_close={local_close:?} remote_close={remote_close:?} task_close={task_close:?}");
    assert!(heard, "a retained incoming QUIC payload must not keep the first-frame pairing step and block Scanner discovery for the next Identify");
    local_close.unwrap();
    remote_close.unwrap();
    target_close.unwrap();
    task_close.unwrap().unwrap();
}
