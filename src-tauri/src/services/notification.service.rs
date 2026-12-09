use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use diesel::prelude::*;
#[cfg(feature = "devtools")]
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(target_os = "android")]
use tauri_plugin_notification::Channel;
#[cfg(not(target_os = "linux"))]
use tauri_plugin_notification::NotificationExt;

use crate::models::{InsertNotificationSnooze, NotificationSnooze, Quest, Reminder, Space};
use crate::schema::notification_snoozes;
use crate::services::db::{utc_now, DbPool};
use crate::services::reminder::ReminderService;

#[cfg(not(target_os = "linux"))]
const CHANNEL_ID: &str = "fini.reminders";

#[allow(dead_code)]
const ACTION_TYPE_REMINDER: &str = "reminder";
const ACTION_COMPLETE: &str = "complete";
const ACTION_SNOOZE_30M: &str = "snooze_30m";
const ACTION_SNOOZE_1D: &str = "snooze_1d";

// Tauri event emitted when a notification fires while the app is in the foreground.
pub const FOREGROUND_FIRE_EVENT: &str = "notification://foreground-fire";
// Tauri event emitted when the user taps a reminder notification.
pub const TAP_EVENT: &str = "notification://tap";

pub type ReminderTimer = (String, Option<tauri::async_runtime::JoinHandle<()>>);

/// Each reminder timer keeps its quest id, even after a CLI removes its row.
pub struct SchedulerState(pub Mutex<HashMap<String, ReminderTimer>>);

impl SchedulerState {
    pub fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    fn schedule(
        &self,
        reminder_id: String,
        quest_id: String,
        handle: Option<tauri::async_runtime::JoinHandle<()>>,
    ) {
        let previous = self
            .0
            .lock()
            .unwrap()
            .insert(reminder_id, (quest_id, handle));
        if let Some((_, Some(previous))) = previous {
            previous.abort();
        }
    }
}

#[cfg(feature = "devtools")]
#[derive(Clone, Serialize)]
pub struct NotificationEvent {
    pub phase: String,
    pub delivery_path: String,
    pub reminder_id: String,
    pub quest_id: String,
    pub body: String,
    pub due_at_utc: Option<String>,
    pub scheduled_notification_id: Option<String>,
}

#[cfg(feature = "devtools")]
pub struct NotificationObserverState(pub Mutex<Vec<NotificationEvent>>);

