pub mod models;
#[cfg(not(feature = "ui-plane"))]
extern crate self as tauri;
#[cfg(not(feature = "ui-plane"))]
pub mod async_runtime;
pub mod repositories;
mod schema;
mod services;
mod utils;
// mod voice;       // postponed
// mod model_download; // postponed

#[cfg(feature = "ui-plane")]
use repositories::{
    ChannelRepository, DbDataSource, DeviceRepository, DieselDbDataSource, LoroSpaceDocDataSource,
    QuestRepository, ReminderRepository, SpaceDocDataSource, SpaceMappingRepository,
    SpaceRepository,
};
#[cfg(feature = "ui-plane")]
use services::backup::{backup_compare_import, backup_export, backup_import};
#[cfg(feature = "ui-plane")]
use services::db::{app_db_path, DbPool};
#[cfg(feature = "ui-plane")]
mod commands;
#[cfg(feature = "ui-plane")]
use commands::channel_commands::channel_probe_bluetooth;
#[cfg(all(feature = "ui-plane", feature = "devtools"))]
use commands::channel_commands::channel_set_test_switch;
#[cfg(feature = "ui-plane")]
use commands::device_commands::{
    device_available_devices, device_debug_status, device_enter_add_mode, device_get_identity,
    device_heard_devices, device_identify_bluetooth_device, device_leave_add_mode,
    device_list_channel_statuses, device_pair_accept_request, device_pair_acknowledge_request,
    device_pair_complete_request, device_pair_incoming_requests, device_pair_outgoing_completions,
    device_pair_outgoing_updates, device_paired_devices, device_send_pair_request,
    device_send_pair_request_bluetooth, device_set_channel_enabled, device_set_primary_channel,
    device_unpair, device_update_last_seen, device_update_paired_device,
};
#[cfg(feature = "ui-plane")]
use commands::space_sync_commands::{
    space_sync_accept_remote_mappings, space_sync_compare, space_sync_list_mappings,
    space_sync_queue_summary, space_sync_session_channel, space_sync_set_custom_space_mapping,
    space_sync_status, space_sync_take_mapping_updates, space_sync_update_mappings,
};
#[cfg(all(feature = "ui-plane", feature = "devtools"))]
use services::notification::{
    e2e_clear_notification_events, e2e_list_notification_events, e2e_receive_notification_action,
    NotificationObserverState,
};
#[cfg(feature = "ui-plane")]
use services::notification::{
    receive_action, setup_notifications, SchedulerState, FOREGROUND_FIRE_EVENT, TAP_EVENT,
};
#[cfg(feature = "ui-plane")]
mod resume_watcher;
#[cfg(feature = "ui-plane")]
use commands::quest_commands::{
    quest_complete_open_days, quest_create, quest_delete, quest_find_focus, quest_list,
    quest_list_history, quest_move, quest_purge, quest_restore, quest_set_focus, quest_update,
};
#[cfg(feature = "ui-plane")]
use commands::space_commands::{
    space_create, space_delete, space_list, space_start, space_status, space_update,
};
#[cfg(feature = "ui-plane")]
use services::bluetooth_channel_service::BluetoothChannelService;
#[cfg(feature = "ui-plane")]
use services::device_service::DeviceService;
#[cfg(feature = "ui-plane")]
use services::network_channel_service::NetworkChannelService;
#[cfg(feature = "ui-plane")]
use services::reconciler;
#[cfg(feature = "ui-plane")]
use services::reminder::{
    reminder_cancel_notifications, reminder_create, reminder_delete, reminder_list,
    reminder_update, ReminderService,
};
#[cfg(feature = "ui-plane")]
use services::settings::{self, ThemeMode};
#[cfg(feature = "ui-plane")]
use services::space_sync_service::{SpaceSyncInput, SpaceSyncService, UPDATES_COMPARE_INTERVAL};
#[cfg(feature = "ui-plane")]
use tauri::{AppHandle, Emitter, Manager};
#[cfg(all(
    feature = "ui-plane",
    any(target_os = "linux", target_os = "macos", target_os = "windows"),
    not(debug_assertions)
))]
use tauri_plugin_autostart::ManagerExt;

#[cfg(feature = "ui-plane")]
const THEME_EVENT: &str = "theme://changed";

/// Loopback port the devtools control plane listens on for Android debug
/// builds. Matches the tauri-mcp `driver_session` tool's own default port, so
/// `adb forward tcp:9223 tcp:9223` is the only step needed to drive a real
/// device from the host. Desktop builds use a unix socket instead -- see the
/// plugin registration in `run` for why Android can't.
#[cfg(all(feature = "devtools", target_os = "android"))]
const DEVTOOLS_ANDROID_TCP_PORT: u16 = 9223;

