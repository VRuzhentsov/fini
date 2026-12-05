use std::sync::Arc;

use tauri::AppHandle;

use crate::repositories::{QuestRepository, ReminderRepository, SpaceDocDataSource};
use crate::services::db::DbPool;
use crate::services::reminder::ReminderService;

/// Start the system-resume listener with the same repositories as the app.
pub fn start(
    app: &AppHandle,
    pool: DbPool,
    quests: Arc<QuestRepository>,
    reminders: Arc<ReminderRepository>,
    docs: Arc<dyn SpaceDocDataSource>,
    service: Arc<ReminderService>,
) {
    #[cfg(target_os = "linux")]
    {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) =
                receive_sleep_events(app, pool, quests, reminders, docs, service).await
            {
                log::warn!("[resume] could not receive system sleep events: {error}");
            }
        });
    }
    // Other desktop systems use timers and startup scheduling. Android uses
    // AlarmManager and does not need a process-wide system-resume listener.
    #[cfg(not(target_os = "linux"))]
    let _ = (app, pool, quests, reminders, docs, service);
}

#[cfg(target_os = "linux")]
async fn receive_sleep_events(
    app: AppHandle,
    pool: DbPool,
    quests: Arc<QuestRepository>,
    reminders: Arc<ReminderRepository>,
    docs: Arc<dyn SpaceDocDataSource>,
    service: Arc<ReminderService>,
) -> Result<(), zbus::Error> {
    use futures_util::StreamExt;

    let connection = zbus::Connection::system().await?;
    let proxy = zbus::Proxy::new(
        &connection,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let mut events = proxy.receive_signal("PrepareForSleep").await?;
    while let Some(event) = events.next().await {
        let is_sleeping = event
            .body()
            .deserialize::<(bool,)>()
            .map(|(sleeping,)| sleeping)
            .unwrap_or(true);
        if !is_sleeping {
            tokio::task::block_in_place(|| {
                crate::services::reconciler::start(
                    &app,
                    &pool,
                    &quests,
                    &reminders,
                    docs.as_ref(),
                    &service,
                );
            });
        }
    }
    Ok(())
}
