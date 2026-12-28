//! OS notifications and the local notifications the Notifications page
//! lists.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hydra_db::keys;
use serde_json::{Value, json};

/// The app user model id: toasts are grouped under the installed app. The
/// Electron app's id, so the toasts keep the user's notification settings.
#[cfg(windows)]
const APP_USER_MODEL_ID: &str = "gg.hydralauncher.hydra";

/// Registers the toasts' app id with Windows: its name and icon under
/// `HKCU\Software\Classes\AppUserModelId`. Otherwise only the Electron app's
/// Start menu shortcut carries it, and toasts stop once that app is gone.
/// Installed builds only, like the `hydralauncher://` handler.
pub fn register_identity() {
    #[cfg(windows)]
    {
        if !super::deeplink::installed() {
            return;
        }
        if let Err(error) = write_identity() {
            log::warn!("Couldn't register the notifications' app id: {error}");
        }
    }
}

#[cfg(windows)]
fn write_identity() -> std::io::Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let dir = hydra_db::paths::native_user_data()
        .ok_or_else(|| std::io::Error::other("no data folder"))?;
    std::fs::create_dir_all(&dir)?;
    // in the data folder: Windows reads the icon whenever it shows a toast
    let icon = dir.join("notification-icon.png");
    if std::fs::read(&icon).ok().as_deref() != Some(APP_ICON) {
        std::fs::write(&icon, APP_ICON)?;
    }
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(format!(
        "Software\\Classes\\AppUserModelId\\{APP_USER_MODEL_ID}"
    ))?;
    key.set_value("DisplayName", &"Hydra")?;
    key.set_value("IconUri", &icon.to_string_lossy().into_owned())?;
    Ok(())
}

const ICON_SIZE: u32 = 256;

static TRAY_ICON: &[u8] = include_bytes!("../../../../resources/tray-icon.png");

/// <temp>/hydra-native-notifications, emptied once per run. Not the Electron
/// app's hydra-notifications: both apps may run side by side.
fn icon_directory() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join("hydra-native-notifications");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
}

fn hash(text: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// A PNG at most 256px on its longest side, never upscaled.
fn transcode(bytes: &[u8], name: &str) -> Option<PathBuf> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > ICON_SIZE || image.height() > ICON_SIZE {
        image.resize(ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Lanczos3)
    } else {
        image
    };
    let path = icon_directory().join(format!("icon-{}.png", hash(name)));
    image
        .save_with_format(&path, image::ImageFormat::Png)
        .ok()?;
    Some(path)
}

/// Remote icons are fetched, `local:` ones read from disk.
/// Blocking, so call it off the UI thread.
pub(crate) fn icon_for(url: &str) -> Option<PathBuf> {
    if let Some(local) = url.strip_prefix("local:") {
        let bytes = std::fs::read(local).ok()?;
        return transcode(&bytes, url);
    }
    if !url.starts_with("http") {
        return None;
    }
    let bytes = reqwest::blocking::get(url)
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    transcode(&bytes, url)
}

pub(crate) fn tray_icon() -> Option<PathBuf> {
    let path = icon_directory().join("tray-icon.png");
    if !path.exists() {
        std::fs::write(&path, TRAY_ICON).ok()?;
    }
    Some(path)
}

fn show(title: &str, body: &str, icon: Option<&Path>) {
    show_toast(title, body, icon, false, None);
}

/// A test run's system notifications are logged, not shown: a Windows
/// toast lands on the user's screen however hidden the test window is.
fn blocked_in_test(title: &str, body: &str) -> bool {
    if hydra_core::test_mode::block("system notifications") {
        log::info!("test mode: notification \"{title}\": {body}");
        return true;
    }
    false
}