#[cfg(feature = "ui-plane")]
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct StartupRecovery {
    kind: &'static str,
    title: &'static str,
    message: String,
}

#[cfg(feature = "ui-plane")]
#[cfg(feature = "ui-plane")]
fn unsupported_schema_startup_recovery(error: String) -> Option<StartupRecovery> {
    if !error.contains("database schema is not supported by this Fini binary") {
        return None;
    }

    Some(StartupRecovery {
        kind: "update-required",
        title: "Update required",
        message: error,
    })
}

// These commands use `async` so they execute off the main thread.
#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn startup_recovery(owner: tauri::State<CoreStartup>) -> Result<Option<StartupRecovery>, String> {
    Ok(owner.snapshot().recovery)
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn notification_action(
    app: AppHandle,
    action_id: String,
    reminder_id: String,
    _service: commands::ReadyState<std::sync::Arc<ReminderService>>,
) {
    receive_action(&app, &action_id, &reminder_id);
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn notification_tap(
    app: AppHandle,
    reminder_id: String,
    _service: commands::ReadyState<std::sync::Arc<ReminderService>>,
) {
    receive_action(&app, "tap", &reminder_id);
}

// Suppress unused-constant warnings; these are used by frontend listeners.
#[cfg(feature = "ui-plane")]
const _: &str = FOREGROUND_FIRE_EVENT;
#[cfg(feature = "ui-plane")]
const _: &str = TAP_EVENT;

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn get_theme_mode(db: tauri::State<DbPool>) -> Result<String, String> {
    let mut conn = db.get()?;
    settings::theme_mode(&mut conn).map(|mode| mode.as_str().to_string())
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn set_theme_mode(
    app: AppHandle,
    db: tauri::State<DbPool>,
    mode: String,
) -> Result<String, String> {
    let mode = ThemeMode::parse(&mode).ok_or_else(|| "invalid theme mode".to_string())?;
    let mut conn = db.get()?;
    let mode = settings::set_theme_mode(&mut conn, mode)?;
    let effective = settings::theme_hint(&mut conn);
    settings::apply_native_theme(&app, &effective);
    let _ = app.emit(THEME_EVENT, effective);
    Ok(mode.as_str().to_string())
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn theme_hint(db: tauri::State<DbPool>) -> Result<String, String> {
    let mut conn = db.get()?;
    Ok(settings::theme_hint(&mut conn))
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn get_auto_update_enabled(db: tauri::State<DbPool>) -> Result<bool, String> {
    let mut conn = db.get()?;
    settings::automatic_updates_enabled(&mut conn)
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn set_auto_update_enabled(db: tauri::State<DbPool>, enabled: bool) -> Result<bool, String> {
    let mut conn = db.get()?;
    settings::set_automatic_updates_enabled(&mut conn, enabled)
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn startup_auto_update_supported() -> bool {
    services::desktop_update::startup_auto_update_supported()
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
async fn sync_native_theme(app: AppHandle, theme: String) -> Result<(), String> {
    app.state::<settings::NativeTheme>()
        .sync(&app, &theme)
        .await
}

/// The Tauri event that carries every `Event` of the event bus to the UI
/// (ADR-0010 D9).
#[cfg(feature = "ui-plane")]
const FINI_EVENT: &str = "fini-event";

/// Send each event of the bus to the UI. If events are lost, request a full
/// data read: quest events that remain identify only some of the changes.
#[cfg(feature = "ui-plane")]
async fn receive_events(
    mut events: tokio::sync::broadcast::Receiver<models::Event>,
    mut emit: impl FnMut(models::Event),
) {
    loop {
        match events.recv().await {
            Ok(event) => emit(event),
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                emit(models::Event::SpaceDataChanged);
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        }
    }
}

#[cfg(feature = "cli-plane")]
pub fn start_cli() -> i32 {
    services::cli::start(std::env::args().collect())
}

/// The log level everything below `app_builder`'s explicit per-target overrides is
/// filtered at: `Info`, unless `FINI_LOG_LEVEL` names another one.
///
/// Pinned to `Info` outright before. That is the right default -- `debug` and
/// `trace` on the Bluetooth path are per-fragment -- but it was also the only
/// level obtainable, and the whole datagram transport logs its *successful*
/// steps below it. So a channel that connected and then moved no bytes
/// produced exactly the same log as one that never tried: hours of hardware
/// runs went into inferring, from silence, something one `debug` line states.
/// `RUST_LOG` does not reach here, because `tauri-plugin-log` is what routes
/// records on Android and it takes a level, not a filter string.
///
/// An Android app process inherits no environment, so the variable can only
/// ever be set on desktop. The `debug` buildType is installed for no reason
/// other than being diagnosed -- it carries its own `.debug` application id
/// and never replaces the Play Store install (see `fini-android-testing`) --
/// so there it logs at `debug` outright. Both halves of a Bluetooth failure
/// then say what they did, instead of only the half running on this machine.
#[cfg(feature = "ui-plane")]
fn base_log_level() -> log::LevelFilter {
    if let Ok(requested) = std::env::var("FINI_LOG_LEVEL") {
        return requested.parse().unwrap_or(log::LevelFilter::Info);
    }
    if cfg!(all(target_os = "android", debug_assertions)) {
        return log::LevelFilter::Debug;
    }
    log::LevelFilter::Info
}

#[cfg(feature = "ui-plane")]
fn app_builder() -> tauri::Builder<tauri::Wry> {
    let builder = tauri::Builder::default()
        // Registered first, and unconditionally (not gated on
        // `debug_assertions`) -- on Android that guard is exactly what
        // makes a release build silent: `tauri-plugin-log` is what routes
        // records (both `ble_gatt`'s own, and fini's) to logcat there, and
        // a debug-only registration means a release install has no logger
        // installed at all, so every `log::info!`/`warn!`/`error!` call
        // anywhere in the process -- ble-gatt's included -- is silently
        // dropped rather than merely quiet. See ble-gatt's own
        // docs/logging.md, which already assumes this is wired up here.
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(base_log_level())
                .level_for("tracing::span", log::LevelFilter::Warn)
                .level_for("iroh", log::LevelFilter::Warn)
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: None,
                    }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init());
    // Ships ble-gatt's Kotlin bridge and Bluetooth permissions on Android;
    // `services::ble_plugin` reaches it from the Bluetooth channel.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_ble_gatt::init());
    #[cfg(all(
        feature = "desktop-updater",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(all(
        any(target_os = "linux", target_os = "macos", target_os = "windows"),
        not(debug_assertions)
    ))]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        tauri_plugin_autostart::MacosLauncher::LaunchAgent,
        None,
    ));
    // Desktop: a unix socket by default, whose path the e2e harness hands
    // each virtual Linux test device (`TAURI_PLAYWRIGHT_SOCKET`, see
    // specs/e2e/multi-device/providers/linux.ts) -- the harness
    // spawns those processes, so it can pick a path and know when the socket
    // appears.
    //
    // `FINI_DEVTOOLS_TCP_PORT` switches this instance to TCP instead, for a
    // long-lived debug app the harness does *not* spawn: a test device with the
    // physical source (`linux@tcp:<port>` in FINI_E2E_TEST_DEVICES) is
    // addressed by port, exactly like a phone reached over `adb forward`, so
    // a desktop and a device end up equally reachable rather than needing two
    // different connection styles. Note `socket_path` must be cleared, not
    // merely accompanied by `tcp_port` -- see the Android arm below for why.
    #[cfg(all(feature = "devtools", not(target_os = "android")))]
    let builder = {
        let tcp_port = std::env::var("FINI_DEVTOOLS_TCP_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok());
        let config = match tcp_port {
            Some(port) => tauri_plugin_playwright::PluginConfig {
                socket_path: None,
                tcp_port: Some(port),
                window_label: None,
            },
            None => {
                // Falls back to the user's runtime dir rather than a shared
                // world-writable /tmp path: the socket is a control channel
                // into this process, and XDG_RUNTIME_DIR is both the correct
                // place for one and already per-user and per-session. The
                // e2e harness always passes an explicit path anyway, so
                // this default only covers a manual run.
                let socket_path = std::env::var("TAURI_PLAYWRIGHT_SOCKET").unwrap_or_else(|_| {
                    let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|_| std::env::temp_dir());
                    runtime_dir
                        .join("fini-playwright.sock")
                        .to_string_lossy()
                        .into_owned()
                });
                tauri_plugin_playwright::PluginConfig::new().socket_path(&socket_path)
            }
        };
        builder.plugin(tauri_plugin_playwright::init_with_config(config))
    };
    // Android: TCP instead. A unix socket is unusable here -- the plugin's
    // default path lives outside the app sandbox, so binding it fails with
    // "unix server error: Permission denied (os error 13)", and there is no
    // way to hand the process a different path anyway (`am start` cannot set
    // environment variables, unlike the spawn of a virtual Linux test device). TCP
    // on loopback is reachable from a host via `adb forward tcp:9223
    // tcp:9223`, and 9223 is what the tauri-mcp `driver_session` tool
    // already defaults to.
    // `socket_path` must be cleared, not just left at its default alongside
    // `tcp_port`: the plugin's own `server::start` takes the unix branch
    // whenever `socket_path` is `Some` and *returns* from it, so the TCP
    // listener is only ever reached when the socket path is `None`. Android
    // counts as unix, so leaving the default in place means the plugin binds
    // nothing at all here (it just logs the failed unix bind and stops).
    // Built as a struct literal because `PluginConfig::new()` seeds
    // `socket_path` with the desktop default and exposes no setter to unset it.
    #[cfg(all(feature = "devtools", target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_playwright::init_with_config(
        tauri_plugin_playwright::PluginConfig {
            socket_path: None,
            tcp_port: Some(DEVTOOLS_ANDROID_TCP_PORT),
            window_label: None,
        },
    ));
    builder
}