#[cfg(feature = "devtools")]
impl NotificationObserverState {
    pub fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

#[cfg(feature = "devtools")]
fn record_notification_event(app: &AppHandle, event: NotificationEvent) {
    if let Some(state) = app.try_state::<NotificationObserverState>() {
        state.0.lock().unwrap().push(event);
    }
}

#[cfg(feature = "devtools")]
#[tauri::command]
pub fn e2e_list_notification_events(app: AppHandle) -> Result<Vec<NotificationEvent>, String> {
    let state = app
        .try_state::<NotificationObserverState>()
        .ok_or_else(|| "notification observer is not available".to_string())?;
    let events = state.0.lock().unwrap().clone();
    Ok(events)
}

#[cfg(feature = "devtools")]
#[tauri::command]
pub fn e2e_clear_notification_events(app: AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<NotificationObserverState>()
        .ok_or_else(|| "notification observer is not available".to_string())?;
    state.0.lock().unwrap().clear();
    Ok(())
}

/// Receive a notification action directly in a devtools build.
#[cfg(feature = "devtools")]
#[tauri::command]
pub fn e2e_receive_notification_action(
    app: AppHandle,
    reminder_id: String,
    action_id: String,
) -> Result<(), String> {
    receive_action(&app, &action_id, &reminder_id);
    Ok(())
}

/// Register the notification channel and action types on app startup.
pub fn setup_notifications(app: &AppHandle) {
    setup_notification_channel(app);
}

/// Register the notification channel on Android (no-op on other platforms).
pub fn setup_notification_channel(app: &AppHandle) {
    #[cfg(target_os = "android")]
    {
        use tauri_plugin_notification::Importance;
        let channel = Channel::builder(CHANNEL_ID, "Reminders")
            .importance(Importance::Default)
            .build();
        if let Err(e) = app.notification().create_channel(channel) {
            eprintln!("[notification] channel setup failed: {e}");
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

/// Derive a stable i32 notification ID from a reminder UUID string.
#[cfg(not(target_os = "linux"))]
fn notification_id_from_reminder(reminder_id: &str) -> i32 {
    let bytes = reminder_id.as_bytes();
    let mut h: i32 = 0x1505i32;
    for &b in bytes {
        h = h.wrapping_mul(31).wrapping_add(b as i32);
    }
    h
}

/// True when the app window is currently visible and focused.
fn is_app_foreground(app: &AppHandle) -> bool {
    app.webview_windows()
        .values()
        .any(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
}

/// Schedule an OS notification for a reminder.
/// Mobile: uses AlarmManager via tauri-plugin-notification, returns the notification ID.
/// Desktop: spawns an in-process tokio timer; returns None (no OS-level handle needed).
pub fn schedule_reminder(
    app: &AppHandle,
    reminder: &Reminder,
    quest: &Quest,
    space: &Space,
) -> Option<String> {
    #[cfg(mobile)]
    {
        let due_utc = reminder.moment(quest)?;
        let due_ts = due_utc.timestamp();
        let due = time::OffsetDateTime::from_unix_timestamp(due_ts).ok()?;

        let notif_id = notification_id_from_reminder(&reminder.id);
        let body = format!("{} · {}", quest.title, space.name);

        let result = app
            .notification()
            .builder()
            .id(notif_id)
            .channel_id(CHANNEL_ID)
            .title("Fini")
            .body(&body)
            .icon("ic_stat_fini")
            .large_icon("ic_launcher")
            .icon_color("#0057B7")
            .extra("reminder_id", &reminder.id)
            .action_type_id(ACTION_TYPE_REMINDER)
            .schedule(tauri_plugin_notification::Schedule::At {
                date: due,
                repeating: false,
                allow_while_idle: true,
            })
            .show();

        match result {
            Ok(()) => {
                #[cfg(feature = "devtools")]
                record_notification_event(
                    app,
                    NotificationEvent {
                        phase: "scheduled".to_string(),
                        delivery_path: "mobile_plugin".to_string(),
                        reminder_id: reminder.id.clone(),
                        quest_id: quest.id.clone(),
                        body,
                        due_at_utc: Some(due_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
                        scheduled_notification_id: Some(notif_id.to_string()),
                    },
                );
                if let Some(state) = app.try_state::<SchedulerState>() {
                    state.schedule(reminder.id.clone(), quest.id.clone(), None);
                }
                Some(notif_id.to_string())
            }
            Err(e) => {
                eprintln!("[notification] schedule failed for {}: {e}", reminder.id);
                None
            }
        }
    }
    #[cfg(not(mobile))]
    {
        let due_utc = reminder.moment(quest)?;
        let now = chrono::Utc::now();
        let wait_ms = (due_utc - now).num_milliseconds();
        if wait_ms <= 0 {
            return None;
        }

        #[cfg(feature = "devtools")]
        let body = format!("{} · {}", quest.title, space.name);
        #[cfg(not(feature = "devtools"))]
        let _ = space;
        let app_clone = app.clone();
        let reminder_id = reminder.id.clone();
        let reminder_id_key = reminder_id.clone();
        let expected = reminder.clone();
        let target = quest.clone();

        let handle = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(wait_ms as u64)).await;
            tokio::task::block_in_place(|| {
                if let Some(service) = app_clone.try_state::<Arc<ReminderService>>() {
                    if let Ok(Some((quest, space))) =
                        service.notification_target(&app_clone, &expected, &target)
                    {
                        let body = format!("{} · {}", quest.title, space.name);
                        show_now(&app_clone, &reminder_id, &quest.id, &body);
                        if let Err(error) = service.schedule_next_reminder(&app_clone, &expected) {
                            log::warn!("[notification] could not schedule next reminder: {error}");
                        }
                    }
                }
            });
        });

        if let Some(state) = app.try_state::<SchedulerState>() {
            state.schedule(reminder_id_key, quest.id.clone(), Some(handle));
        } else {
            handle.abort();
        }

        #[cfg(feature = "devtools")]
        record_notification_event(
            app,
            NotificationEvent {
                phase: "scheduled".to_string(),
                delivery_path: "desktop_in_process".to_string(),
                reminder_id: reminder.id.clone(),
                quest_id: quest.id.clone(),
                body,
                due_at_utc: Some(due_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
                scheduled_notification_id: None,
            },
        );

        None
    }
}

/// Show a past-due reminder as an OS notification, also when the app has focus.
pub fn show_reminder(app: &AppHandle, reminder: &Reminder, quest: &Quest, scheduled_space: &Space) {
    #[cfg(not(mobile))]
    let (quest, space) = {
        let Some(service) = app.try_state::<Arc<ReminderService>>() else {
            return;
        };
        let Ok(Some(context)) = service.notification_target(app, reminder, quest) else {
            return;
        };
        context
    };
    #[cfg(not(mobile))]
    let _ = scheduled_space;
    #[cfg(mobile)]
    let space = scheduled_space;
    let body = format!("{} · {}", quest.title, space.name);
    #[cfg(target_os = "linux")]
    show_linux(app, &reminder.id, &quest.id, &body);
    #[cfg(not(target_os = "linux"))]
    show_plugin(app, &reminder.id, &quest.id, &body);
}

/// Send a notification immediately, with foreground suppression.
/// When the app window is focused, emits a Tauri event for in-app handling instead.
pub fn show_now(app: &AppHandle, reminder_id: &str, quest_id: &str, body: &str) {
    if is_app_foreground(app) {
        let _ = app.emit(
            FOREGROUND_FIRE_EVENT,
            serde_json::json!({
                "questId": quest_id,
                "reminderId": reminder_id,
                "body": body,
            }),
        );
        return;
    }

    #[cfg(target_os = "linux")]
    show_linux(app, reminder_id, quest_id, body);

    #[cfg(not(target_os = "linux"))]
    show_plugin(app, reminder_id, quest_id, body);
}

/// Linux notification via notify-rust directly, to get action buttons and icon.
/// Runs in spawn_blocking to avoid zbus/tokio conflict.
#[cfg(target_os = "linux")]
fn show_linux(app: &AppHandle, reminder_id: &str, quest_id: &str, body: &str) {
    let app_clone = app.clone();
    let reminder_id_owned = reminder_id.to_string();
    let body_owned = body.to_string();
    #[allow(unused_variables)]
    let quest_id_owned = quest_id.to_string();

    #[cfg(feature = "devtools")]
    let app_for_record = app.clone();
    #[cfg(feature = "devtools")]
    let reminder_id_for_record = reminder_id.to_string();
    #[cfg(feature = "devtools")]
    let body_for_record = body.to_string();

    // std::thread::spawn (not tokio::task::spawn_blocking) so this can be called
    // from non-async contexts (reconciler runs on the main thread at startup).
    // A local single-threaded runtime is created inside the thread so that
    // notify-rust's zbus internals can call Handle::current() successfully.
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("notify-rust tokio rt");
        let _enter = rt.enter();

        let mut notif = notify_rust::Notification::new();
        notif
            .summary("Fini")
            .body(&body_owned)
            .icon("fini")
            .hint(notify_rust::Hint::DesktopEntry("Fini".to_string()))
            .hint(notify_rust::Hint::Urgency(notify_rust::Urgency::Critical))
            .action(ACTION_COMPLETE, "Complete")
            .action(ACTION_SNOOZE_30M, "Snooze 30m")
            .action(ACTION_SNOOZE_1D, "Snooze 1d");

        // KDE Plasma 6 ignores the sound-name DBus hint for third-party apps,
        // so play the system notification sound directly via paplay.
        for path in &[
            "/usr/share/sounds/ocean/stereo/button-pressed.oga",
            "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
        ] {
            if std::path::Path::new(path).exists() {
                let _ = std::process::Command::new("paplay").arg(path).spawn();
                break;
            }
        }

        match notif.show() {
            Ok(handle) => {
                #[cfg(feature = "devtools")]
                record_notification_event(
                    &app_for_record,
                    NotificationEvent {
                        phase: "delivered".to_string(),
                        delivery_path: "linux_notify_rust".to_string(),
                        reminder_id: reminder_id_for_record.clone(),
                        quest_id: quest_id_owned.clone(),
                        body: body_for_record.clone(),
                        due_at_utc: None,
                        scheduled_notification_id: None,
                    },
                );

                handle.wait_for_action(|action| {
                    #[cfg(feature = "devtools")]
                    record_notification_event(
                        &app_for_record,
                        NotificationEvent {
                            phase: "action".to_string(),
                            delivery_path: "linux_notify_rust".to_string(),
                            reminder_id: reminder_id_for_record.clone(),
                            quest_id: quest_id_owned.clone(),
                            body: body_for_record.clone(),
                            due_at_utc: None,
                            scheduled_notification_id: Some(action.to_string()),
                        },
                    );

                    receive_action(&app_clone, action, &reminder_id_owned);
                });
            }
            Err(e) => {
                eprintln!("[notification] Linux notify-rust failed for {reminder_id_owned}: {e}");
            }
        }
    });
}

/// Non-Linux desktop and mobile plugin path.
#[cfg(not(target_os = "linux"))]
fn show_plugin(app: &AppHandle, reminder_id: &str, quest_id: &str, body: &str) {
    let notif_id = notification_id_from_reminder(reminder_id);
    let builder = app
        .notification()
        .builder()
        .id(notif_id)
        .channel_id(CHANNEL_ID)
        .title("Fini")
        .body(body)
        .icon("fini");

    #[cfg(mobile)]
    let builder = builder
        .large_icon("ic_launcher")
        .icon_color("#0057B7")
        .action_type_id(ACTION_TYPE_REMINDER);

    let result = builder.show();

    match result {
        Ok(()) => {
            #[cfg(feature = "devtools")]
            record_notification_event(
                app,
                NotificationEvent {
                    phase: "delivered".to_string(),
                    delivery_path: "desktop_plugin_show".to_string(),
                    reminder_id: reminder_id.to_string(),
                    quest_id: quest_id.to_string(),
                    body: body.to_string(),
                    due_at_utc: None,
                    scheduled_notification_id: Some(notif_id.to_string()),
                },
            );
        }
        Err(e) => eprintln!("[notification] plugin show failed for {reminder_id}: {e}"),
    }

    // Only the devtools event record uses the quest id.
    #[cfg(not(feature = "devtools"))]
    let _ = quest_id;
}

/// Receive an action from Linux notify-rust or the notification plugin.
pub fn receive_action(app: &AppHandle, action_id: &str, reminder_id: &str) {
    match action_id {
        ACTION_COMPLETE => {
            // Find the quest for this reminder so we can complete it.
            let quest_id = reminder_quest_id(app, reminder_id);
            if let Some(qid) = quest_id {
                crate::commands::quest_commands::complete_quest(app, &qid);
            }
        }
        ACTION_SNOOZE_30M => snooze(app, reminder_id, 30),
        ACTION_SNOOZE_1D => snooze(app, reminder_id, 24 * 60),
        "tap" | "__closed" | "default" => {
            // Emit tap event so the frontend can navigate to Focus.
            let quest_id = reminder_quest_id(app, reminder_id).unwrap_or_default();
            let _ = app.emit(TAP_EVENT, serde_json::json!({ "questId": quest_id }));
        }
        _ => {}
    }
}

/// Read a reminder through its current live quest.
fn reminder_quest_id(app: &AppHandle, reminder_id: &str) -> Option<String> {
    let service = app.try_state::<Arc<ReminderService>>()?;
    let (_, quest, _) = service.notification_context(app, reminder_id).ok()??;
    Some(quest.id)
}

/// Write a device snooze and schedule its timer. Do not change the reminder row.
pub fn snooze(app: &AppHandle, reminder_id: &str, minutes: i64) {
    let Some(service) = app.try_state::<Arc<ReminderService>>() else {
        return;
    };
    let Ok(Some((reminder, quest, _))) = service.notification_context(app, reminder_id) else {
        return;
    };
    let Some(db) = app.try_state::<DbPool>() else {
        return;
    };
    let fire_at = chrono::Utc::now() + chrono::Duration::minutes(minutes);
    let row = InsertNotificationSnooze {
        reminder_id: reminder_id.to_string(),
        fire_at_utc: fire_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        created_at: utc_now(),
    };
    {
        let mut conn = db.connection();
        if let Err(e) = diesel::insert_into(notification_snoozes::table)
            .values(&row)
            .on_conflict(notification_snoozes::reminder_id)
            .do_update()
            .set((
                notification_snoozes::fire_at_utc.eq(&row.fire_at_utc),
                notification_snoozes::created_at.eq(&row.created_at),
            ))
            .execute(&mut *conn)
        {
            log::warn!("[notification] could not write snooze {reminder_id}: {e}");
            return;
        }
    }
    schedule_snooze(app, reminder, quest, row.fire_at_utc);
}

fn delete_snooze(app: &AppHandle, reminder_id: &str) {
    if let Some(db) = app.try_state::<DbPool>() {
        let mut conn = db.connection();
        let _ = diesel::delete(notification_snoozes::table.find(reminder_id)).execute(&mut *conn);
    }
}

pub(crate) fn schedule_snooze(app: &AppHandle, reminder: Reminder, quest: Quest, fire_at: String) {
    let Ok(at) = fire_at.parse::<chrono::DateTime<chrono::Utc>>() else {
        return;
    };
    let wait_ms = (at - chrono::Utc::now()).num_milliseconds().max(0) as u64;
    let reminder_id = reminder.id.clone();
    let quest_id = quest.id.clone();
    let app_clone = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
        tokio::task::block_in_place(|| show_snooze(&app_clone, &reminder, &quest, &fire_at));
    });
    if let Some(state) = app.try_state::<SchedulerState>() {
        state.schedule(reminder_id, quest_id, Some(handle));
    } else {
        handle.abort();
    }
}

