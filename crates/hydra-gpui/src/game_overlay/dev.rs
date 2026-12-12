use std::time::Duration;

use gpui::App;

const TARGET: &str = "HYDRA_DEV_OVERLAY_TARGET";
const OPEN_AFTER_MS: &str = "HYDRA_DEV_OVERLAY_PANEL_MS";

pub fn start(cx: &mut App) {
    if let Some(executable) = std::env::var_os(TARGET) {
        let executable = executable.to_string_lossy().into_owned();
        let _ = std::thread::Builder::new()
            .name("overlay-dev-launch".into())
            .spawn(move || launch(&executable));
    }
    let open_after = std::env::var(OPEN_AFTER_MS)
        .ok()
        .and_then(|value| value.parse::<u64>().ok());
    if let Some(milliseconds) = open_after {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(milliseconds))
                .await;
            cx.update(super::toggle_in_app);
        })
        .detach();
    }
}

fn launch(executable: &str) {
    let folder = std::env::temp_dir().join(format!("hydra-overlay-dev-{}", std::process::id()));
    let db = match hydra_db::Db::open(&folder) {
        Ok(db) => db,
        Err(error) => {
            log::warn!("The overlay dev launch has no database: {error}");
            return;
        }
    };
    match hydra_launch::launch_game(&db, "probe", "1", executable, None) {
        Ok(result) => log::info!("The overlay dev launch started {executable}: {result:?}"),
        Err(error) => log::warn!("The overlay dev launch failed: {error}"),
    }
}
