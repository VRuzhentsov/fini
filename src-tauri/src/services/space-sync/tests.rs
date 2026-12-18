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
        let dir = std::env::temp_dir().join(format!("fini-space-sync-specs-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self::open(&dir)
    }

    fn open(dir: &Path) -> Self {
        let db: Arc<dyn DbDataSource> = Arc::new(DieselDbDataSource::new(DbPool::open_for_test(
            &dir.join("fini.db"),
        )));
        let docs: Arc<dyn SpaceDocDataSource> = Arc::new(LoroSpaceDocDataSource::new(dir).unwrap());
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
        self.frames
            .lock()
            .unwrap()
            .push(crate::services::channel_service::codec::decode_frame(
                &payload,
            )?);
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
        assert!(fixture
            .service
            .try_claim_session("peer-a", ChannelKind::Bluetooth, tx.clone()));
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
