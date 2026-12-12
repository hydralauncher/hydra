use gpui::{App, Entity, Render, Window, WindowHandle, WindowOptions};

#[cfg(windows)]
mod windows_impl;

#[cfg(windows)]
pub(crate) use windows_impl::initialize;

/// The windows' XDG app id (Wayland app_id, X11 WM_CLASS): the name of the
/// desktop file Hydra's packages install, without `.desktop`. KWin finds a
/// window's icon by that name alone (the Electron app's is `hydralauncher`).
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const APP_ID: &str = "hydra-neo";

pub(crate) fn open_window<V: Render + 'static>(
    cx: &mut App,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> anyhow::Result<WindowHandle<V>> {
    #[cfg(windows)]
    let taskbar_window = !matches!(options.kind, gpui::WindowKind::PopUp);

    cx.open_window(options, move |window, cx| {
        #[cfg(windows)]
        if taskbar_window {
            windows_impl::configure(window);
        }

        build(window, cx)
    })
}
