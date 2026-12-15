use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;

use crate::models::{Setting, UpsertSettingInput};
use crate::schema::settings;
use crate::utils::text::{bool_to_str, parse_bool};
#[cfg(all(feature = "ui-plane", target_os = "linux"))]
use gtk::prelude::GtkSettingsExt;
#[cfg(all(feature = "ui-plane", target_os = "linux"))]
use tauri::Emitter;
#[cfg(feature = "ui-plane")]
use tauri::{AppHandle, Manager, Theme};

const THEME_KEY: &str = "theme";
const AUTO_UPDATE_ENABLED_KEY: &str = "automatic_updates_enabled";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

pub(crate) fn upsert_setting(
    conn: &mut SqliteConnection,
    key: &str,
    value: &str,
) -> Result<(), String> {
    diesel::insert_into(settings::table)
        .values(UpsertSettingInput {
            key: key.to_string(),
            value: value.to_string(),
        })
        .on_conflict(settings::key)
        .do_update()
        .set(settings::value.eq(value))
        .execute(conn)
        .map_err(|e| e.to_string())?;

    Ok(())
}

pub(crate) fn load_setting(
    conn: &mut SqliteConnection,
    key: &str,
) -> Result<Option<String>, String> {
    settings::table
        .filter(settings::key.eq(key))
        .select(Setting::as_select())
        .first::<Setting>(conn)
        .optional()
        .map(|setting| setting.map(|setting| setting.value))
        .map_err(|e| e.to_string())
}

pub fn theme_mode(conn: &mut SqliteConnection) -> Result<ThemeMode, String> {
    let value = match load_setting(conn, THEME_KEY)? {
        Some(value) => value,
        None => {
            upsert_setting(conn, THEME_KEY, ThemeMode::System.as_str())?;
            ThemeMode::System.as_str().to_string()
        }
    };

    Ok(ThemeMode::parse(&value).unwrap_or(ThemeMode::System))
}

pub fn set_theme_mode(conn: &mut SqliteConnection, mode: ThemeMode) -> Result<ThemeMode, String> {
    upsert_setting(conn, THEME_KEY, mode.as_str())?;
    Ok(mode)
}

fn parse_bool_setting(value: &str, default: bool) -> bool {
    parse_bool(value).unwrap_or(default)
}

pub fn automatic_updates_enabled(conn: &mut SqliteConnection) -> Result<bool, String> {
    let value = match load_setting(conn, AUTO_UPDATE_ENABLED_KEY)? {
        Some(value) => value,
        None => {
            upsert_setting(conn, AUTO_UPDATE_ENABLED_KEY, bool_to_str(true))?;
            bool_to_str(true).to_string()
        }
    };

    Ok(parse_bool_setting(&value, true))
}

pub fn set_automatic_updates_enabled(
    conn: &mut SqliteConnection,
    enabled: bool,
) -> Result<bool, String> {
    upsert_setting(conn, AUTO_UPDATE_ENABLED_KEY, bool_to_str(enabled))?;
    Ok(enabled)
}

#[cfg(feature = "ui-plane")]
fn native_theme(theme_hint: &str) -> Option<Theme> {
    match theme_hint {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

#[cfg(all(feature = "ui-plane", target_os = "linux"))]
fn prefer_dark_theme(theme_hint: &str) -> bool {
    theme_hint == "dark"
}

#[cfg(all(feature = "ui-plane", target_os = "linux"))]
fn apply_gtk_theme(theme_hint: &str) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(prefer_dark_theme(theme_hint));
    }
}

#[cfg(all(feature = "ui-plane", not(target_os = "linux")))]
fn apply_gtk_theme(_theme_hint: &str) {}

#[cfg(feature = "ui-plane")]
pub fn apply_native_theme(app: &AppHandle, theme_hint: &str) {
    if let Err(error) = app.state::<NativeTheme>().apply(app, theme_hint, None) {
        log::warn!("[theme] cannot apply native theme: {error}");
    }
}

#[cfg(feature = "ui-plane")]
#[derive(Default)]
pub struct NativeTheme {
    revision: std::sync::atomic::AtomicU64,
}