fn show_snooze(app: &AppHandle, reminder: &Reminder, target: &Quest, fire_at: &str) {
    let Some(service) = app.try_state::<Arc<ReminderService>>() else {
        return;
    };
    let context = match service.notification_target(app, reminder, target) {
        Ok(context) => context,
        Err(error) => {
            log::warn!("[notification] could not read snooze target: {error}");
            return;
        }
    };
    // Delete only this snooze. A replacement has a different fire moment.
    let Some(db) = app.try_state::<DbPool>() else {
        return;
    };
    let removed = {
        let mut conn = db.connection();
        diesel::delete(
            notification_snoozes::table
                .filter(notification_snoozes::reminder_id.eq(&reminder.id))
                .filter(notification_snoozes::fire_at_utc.eq(fire_at)),
        )
        .execute(&mut *conn)
    };
    if let (Ok(1), Some((quest, space))) = (removed, context) {
        let body = format!("{} · {}", quest.title, space.name);
        show_now(app, &reminder.id, &quest.id, &body);
        if let Some(service) = app.try_state::<Arc<ReminderService>>() {
            if let Err(error) = service.schedule_next_reminder(app, reminder) {
                log::warn!("[notification] could not schedule next reminder: {error}");
            }
        }
    }
}

/// Read current quest data before scheduling snoozes at startup or resume.
pub fn schedule_snoozed_reminders(app: &AppHandle) {
    let Some(db) = app.try_state::<DbPool>() else {
        return;
    };
    let Some(service) = app.try_state::<Arc<ReminderService>>() else {
        return;
    };
    let snoozed = {
        let mut conn = db.connection();
        notification_snoozes::table
            .select(NotificationSnooze::as_select())
            .load::<NotificationSnooze>(&mut *conn)
    };
    let snoozed = match snoozed {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("[notification] could not read snoozes: {error}");
            return;
        }
    };
    for row in snoozed {
        cancel_timer(app, &row.reminder_id);
        let (reminder, quest, _) = match service.notification_context(app, &row.reminder_id) {
            Ok(Some(context)) => context,
            Ok(None) => {
                delete_snooze(app, &row.reminder_id);
                continue;
            }
            Err(error) => {
                // A missing row is not a temporary data-source failure.
                let exists = {
                    let mut conn = db.connection();
                    diesel::select(diesel::dsl::exists(
                        crate::schema::reminders::table.find(&row.reminder_id),
                    ))
                    .get_result::<bool>(&mut *conn)
                };
                if matches!(exists, Ok(false)) {
                    delete_snooze(app, &row.reminder_id);
                } else {
                    log::warn!("[notification] could not read snooze target: {error}");
                }
                continue;
            }
        };
        match row.fire_at_utc.parse::<chrono::DateTime<chrono::Utc>>() {
            Ok(at) if at <= chrono::Utc::now() => {
                show_snooze(app, &reminder, &quest, &row.fire_at_utc);
            }
            Ok(_) => schedule_snooze(app, reminder, quest, row.fire_at_utc),
            Err(_) => delete_snooze(app, &row.reminder_id),
        }
    }
}