#[cfg(feature = "ui-plane")]
#[derive(Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum StartupState {
    Loading,
    Ready,
    Failed,
}

#[cfg(feature = "ui-plane")]
#[derive(Clone, serde::Serialize)]
struct StartupStatus {
    state: StartupState,
    error: Option<String>,
    recovery: Option<StartupRecovery>,
}

#[cfg(feature = "ui-plane")]
struct CoreStartup {
    status: tokio::sync::watch::Sender<StartupStatus>,
    worker: std::sync::Mutex<Option<std::thread::JoinHandle<()>>>,
    stopping: std::sync::atomic::AtomicBool,
    activity_up: std::sync::atomic::AtomicBool,
    stop_signal: tokio::sync::watch::Sender<bool>,
    tasks: std::sync::Mutex<Vec<tauri::async_runtime::JoinHandle<()>>>,
}

#[cfg(feature = "ui-plane")]
impl CoreStartup {
    fn new() -> Self {
        Self {
            status: tokio::sync::watch::channel(StartupStatus {
                state: StartupState::Loading,
                error: None,
                recovery: None,
            })
            .0,
            worker: std::sync::Mutex::new(None),
            stopping: std::sync::atomic::AtomicBool::new(false),
            activity_up: std::sync::atomic::AtomicBool::new(false),
            stop_signal: tokio::sync::watch::channel(false).0,
            tasks: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn snapshot(&self) -> StartupStatus {
        self.status.borrow().clone()
    }

    fn check_running(&self) -> Result<(), String> {
        if self.stopping.load(std::sync::atomic::Ordering::Acquire) {
            Err("core startup stopped".into())
        } else {
            Ok(())
        }
    }

    fn start(&self, app: AppHandle) -> StartupStatus {
        let mut worker = self
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.stopping.load(std::sync::atomic::Ordering::Acquire)
            || self.snapshot().state == StartupState::Ready
            || (self.snapshot().state == StartupState::Loading
                && worker.as_ref().is_some_and(|worker| !worker.is_finished()))
        {
            return self.snapshot();
        }
        if let Some(previous) = worker.take() {
            let _ = previous.join();
        }
        self.status.send_replace(StartupStatus {
            state: StartupState::Loading,
            error: None,
            recovery: None,
        });
        match std::thread::Builder::new()
            .name("fini-core-start".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                    || -> Result<(), String> {
                        let owner = app.state::<CoreStartup>();
                        owner.check_running()?;
                        let path = app_db_path(&app)?;
                        let pool = DbPool::open(&path)?;
                        owner.check_running()?;
                        let data_dir = path.parent().ok_or("data folder is absent")?;
                        start_data_services(&app, pool, data_dir).map_err(|error| error.to_string())
                    },
                ))
                .unwrap_or_else(|_| Err("core startup failed unexpectedly".into()));
                let owner = app.state::<CoreStartup>();
                let status = match result {
                    Ok(()) if owner.check_running().is_ok() => StartupStatus {
                        state: StartupState::Ready,
                        error: None,
                        recovery: None,
                    },
                    Ok(()) => StartupStatus {
                        state: StartupState::Failed,
                        error: Some("core startup stopped".into()),
                        recovery: None,
                    },
                    Err(error) => StartupStatus {
                        state: StartupState::Failed,
                        recovery: unsupported_schema_startup_recovery(error.clone()),
                        error: Some(error),
                    },
                };
                if status.recovery.is_some() {
                    services::desktop_update::spawn_startup_auto_update(&app, true);
                }
                owner.status.send_replace(status);
            }) {
            Ok(started) => *worker = Some(started),
            Err(error) => {
                self.status.send_replace(StartupStatus {
                    state: StartupState::Failed,
                    error: Some(error.to_string()),
                    recovery: None,
                });
            }
        }
        self.snapshot()
    }

    fn retain(&self, task: tauri::async_runtime::JoinHandle<()>) {
        self.tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(task);
    }

    fn start_task(&self, future: impl std::future::Future<Output = ()> + Send + 'static) {
        let mut stopping = self.stop_signal.subscribe();
        self.retain(tauri::async_runtime::spawn(async move {
            tokio::select! {
                biased;
                _ = stopping.wait_for(|stop| *stop) => {},
                () = future => {},
            }
        }));
    }

    fn stop(&self, app: &AppHandle) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::Release);
        self.stop_signal.send_replace(true);
        if let Some(sync) = app.try_state::<std::sync::Arc<SpaceSyncService>>() {
            sync.stop_admission();
        }
        if let Some(scheduler) = app.try_state::<SchedulerState>() {
            scheduler.stop();
        }
        if let Some(reminders) = app.try_state::<std::sync::Arc<ReminderService>>() {
            reminders.stop();
        }
        if let Some(worker) = self
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            let _ = worker.join();
        }
        // Startup can publish an owner after the first lookup. Its worker is now joined.
        if let Some(scheduler) = app.try_state::<SchedulerState>() {
            scheduler.stop();
        }
        if let Some(reminders) = app.try_state::<std::sync::Arc<ReminderService>>() {
            reminders.stop();
        }
        if let Some(sync) = app.try_state::<std::sync::Arc<SpaceSyncService>>() {
            sync.stop_admission();
        }
        let tasks: Vec<_> = self
            .tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect();
        for task in tasks {
            if let Err(error) = tauri::async_runtime::block_on(task) {
                log::warn!("[startup] task stopped with an error: {error}");
            }
        }
        self.status.send_replace(StartupStatus {
            state: StartupState::Failed,
            error: Some("core stopped".into()),
            recovery: None,
        });
    }
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn startup_status(owner: tauri::State<CoreStartup>) -> StartupStatus {
    owner.snapshot()
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
async fn startup_wait(owner: tauri::State<'_, CoreStartup>) -> Result<StartupStatus, String> {
    let mut status = owner.status.subscribe();
    loop {
        let snapshot = status.borrow_and_update().clone();
        if snapshot.state != StartupState::Loading {
            return Ok(snapshot);
        }
        status.changed().await.map_err(|error| error.to_string())?;
    }
}

#[cfg(feature = "ui-plane")]
#[tauri::command(async)]
fn startup_start(app: AppHandle, owner: tauri::State<CoreStartup>) -> StartupStatus {
    owner.start(app)
}

#[cfg(feature = "ui-plane")]
fn start_services(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "android")]
    services::ble_plugin::install(app.handle());
    app.state::<CoreStartup>().start(app.handle().clone());
    Ok(())
}