#[cfg(feature = "ui-plane")]
impl NativeTheme {
    fn apply(
        &self,
        app: &AppHandle,
        theme: &str,
        complete: Option<tokio::sync::oneshot::Sender<()>>,
    ) -> Result<(), String> {
        let revision = self
            .revision
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let runner = app.clone();
        let app = app.clone();
        let theme = theme.to_string();
        runner
            .run_on_main_thread(move || {
                if app
                    .state::<NativeTheme>()
                    .revision
                    .load(std::sync::atomic::Ordering::SeqCst)
                    == revision
                {
                    app.set_theme(native_theme(&theme));
                    apply_gtk_theme(&theme);
                }
                if let Some(complete) = complete {
                    let _ = complete.send(());
                }
            })
            .map_err(|error| error.to_string())
    }

    pub async fn sync(&self, app: &AppHandle, theme: &str) -> Result<(), String> {
        let (complete, applied) = tokio::sync::oneshot::channel();
        self.apply(app, theme, Some(complete))?;
        applied.await.map_err(|error| error.to_string())
    }
    #[cfg(target_os = "linux")]
    fn publish_system(&self, app: &AppHandle, value: zvariant::OwnedValue) {
        let theme = match u32::try_from(value).ok() {
            Some(1) => ThemeMode::Dark,
            Some(2) => ThemeMode::Light,
            _ => ThemeMode::System,
        };
        let _ = app.emit("theme://system", theme.as_str());
    }

    #[cfg(target_os = "linux")]
    pub async fn watch_system(app: AppHandle) {
        use futures_util::StreamExt;

        let result = async {
            let connection = zbus::Connection::session().await?;
            let proxy = zbus::Proxy::new(
                &connection,
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Settings",
            )
            .await?;
            let mut events = proxy.receive_signal("SettingChanged").await?;
            let value: zvariant::OwnedValue = proxy
                .call("ReadOne", &("org.freedesktop.appearance", "color-scheme"))
                .await?;
            app.state::<NativeTheme>().publish_system(&app, value);
            while let Some(event) = events.next().await {
                let Ok((namespace, key, value)) =
                    event
                        .body()
                        .deserialize::<(String, String, zvariant::OwnedValue)>()
                else {
                    continue;
                };
                if namespace == "org.freedesktop.appearance" && key == "color-scheme" {
                    app.state::<NativeTheme>().publish_system(&app, value);
                }
            }
            Ok::<(), zbus::Error>(())
        }
        .await;
        if let Err(error) = result {
            log::warn!("[theme] cannot receive system theme: {error}");
        }
    }
}

pub fn theme_hint(conn: &mut SqliteConnection) -> String {
    theme_mode(conn)
        .unwrap_or(ThemeMode::System)
        .as_str()
        .to_string()
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "ui-plane")]
    use super::native_theme;
    #[cfg(all(feature = "ui-plane", target_os = "linux"))]
    use super::prefer_dark_theme;
    use super::ThemeMode;

    #[test]
    fn parses_theme_modes() {
        assert_eq!(ThemeMode::parse("system"), Some(ThemeMode::System));
        assert_eq!(ThemeMode::parse("light"), Some(ThemeMode::Light));
        assert_eq!(ThemeMode::parse("dark"), Some(ThemeMode::Dark));
        assert_eq!(ThemeMode::parse("wat"), None);
    }

    #[test]
    fn parses_bool_settings_with_safe_default() {
        use super::parse_bool_setting;

        for value in ["true", "1", " yes ", "ON"] {
            assert!(parse_bool_setting(value, false));
        }

        for value in ["false", "0", " no ", "OFF"] {
            assert!(!parse_bool_setting(value, true));
        }

        assert!(parse_bool_setting("unexpected", true));
        assert!(!parse_bool_setting("unexpected", false));
    }

    #[cfg(feature = "ui-plane")]
    #[test]
    fn maps_theme_hints_to_native_theme() {
        assert_eq!(native_theme("system"), None);
        assert_eq!(native_theme("light"), Some(tauri::Theme::Light));
        assert_eq!(native_theme("dark"), Some(tauri::Theme::Dark));
    }

    #[cfg(all(feature = "ui-plane", target_os = "linux"))]
    #[test]
    fn maps_theme_hints_to_gtk_preference() {
        assert!(!prefer_dark_theme("system"));
        assert!(!prefer_dark_theme("light"));
        assert!(prefer_dark_theme("dark"));
    }
}