/// A toast; `silent` drops the system sound, `progress` adds Windows'
/// progress bar (value 0..1 and the text shown instead of the percentage).
fn show_toast(
    title: &str,
    body: &str,
    icon: Option<&Path>,
    silent: bool,
    progress: Option<(f32, String)>,
) {
    if blocked_in_test(title, body) {
        return;
    }
    #[cfg(windows)]
    {
        use tauri_winrt_notification::{IconCrop, Progress, Toast};
        let mut toast = Toast::new(APP_USER_MODEL_ID).title(title).text1(body);
        if let Some(icon) = icon {
            toast = toast.icon(icon, IconCrop::Square, "");
        }
        if silent {
            toast = toast.sound(None);
        }
        if let Some((value, value_string)) = progress {
            toast = toast.progress(&Progress {
                tag: format!("achievement-{}", fastrand_byte()),
                title: String::new(),
                status: String::new(),
                value,
                value_string,
            });
        }
        if let Err(error) = toast.show() {
            log::error!("Failed to show notification: {error:?}");
        }
    }
    #[cfg(not(windows))]
    {
        // libnotify has no progress bar
        let _ = progress;
        let mut notification = notify_rust::Notification::new();
        notification.appname("Hydra").summary(title).body(body);
        // the notifications name the desktop entry, so the desktop groups
        // them under the app
        #[cfg(target_os = "linux")]
        notification.hint(notify_rust::Hint::DesktopEntry(
            super::taskbar_identity::APP_ID.into(),
        ));
        if let Some(icon) = icon.and_then(Path::to_str) {
            notification.image_path(icon);
        }
        // hints are libnotify's (macOS has none)
        #[cfg(target_os = "linux")]
        if silent {
            notification.hint(notify_rust::Hint::SuppressSound(true));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = silent;
        if let Err(error) = notification.show() {
            log::error!("Failed to show notification: {error}");
        }
    }
}

/// A silent clickable notification with a picture (else the tray icon),
/// the picture fetched off the UI thread (the chat notifications).
pub fn show_clickable_async(
    title: String,
    body: String,
    picture: Option<String>,
    on_click: impl Fn() + Send + Sync + 'static,
) {
    std::thread::spawn(move || {
        let icon = picture.as_deref().and_then(icon_for).or_else(tray_icon);
        show_clickable(&title, &body, icon.as_deref(), true, on_click);
    });
}

/// A silent notification with the app icon (the screenshot capture and
/// upload notifications).
pub fn show_silent(title: String, body: String) {
    std::thread::spawn(move || {
        if blocked_in_test(&title, &body) {
            return;
        }
        let icon = tray_icon();
        #[cfg(windows)]
        {
            use tauri_winrt_notification::{IconCrop, Toast};
            let mut toast = Toast::new(APP_USER_MODEL_ID)
                .title(&title)
                .text1(&body)
                .sound(None);
            if let Some(icon) = icon.as_deref() {
                toast = toast.icon(icon, IconCrop::Square, "");
            }
            if let Err(error) = toast.show() {
                log::error!("Failed to show notification: {error:?}");
            }
        }
        #[cfg(not(windows))]
        {
            let mut notification = notify_rust::Notification::new();
            notification.appname("Hydra").summary(&title).body(&body);
            // hints are libnotify's (macOS has none)
            #[cfg(target_os = "linux")]
            notification.hint(notify_rust::Hint::SuppressSound(true));
            if let Some(icon) = icon.as_deref().and_then(Path::to_str) {
                notification.image_path(icon);
            }
            if let Err(error) = notification.show() {
                log::error!("Failed to show notification: {error}");
            }
        }
    });
}

/// A notification that runs `on_click` when activated (chat messages).
/// `silent`: no system sound (chat plays its own). The callback runs on a
/// notification thread; hand work to the UI thread from it.
pub fn show_clickable(
    title: &str,
    body: &str,
    icon: Option<&Path>,
    silent: bool,
    on_click: impl Fn() + Send + Sync + 'static,
) {
    if blocked_in_test(title, body) {
        return;
    }
    #[cfg(windows)]
    {
        use tauri_winrt_notification::{IconCrop, Toast};
        let mut toast = Toast::new(APP_USER_MODEL_ID).title(title).text1(body);
        if let Some(icon) = icon {
            toast = toast.icon(icon, IconCrop::Square, "");
        }
        if silent {
            toast = toast.sound(None);
        }
        toast = toast.on_activated(move |_| {
            on_click();
            Ok(())
        });
        if let Err(error) = toast.show() {
            log::error!("Failed to show notification: {error:?}");
        }
    }
    #[cfg(not(windows))]
    {
        let mut notification = notify_rust::Notification::new();
        notification
            .appname("Hydra")
            .summary(title)
            .body(body)
            .action("default", "default");
        if let Some(icon) = icon.and_then(Path::to_str) {
            notification.image_path(icon);
        }
        let _ = silent;
        match notification.show() {
            #[cfg(all(unix, not(target_os = "macos")))]
            Ok(handle) => {
                std::thread::spawn(move || {
                    handle.wait_for_action(|action| {
                        if action == "default" {
                            on_click();
                        }
                    })
                });
            }
            #[cfg(not(all(unix, not(target_os = "macos"))))]
            Ok(_) => {
                let _ = on_click;
            }
            Err(error) => log::error!("Failed to show notification: {error}"),
        }
    }
}

static APP_ICON: &[u8] = include_bytes!("../../../../resources/icon.png");

/// resources/icon.png, the achievement toasts' fallback icon.
fn app_icon() -> Option<PathBuf> {
    let path = icon_directory().join("icon.png");
    if !path.exists() {
        std::fs::write(&path, APP_ICON).ok()?;
    }
    Some(path)
}

/// An achievement unlock: silent (the app plays its own sound), with the
/// game's progress bar. Several unlocks show the game's icon.
pub fn achievement_unlocked(
    titles: Vec<(String, String)>,
    unlocked_count: usize,
    total_count: usize,
    game_title: String,
    game_icon: Option<String>,
) {
    let Some(first) = titles.first().cloned() else {
        return;
    };
    let (title, body, icon_url) = if titles.len() > 1 {
        (
            crate::app::tr_with_string(
                "achievement.achievements_unlocked_for_game",
                &[
                    ("gameTitle", game_title.into()),
                    ("achievementCount", (titles.len() as i64).into()),
                ],
            ),
            titles
                .iter()
                .map(|(t, _)| t.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            game_icon,
        )
    } else {
        (
            crate::app::tr_string("achievement.achievement_unlocked"),
            first.0,
            Some(first.1),
        )
    };
    let progress = (
        if total_count > 0 {
            unlocked_count as f32 / total_count as f32
        } else {
            0.0
        },
        crate::app::tr_with_string(
            "achievement.achievement_progress",
            &[
                ("unlockedCount", (unlocked_count as i64).into()),
                ("totalCount", (total_count as i64).into()),
            ],
        ),
    );
    std::thread::spawn(move || {
        let icon = icon_url
            .as_deref()
            .filter(|u| !u.is_empty())
            .and_then(icon_for)
            .or_else(app_icon);
        show_toast(&title, &body, icon.as_deref(), true, Some(progress));
    });
}

/// Unlocks across several games: silent, with the app icon.
pub fn achievements_combined(achievement_count: usize, game_count: usize) {
    let title = crate::app::tr_string("achievement.achievement_unlocked");
    let body = crate::app::tr_with_string(
        "achievement.new_achievements_unlocked",
        &[
            ("gameCount", (game_count as i64).into()),
            ("achievementCount", (achievement_count as i64).into()),
        ],
    );
    std::thread::spawn(move || {
        let icon = app_icon();
        show_toast(&title, &body, icon.as_deref(), true, None);
    });
}

/// Shows an OS notification from a worker thread (the icon is downloaded first).
fn show_async(title: String, body: String, icon_url: Option<String>, tray: bool) {
    std::thread::spawn(move || {
        // a picture that fails to load falls back to the tray icon
        let icon = if tray {
            tray_icon()
        } else {
            icon_url.as_deref().and_then(icon_for).or_else(tray_icon)
        };
        show(&title, &body, icon.as_deref());
    });
}

/// A friend request: the sender's picture, else the tray icon.
pub fn new_friend_request(display_name: &str, picture: Option<String>) {
    let title = crate::app::tr_string("notifications.new_friend_request_title");
    let body = crate::app::tr_with_string(
        "notifications.new_friend_request_description",
        &[("displayName", display_name.to_string().into())],
    );
    let tray = picture.is_none();
    show_async(title, body, picture, tray);
}

/// A friend started playing: their picture, else the tray icon.
pub fn friend_started_playing(
    display_name: &str,
    picture: Option<String>,
    game_title: Option<String>,
) {
    let title = crate::app::tr_with_string(
        "notifications.friend_started_playing_game",
        &[("displayName", display_name.to_string().into())],
    );
    let tray = picture.is_none();
    show_async(title, game_title.unwrap_or_default(), picture, tray);
}

/// A local notification for the Notifications page.
pub fn create_local(
    kind: &str,
    title: &str,
    description: &str,
    picture_url: Option<&str>,
    url: Option<&str>,
) {
    let db = crate::app::db();
    let id: String = (0..8).map(|_| format!("{:02x}", fastrand_byte())).collect();
    let created_at = hydra_core::library_actions::now_iso();
    let notification = json!({
        "id": id,
        "type": kind,
        "title": title,
        "description": description,
        "pictureUrl": picture_url,
        "url": url,
        "isRead": false,
        "createdAt": created_at,
    });
    if let Err(error) = db.put_in(keys::LOCAL_NOTIFICATIONS, &id, &notification) {
        log::error!("Failed to create local notification: {error}");
        return;
    }
    // the Notifications page follows
    crate::services::notifications::on_local_changed();
}

/// A random byte without a dependency: the clock mixed through a hasher.
fn fastrand_byte() -> u8 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    (hasher.finish() & 0xff) as u8
}

fn game(game_id: &str) -> Option<Value> {
    crate::app::db().get_in::<Value>(keys::GAMES, game_id)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A download finished: the OS notification (when enabled) and the local one.
pub fn download_complete(game_id: &str) {
    let Some(game) = game(game_id) else { return };
    let title = crate::app::tr_string("notifications.download_complete");
    let body = crate::app::tr_with_string(
        "notifications.game_ready_to_install",
        &[("title", text(&game, "title").into())],
    );
    let icon = Some(text(&game, "iconUrl")).filter(|u| !u.is_empty());
    if crate::app::preference("downloadNotificationsEnabled") {
        show_async(title.clone(), body.clone(), icon.clone(), false);
    }
    let url = format!("/game/{}/{}", text(&game, "shop"), text(&game, "objectId"));
    create_local(
        "DOWNLOAD_COMPLETE",
        &title,
        &body,
        icon.as_deref(),
        Some(&url),
    );
}

/// An extraction failed: the list keeps it for who missed the message.
pub fn extraction_failed(game_id: &str, title: &str, reason: &str) {
    create_about_game("EXTRACTION_FAILED", game_id, title, reason);
}

/// An installer closed and Hydra doesn't know what it installed.
pub fn executable_not_found(game_id: &str) {
    create_about_game(
        "EXECUTABLE_NOT_FOUND",
        game_id,
        &crate::app::tr_string("downloads.installed_game_not_found_title"),
        &crate::app::tr_string("downloads.installed_game_not_found_description"),
    );
}

/// A list entry with the game's icon that opens its page.
fn create_about_game(kind: &str, game_id: &str, title: &str, body: &str) {
    let Some(game) = game(game_id) else { return };
    let icon = Some(text(&game, "iconUrl")).filter(|u| !u.is_empty());
    let url = format!("/game/{}/{}", text(&game, "shop"), text(&game, "objectId"));
    // the list names the game only here
    let body = match text(&game, "title") {
        name if name.is_empty() => body.to_string(),
        name => format!("{name}: {body}"),
    };
    create_local(kind, title, &body, icon.as_deref(), Some(&url));
}

/// A download halted for lack of disk space (the system notification when
/// enabled).
pub fn download_halted(game_id: &str) {
    if let Some(game) = game(game_id) {
        let url = format!("/game/{}/{}", text(&game, "shop"), text(&game, "objectId"));
        create_local(
            "DOWNLOAD_HALTED",
            &crate::app::tr_string("notifications.download_halted"),
            &crate::app::tr_with_string(
                "notifications.download_halted_no_disk_space",
                &[("title", text(&game, "title").into())],
            ),
            Some(text(&game, "iconUrl"))
                .filter(|u| !u.is_empty())
                .as_deref(),
            Some(&url),
        );
    }
    if !crate::app::preference("downloadNotificationsEnabled") {
        return;
    }
    let Some(game) = game(game_id) else { return };
    let title = crate::app::tr_string("notifications.download_halted");
    let body = crate::app::tr_with_string(
        "notifications.download_halted_no_disk_space",
        &[("title", text(&game, "title").into())],
    );
    let icon = Some(text(&game, "iconUrl")).filter(|u| !u.is_empty());
    show_async(title, body, icon, false);
}

/// An extraction finished: always shown, with the tray icon.
pub fn extraction_complete(game_id: &str) {
    let Some(game) = game(game_id) else { return };
    let title = crate::app::tr_string("notifications.extraction_complete");
    let body = crate::app::tr_with_string(
        "notifications.game_extracted",
        &[("title", text(&game, "title").into())],
    );
    show_async(title.clone(), body.clone(), None, true);
    let icon = Some(text(&game, "iconUrl")).filter(|u| !u.is_empty());
    let url = format!("/game/{}/{}", text(&game, "shop"), text(&game, "objectId"));
    create_local(
        "EXTRACTION_COMPLETE",
        &title,
        &body,
        icon.as_deref(),
        Some(&url),
    );
}

pub fn system(
    title: String,
    body: String,
    picture: Option<String>,
    on_click: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
) {
    show_clickable_async(title, body, picture, move || {
        if let Some(click) = &on_click {
            click();
        }
    });
}