/// Construct and publish core owners on the owned startup worker.
#[cfg(feature = "ui-plane")]
fn start_data_services(
    app: &AppHandle,
    pool: DbPool,
    data_dir: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let docs: std::sync::Arc<dyn SpaceDocDataSource> =
        std::sync::Arc::new(LoroSpaceDocDataSource::new(data_dir)?);
    let local: std::sync::Arc<dyn DbDataSource> =
        std::sync::Arc::new(DieselDbDataSource::new(pool.clone()));
    let quests = std::sync::Arc::new(QuestRepository::new(docs.clone(), local.clone()));
    let spaces = std::sync::Arc::new(SpaceRepository::new(docs.clone(), local.clone()));
    spaces.status()?;
    let reminders = std::sync::Arc::new(ReminderRepository::new(local.clone(), docs.clone()));
    let paired_devices = std::sync::Arc::new(DeviceRepository::new(local.clone()));
    let channels = std::sync::Arc::new(ChannelRepository::new(local.clone()));
    let mappings = std::sync::Arc::new(SpaceMappingRepository::new(local.clone()));
    let reminder_service = std::sync::Arc::new(ReminderService::new(
        reminders.clone(),
        quests.clone(),
        docs.clone(),
        pool.clone(),
    ));
    // The composition root (ADR-0010 D5, D15): the identity first,
    // then the channels, then the services that use them, and the
    // channels' link handlers last.
    use services::channel_service::{ChannelService, LinkHandlers};
    let identity = paired_devices.update_identity(data_dir)?;
    let bus = std::sync::Arc::new(services::event_bus_service::EventBus::default());
    let network = NetworkChannelService::new(
        identity.clone(),
        paired_devices.clone(),
        channels.clone(),
        bus.clone(),
    );
    let bluetooth = BluetoothChannelService::new(
        identity.clone(),
        paired_devices.clone(),
        channels.clone(),
        bus.clone(),
    );
    let space_sync = SpaceSyncService::new(SpaceSyncInput {
        identity: identity.clone(),
        docs: docs.clone(),
        quests: quests.clone(),
        reminders: reminders.clone(),
        spaces: spaces.clone(),
        mappings: mappings.clone(),
        devices: paired_devices.clone(),
        channels: channels.clone(),
        bus: bus.clone(),
        network: network.clone(),
        bluetooth: bluetooth.clone(),
    })?;
    let devices = DeviceService::new(
        identity,
        paired_devices.clone(),
        channels.clone(),
        bus.clone(),
        network.clone(),
        bluetooth.clone(),
    );
    let handlers = LinkHandlers {
        peer: devices.clone(),
        session: space_sync.clone(),
    };
    network.set_link_handlers(handlers.clone());
    bluetooth.set_link_handlers(handlers);

    app.state::<CoreStartup>().check_running()?;
    // Publish only after the required owners have all been constructed.
    app.manage(pool.clone());
    app.manage(docs.clone());
    app.manage(local);
    app.manage(quests.clone());
    app.manage(spaces);
    app.manage(reminders.clone());
    app.manage(paired_devices);
    app.manage(channels);
    app.manage(mappings);
    app.manage(reminder_service.clone());
    app.manage(SchedulerState::new());
    #[cfg(feature = "devtools")]
    app.manage(NotificationObserverState::new());

    setup_notifications(app);

    #[cfg(target_os = "linux")]
    app.state::<CoreStartup>()
        .start_task(settings::NativeTheme::watch_system(app.clone()));

    #[cfg(all(
        feature = "ui-plane",
        any(target_os = "linux", target_os = "macos", target_os = "windows"),
        not(debug_assertions)
    ))]
    if std::env::var_os("FLATPAK_ID").is_none() {
        if let Err(e) = app.autolaunch().enable() {
            eprintln!("[autostart] enable failed: {e}");
        }
    }

    let reminder_app = app.clone();
    let reminder_pool = pool.clone();
    let reminder_quests = quests.clone();
    let reminder_rows = reminders.clone();
    let reminder_owner = reminder_service.clone();
    app.state::<CoreStartup>()
        .retain(tauri::async_runtime::spawn_blocking(move || {
            if reminder_app.state::<CoreStartup>().check_running().is_ok() {
                reconciler::start(
                    &reminder_app,
                    &reminder_pool,
                    &reminder_quests,
                    &reminder_rows,
                    &reminder_owner,
                );
            }
        }));

    app.state::<CoreStartup>().start_task(resume_watcher::start(
        app.clone(),
        pool.clone(),
        quests.clone(),
        reminders,
        reminder_service.clone(),
    ));

    let enabled = pool
        .get()
        .ok()
        .and_then(|mut conn| settings::automatic_updates_enabled(&mut conn).ok())
        .unwrap_or(true);
    services::desktop_update::spawn_startup_auto_update(app, enabled);
    #[cfg(target_os = "linux")]
    if let Err(error) = services::appimage_desktop::self_register_appimage_desktop_entry() {
        log::warn!("[startup] desktop entry: {error}");
    }
    let event_app = app.clone();
    app.state::<CoreStartup>()
        .start_task(receive_events(bus.subscribe(), move |event| {
            let _ = event_app.emit(FINI_EVENT, event);
        }));
    let reminder_events = bus.subscribe();
    let reminder_app = app.clone();
    let receiver = reminder_service.clone();
    app.state::<CoreStartup>().start_task(async move {
        receiver.receive_events(reminder_events, reminder_app).await;
    });
    let maintenance_app = app.clone();
    let maintenance_sync = space_sync.clone();
    let maintenance_quests = quests;
    let maintenance_docs = docs.clone();
    let maintenance_reminders = reminder_service.clone();
    app.state::<CoreStartup>()
        .retain(tauri::async_runtime::spawn_blocking(move || {
            if maintenance_app
                .state::<CoreStartup>()
                .check_running()
                .is_err()
            {
                return;
            }
            let result = maintenance_sync.update_local(false, || {
                maintenance_app.state::<CoreStartup>().check_running()?;
                maintenance_quests.move_stored_quest_references()?;
                maintenance_app.state::<CoreStartup>().check_running()?;
                let rows = maintenance_quests.purge()?;
                for id in rows {
                    maintenance_app.state::<CoreStartup>().check_running()?;
                    if maintenance_docs.get_quest(&id)?.is_none() {
                        maintenance_reminders.cancel_notifications(&maintenance_app, &id, &[])?;
                    }
                }
                for space in maintenance_docs.list_spaces()? {
                    maintenance_app.state::<CoreStartup>().check_running()?;
                    maintenance_docs.export_snapshot_file(&space.id)?;
                }
                Ok(())
            });
            if let Err(error) = result {
                log::warn!("[startup] maintenance failed: {error}");
            }
        }));
    {
        let sync = space_sync.clone();
        let comparison_app = app.clone();
        app.state::<CoreStartup>().start_task(async move {
            let mut interval = tokio::time::interval(UPDATES_COMPARE_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if comparison_app
                    .state::<CoreStartup>()
                    .check_running()
                    .is_err()
                {
                    return;
                }
                let result = tokio::task::block_in_place(|| {
                    for quest_id in sync.compare_cli_updates()? {
                        comparison_app.state::<CoreStartup>().check_running()?;
                        reminder_service.schedule_reminders(&comparison_app, &quest_id)?;
                    }
                    Ok::<(), String>(())
                });
                if let Err(error) = result {
                    log::warn!("[space-sync] could not import CLI changes: {error}");
                }
            }
        });
    }
    network.clone().start_discovery();
    network.clone().start_serving();
    bluetooth.clone().start_discovery();
    bluetooth.clone().start_serving();
    // Sync runs from app start, not from the frontend's first tick:
    // held connections come up while the frontend still loads.
    app.manage(space_sync.clone());
    if app
        .state::<CoreStartup>()
        .activity_up
        .load(std::sync::atomic::Ordering::Acquire)
    {
        space_sync.record_activity_up();
    }
    space_sync.start();
    space_sync.wake();
    app.manage(bus);
    app.manage(network);
    app.manage(bluetooth);

    app.manage(devices);
    Ok(())
}

