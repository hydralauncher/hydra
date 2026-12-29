use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Context;
use gpui::App;

use super::{hud, layout::Layout, renderer::Readback, surface::Surface};

const TARGET: &str = "HYDRA_DEV_OVERLAY_TARGET";
const OPEN_AFTER_MS: &str = "HYDRA_DEV_OVERLAY_PANEL_MS";
/// A folder to write each level of the performance metrics to, as PNGs with
/// made-up figures, as a game of `METRICS_CANVAS` would get them.
const METRICS_DIR: &str = "HYDRA_DEV_OVERLAY_METRICS_DIR";
const METRICS_CANVAS: (u32, u32) = (1280, 800);
const METRICS_POLL: Duration = Duration::from_millis(20);
const METRICS_ATTEMPTS: usize = 100;
const BYTES_PER_PIXEL: usize = 4;

pub fn start(cx: &mut App) {
    if let Some(executable) = std::env::var_os(TARGET) {
        let executable = executable.to_string_lossy().into_owned();
        let _ = std::thread::Builder::new()
            .name("overlay-dev-launch".into())
            .spawn(move || launch(&executable));
    }
    if let Some(folder) = std::env::var_os(METRICS_DIR) {
        let folder = PathBuf::from(folder);
        cx.spawn(async move |cx| {
            for level in 1..=hud::LEVELS {
                let drawn = cx.update(|cx| -> anyhow::Result<Surface> {
                    let layout = Layout::new(METRICS_CANVAS, None, false, Some(level), 1.0, cx)
                        .context("the metrics have no layout")?;
                    let mut surface = Surface::build(layout, cx)?;
                    let info = hud::Info::sample(level);
                    surface.draw(Instant::now(), layout, None, Some(info), true, cx)?;
                    Ok(surface)
                });
                let mut surface = match drawn {
                    Ok(surface) => surface,
                    Err(error) => {
                        log::warn!("The overlay metrics level {level} was not drawn: {error}");
                        continue;
                    }
                };
                let path = folder.join(format!("metrics-{level}.png"));
                for _ in 0..METRICS_ATTEMPTS {
                    cx.background_executor().timer(METRICS_POLL).await;
                    match surface.capture(|frame| save(&path, &frame)) {
                        Ok(false) => {}
                        Ok(true) => break,
                        Err(error) => {
                            log::warn!("The overlay metrics level {level} was not read: {error}");
                            break;
                        }
                    }
                }
                cx.update(|cx| surface.close(cx));
            }
            log::info!("The overlay metrics were written to {}", folder.display());
        })
        .detach();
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

fn save(path: &Path, frame: &Readback<'_>) {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let mut pixels = vec![0u8; width * height * BYTES_PER_PIXEL];
    for row in 0..height {
        let source = &frame.pixels[row * frame.row_pitch..][..width * BYTES_PER_PIXEL];
        let target = &mut pixels[row * width * BYTES_PER_PIXEL..][..width * BYTES_PER_PIXEL];
        let (source, _) = source.as_chunks::<BYTES_PER_PIXEL>();
        let (target, _) = target.as_chunks_mut::<BYTES_PER_PIXEL>();
        hydra_anim::unpremultiply_rgba8(source, target, frame.bgra_order);
    }
    let saved = image::RgbaImage::from_raw(frame.width, frame.height, pixels)
        .context("the frame has no pixels")
        .and_then(|image| Ok(image.save(path)?));
    if let Err(error) = saved {
        log::warn!("{} was not written: {error}", path.display());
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