/// Cancel a previously scheduled OS notification (mobile: cancels AlarmManager alarm).
pub fn cancel_reminder(app: &AppHandle, scheduled_notification_id: &str) {
    #[cfg(mobile)]
    {
        if let Ok(id) = scheduled_notification_id.parse::<i32>() {
            if let Err(e) = app.notification().cancel(vec![id]) {
                eprintln!("[notification] cancel failed for id {id}: {e}");
            }
        }
    }
    #[cfg(not(mobile))]
    let _ = (app, scheduled_notification_id);
}

/// Abort the in-process timer for a reminder (desktop only).
pub fn cancel_timer(app: &AppHandle, reminder_id: &str) {
    #[cfg(mobile)]
    cancel_reminder(app, &notification_id_from_reminder(reminder_id).to_string());
    let timer = app
        .try_state::<SchedulerState>()
        .and_then(|state| state.0.lock().unwrap().remove(reminder_id));
    if let Some((_, Some(handle))) = timer {
        handle.abort();
    }
}

/// Remove matching handles under the lock, then abort them outside it.
pub fn cancel_quest_timers(app: &AppHandle, quest_id: &str) -> Vec<String> {
    let Some(state) = app.try_state::<SchedulerState>() else {
        return Vec::new();
    };
    let timers = {
        let mut timers = state.0.lock().unwrap();
        let ids: Vec<String> = timers
            .iter()
            .filter(|(_, (id, _))| id == quest_id)
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter()
            .filter_map(|id| timers.remove(&id).map(|(_, handle)| (id, handle)))
            .collect::<Vec<_>>()
    };
    timers
        .into_iter()
        .map(|(id, handle)| {
            if let Some(handle) = handle {
                handle.abort();
            }
            #[cfg(mobile)]
            cancel_reminder(app, &notification_id_from_reminder(&id).to_string());
            id
        })
        .collect()
}

/// Cancel a snooze with the caller's connection, then abort its timer.
pub fn cancel_snooze(
    conn: &mut diesel::sqlite::SqliteConnection,
    app: &AppHandle,
    reminder_id: &str,
) {
    use diesel::prelude::*;
    let _ = diesel::delete(notification_snoozes::table.find(reminder_id)).execute(conn);
    cancel_timer(app, reminder_id);
}
