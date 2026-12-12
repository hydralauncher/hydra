//! `HYDRA_SCREENSHOTS_MOCK`'s local screenshots: three screenshots that
//! were never uploaded (Cyberpunk 2077's undecided one and a failed one, a
//! custom game's), with generated pictures, kept in memory. Drafts, the
//! upload (queued, uploading, then a retryable failure) and the deletion
//! change only this list, so the review panel can be checked without the
//! capture service or the account. Open one through the profile route:
//! `/profile/<id>?tab=screenshots&screenshot=mock-local-1`.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::App;
use hydra_core::screenshots::{Draft, LocalScreenshot};

static LIST: OnceLock<Mutex<Vec<LocalScreenshot>>> = OnceLock::new();

fn list() -> &'static Mutex<Vec<LocalScreenshot>> {
    LIST.get_or_init(|| Mutex::new(seed()))
}

/// A 1280x720 gradient (each one its own colors) as a PNG in the temp dir.
fn picture(name: &str, from: [u8; 3], to: [u8; 3]) -> String {
    let dir = std::env::temp_dir().join("hydra-screenshots-mock");
    let path = dir.join(format!("{name}.png"));
    if !path.exists() {
        let _ = std::fs::create_dir_all(&dir);
        let image = image::RgbImage::from_fn(1280, 720, |x, y| {
            let t = (x as f32 / 1280.0 + y as f32 / 720.0) / 2.0;
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
            image::Rgb([
                mix(from[0], to[0]),
                mix(from[1], to[1]),
                mix(from[2], to[2]),
            ])
        });
        if let Err(error) = image.save(&path) {
            log::error!("mock screenshot picture: {error}");
        }
    }
    path.to_string_lossy().into_owned()
}

fn seed() -> Vec<LocalScreenshot> {
    let now = crate::app::now_ms();
    let owner = super::viewer_id();
    let shot = |id: &str, shop: &str, object_id: &str, title: &str, state: &str, ago_min: i64| {
        LocalScreenshot {
            client_id: id.into(),
            owner_id: owner.clone(),
            shop: shop.into(),
            object_id: Some(object_id.into()),
            game_title: title.into(),
            captured_at: now - ago_min * 60_000,
            width: 1280,
            height: 720,
            state: state.into(),
            visibility: "PUBLIC".into(),
            ..Default::default()
        }
    };
    let mut first = shot(
        "mock-local-1",
        "steam",
        "1091500",
        "Cyberpunk 2077",
        "local",
        5,
    );
    first.path = picture("mock-local-1", [32, 18, 64], [230, 200, 40]);
    let mut failed = shot(
        "mock-local-2",
        "steam",
        "1091500",
        "Cyberpunk 2077",
        "failed",
        20,
    );
    failed.path = picture("mock-local-2", [10, 60, 80], [200, 60, 120]);
    failed.last_error = Some("network".into());
    failed.description = Some("A rooftop at dawn".into());
    let mut custom = shot(
        "mock-local-3",
        "custom",
        "mock-custom",
        "My Homebrew Game",
        "local",
        40,
    );
    custom.path = picture("mock-local-3", [20, 80, 40], [240, 240, 220]);
    vec![first, failed, custom]
}

/// Seeds the list now (UI thread: the seed reads the signed-in user), so
/// workers that read it first don't have to.
pub fn seed_now() {
    let _ = list();
}

pub fn get(client_id: &str) -> Option<LocalScreenshot> {
    list()
        .lock()
        .ok()?
        .iter()
        .find(|s| s.client_id == client_id)
        .cloned()
}

/// The game's local screenshots.
pub fn for_game(shop: &str, object_id: &str) -> Vec<LocalScreenshot> {
    list().lock().map_or_else(
        |_| Vec::new(),
        |l| {
            l.iter()
                .filter(|s| s.shop == shop && s.object_id.as_deref() == Some(object_id))
                .cloned()
                .collect()
        },
    )
}

fn all() -> Vec<LocalScreenshot> {
    list().lock().map(|l| l.clone()).unwrap_or_default()
}