#[cfg(feature = "ui-plane")]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn start() {
    // Install the shared TLS provider before channels or webviews start.
    let _ = rustls::crypto::ring::default_provider().install_default();
    app_builder()
        .manage(CoreStartup::new())
        .manage(settings::NativeTheme::default())
        .setup(start_services)
        .invoke_handler(tauri::generate_handler![
            space_list,
            backup_export,
            backup_compare_import,
            backup_import,
            space_create,
            space_update,
            space_delete,
            quest_list,
            quest_find_focus,
            quest_create,
            quest_set_focus,
            quest_update,
            quest_move,
            quest_delete,
            quest_complete_open_days,
            quest_restore,
            quest_purge,
            quest_list_history,
            reminder_list,
            reminder_create,
            reminder_update,
            reminder_delete,
            reminder_cancel_notifications,
            device_get_identity,
            device_enter_add_mode,
            device_leave_add_mode,
            device_available_devices,
            device_heard_devices,
            device_identify_bluetooth_device,
            device_send_pair_request,
            device_send_pair_request_bluetooth,
            device_pair_incoming_requests,
            device_pair_outgoing_updates,
            device_pair_outgoing_completions,
            device_pair_accept_request,
            device_pair_complete_request,
            device_pair_acknowledge_request,
            device_debug_status,
            device_paired_devices,
            device_update_paired_device,
            device_unpair,
            device_update_last_seen,
            device_list_channel_statuses,
            device_set_channel_enabled,
            device_set_primary_channel,
            channel_probe_bluetooth,
            space_sync_list_mappings,
            space_sync_update_mappings,
            space_sync_accept_remote_mappings,
            space_sync_set_custom_space_mapping,
            space_sync_take_mapping_updates,
            space_sync_session_channel,
            space_sync_compare,
            space_sync_status,
            space_sync_queue_summary,
            theme_hint,
            get_auto_update_enabled,
            set_auto_update_enabled,
            startup_auto_update_supported,
            get_theme_mode,
            set_theme_mode,
            sync_native_theme,
            startup_recovery,
            startup_status,
            startup_wait,
            startup_start,
            space_status,
            space_start,
            notification_action,
            notification_tap,
            #[cfg(feature = "devtools")]
            e2e_list_notification_events,
            #[cfg(feature = "devtools")]
            e2e_clear_notification_events,
            #[cfg(feature = "devtools")]
            e2e_receive_notification_action,
            #[cfg(feature = "devtools")]
            channel_set_test_switch,
        ])
        // The webview starts to load: on Android the Activity is up, so
        // Bluetooth and the foreground service may start now, not when the
        // frontend mounts. Before the services started, the service start
        // records it.
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                webview
                    .state::<CoreStartup>()
                    .activity_up
                    .store(true, std::sync::atomic::Ordering::Release);
                if let Some(space_sync) = webview.try_state::<std::sync::Arc<SpaceSyncService>>() {
                    space_sync.record_activity_up();
                    space_sync.wake();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Android Activity and page lifetime do not own the process-wide channel.
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<CoreStartup>().stop(app);
                if let Some(sync) = app.try_state::<std::sync::Arc<SpaceSyncService>>() {
                    sync.shutdown();
                }
                if let Some(reminders) = app.try_state::<std::sync::Arc<ReminderService>>() {
                    reminders.shutdown();
                }
                if let Some(docs) = app.try_state::<std::sync::Arc<dyn SpaceDocDataSource>>() {
                    docs.close();
                }
                #[cfg(any(target_os = "linux", target_os = "windows"))]
                if let Some(bluetooth) = app.try_state::<std::sync::Arc<BluetoothChannelService>>()
                {
                    if let Err(err) = tauri::async_runtime::block_on(bluetooth.shutdown()) {
                        log::error!("[transport][ble] shutdown failed: {err}");
                    }
                }
            }
        });
}