/// Tells the screenshots hub the local list changed, as the capture service
/// does.
fn broadcast(cx: &mut App) {
    let list = all();
    super::hub(cx).update(cx, |h, cx| h.on_local_change(list, cx));
}

fn update(client_id: &str, f: impl FnOnce(&mut LocalScreenshot), cx: &mut App) {
    if let Ok(mut l) = list().lock()
        && let Some(s) = l.iter_mut().find(|s| s.client_id == client_id)
    {
        f(s);
    }
    broadcast(cx);
}

/// Saves a screenshot's draft.
pub fn apply_draft(client_id: &str, draft: &Draft, cx: &mut App) {
    update(
        client_id,
        |s| {
            hydra_core::screenshots::local::apply_draft(s, draft);
        },
        cx,
    );
}

/// How many of the game's local screenshot files there are (any thread).
pub fn count_files_for_game(shop: &str, object_id: &str) -> usize {
    list().lock().map_or(0, |l| {
        l.iter()
            .filter(|s| s.is_file_for_game(shop, object_id))
            .count()
    })
}

/// Deletes the game's local screenshots without the broadcast (any thread;
/// call `broadcast_now` on the UI thread afterwards).
pub fn delete_files_for_game(shop: &str, object_id: &str) -> usize {
    let Ok(mut l) = list().lock() else { return 0 };
    let before = l.len();
    l.retain(|s| !s.is_file_for_game(shop, object_id));
    before - l.len()
}

/// The capture service's broadcast, after `delete_files_for_game`.
pub fn broadcast_now(cx: &mut App) {
    broadcast(cx);
}

/// Deletes one local screenshot.
pub fn remove(client_id: &str, cx: &mut App) {
    if let Ok(mut l) = list().lock() {
        l.retain(|s| s.client_id != client_id);
    }
    broadcast(cx);
}

/// A mock upload: queued now, uploading after a moment, then a retryable
/// failure (nothing leaves the app). Returns the queued one.
pub fn upload(client_id: &str, cx: &mut App) -> Option<LocalScreenshot> {
    let queued = {
        let mut l = list().lock().ok()?;
        let s = l.iter_mut().find(|s| s.client_id == client_id)?;
        s.state = "queued".into();
        s.last_error = None;
        s.clone()
    };
    broadcast(cx);
    let id = client_id.to_string();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(1500))
            .await;
        let _ = cx.update(|cx| {
            update(
                &id,
                |s| {
                    s.state = "uploading".into();
                    s.upload_progress = Some(0.4);
                },
                cx,
            )
        });
        cx.background_executor()
            .timer(Duration::from_millis(2500))
            .await;
        let _ = cx.update(|cx| {
            update(
                &id,
                |s| {
                    s.state = "failed".into();
                    s.upload_progress = None;
                    s.last_error = Some("mock-upload".into());
                },
                cx,
            )
        });
    })
    .detach();
    Some(queued)
}

/// The profile's `?screenshot=mock-local-*`: the viewer on that local
/// screenshot, stepping through its game's local screenshots.
pub fn open(
    feed: gpui::Entity<super::Feed>,
    client_id: &str,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    let Some(s) = get(client_id) else { return };
    let (shop, object_id) = (s.shop.clone(), s.object_id.clone().unwrap_or_default());
    super::hub(cx).update(cx, |h, cx| {
        h.local_game(&shop, &object_id, cx);
    });
    let (list_shop, list_id) = (shop.clone(), object_id.clone());
    let items: std::rc::Rc<dyn Fn(&App) -> Vec<super::Entry>> = std::rc::Rc::new(move |cx| {
        super::hub(cx)
            .read(cx)
            .local_list(&list_shop, &list_id)
            .map(|(list, _)| list.iter().cloned().map(super::Entry::Local).collect())
            .unwrap_or_default()
    });
    super::open_viewer(
        super::NavList::entries(feed, items, (shop, object_id)),
        super::Entry::Local(s),
        window,
        cx,
    );
}