#[cfg(all(test, feature = "ui-plane"))]
mod tests {
    use super::{receive_events, unsupported_schema_startup_recovery};
    use crate::models::Event;

    #[tokio::test]
    async fn lost_quest_events_request_a_full_data_read() {
        let capacity = 256;
        let count = 300;
        let (bus, events) = tokio::sync::broadcast::channel(capacity);
        for id in 0..count {
            bus.send(Event::QuestUpdated {
                quest_id: id.to_string(),
                notification_order: Some(1),
            })
            .unwrap();
        }
        drop(bus);

        let mut sent = Vec::new();
        receive_events(events, |event| sent.push(event)).await;

        assert!(matches!(sent.first(), Some(Event::SpaceDataChanged)));
        assert_eq!(sent.len(), capacity + 1);
        assert!(
            matches!(sent.last(), Some(Event::QuestUpdated { quest_id, .. }) if quest_id == &(count - 1).to_string())
        );
    }

    #[tokio::test]
    async fn received_quest_events_keep_their_order_without_a_full_data_read() {
        let (bus, events) = tokio::sync::broadcast::channel(256);
        for id in ["first", "second"] {
            bus.send(Event::QuestUpdated {
                quest_id: id.to_string(),
                notification_order: Some(1),
            })
            .unwrap();
        }
        drop(bus);

        let mut sent = Vec::new();
        receive_events(events, |event| sent.push(event)).await;

        assert_eq!(sent.len(), 2);
        assert!(matches!(&sent[0], Event::QuestUpdated { quest_id, .. } if quest_id == "first"));
        assert!(matches!(&sent[1], Event::QuestUpdated { quest_id, .. } if quest_id == "second"));
    }

    #[tokio::test]
    async fn closed_event_bus_ends_without_a_full_data_read() {
        let (bus, events) = tokio::sync::broadcast::channel(256);
        drop(bus);

        let mut sent = Vec::new();
        receive_events(events, |event| sent.push(event)).await;

        assert!(sent.is_empty());
    }

    #[test]
    fn unsupported_schema_error_selects_update_required_recovery() {
        let recovery = unsupported_schema_startup_recovery(
            "database schema is not supported by this Fini binary. Update required (AppImage)."
                .to_string(),
        )
        .expect("unsupported schema should route to startup recovery");

        assert_eq!(recovery.kind, "update-required");
        assert_eq!(recovery.title, "Update required");
        assert!(recovery.message.contains("Update required (AppImage)"));
    }

    #[test]
    fn unrelated_database_error_remains_startup_failure() {
        assert!(
            unsupported_schema_startup_recovery("failed to open database".to_string()).is_none()
        );
    }
}
