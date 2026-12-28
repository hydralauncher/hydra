//! A wry webview in a window of its own, for web pages: hidden ones (the
//! hoster page, the Steam store/community reads) and shown ones (the Steam
//! sign-in).
//!
//! - Windows: a GPUI window with WebView2 as its child (transparent, since
//!   GPUI's composition layer sits above child windows). A hidden one is a
//!   PopUp window (off the taskbar) placed off screen, so the page renders
//!   and runs like a shown window without ever appearing.
//! - Linux: a GTK window around WebKitGTK; a hidden one is a
//!   gtk::OffscreenWindow. GTK is pumped from a GPUI task while any host is
//!   open.
//!
//! Each host can have its own persistent profile (a `persist:<name>`
//! profile lives under `<userData>/Partitions/<name>`).

use std::path::PathBuf;

use gpui::App;

/// What the window looks like.
pub struct Spec {
    pub title: String,
    /// The content size, in logical pixels.
    pub size: (f64, f64),
    pub hidden: bool,
    /// A borderless popup the owner places over its own window (Windows):
    /// off the taskbar, unfocused at first, made off screen.
    pub overlay: bool,
    /// The profile folder (cookies and storage survive restarts).
    pub profile: Option<PathBuf>,
    /// Its screen's name in analytics (a window the user sees).
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub screen: Option<&'static str>,
    /// Which page it is, in analytics when the webview can't be built.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub surface: &'static str,
    /// The user closed a shown window (the host is gone with it).
    pub on_closed: Option<Box<dyn FnOnce(&mut App)>>,
}

/// Configures the webview before it is built (handlers, user agent, URL).
pub type Configure = Box<dyn for<'a> FnOnce(wry::WebViewBuilder<'a>) -> wry::WebViewBuilder<'a>>;

/// An open webview and its window.
pub struct Host {
    pub webview: std::rc::Rc<wry::WebView>,
    _context: wry::WebContext,
    #[cfg(not(target_os = "linux"))]
    window: gpui::AnyWindowHandle,
    #[cfg(target_os = "linux")]
    window: gtk::Window,
}

impl Host {
    /// Close: the webview first, then its window.
    pub fn close(self, cx: &mut App) {
        let Host {
            webview, window, ..
        } = self;
        drop(webview);
        #[cfg(not(target_os = "linux"))]
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        });
        #[cfg(target_os = "linux")]
        {
            let _ = cx;
            use gtk::prelude::*;
            // SAFETY: the window is ours and nothing else holds it.
            unsafe { window.destroy() };
            linux::released();
        }
    }

    /// Bring a shown host forward.
    pub fn present(&self, cx: &mut App) {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self.window.update(cx, |_, window, _| window.activate());
        }
        #[cfg(target_os = "linux")]
        {
            let _ = cx;
            gtk::prelude::GtkWindowExt::present(&self.window);
        }
    }

    /// The window's native handle (an overlay's owner positions it).
    #[cfg(windows)]
    pub fn hwnd(&self, cx: &mut App) -> Option<isize> {
        self.window
            .update(cx, |_, window, _| {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                match HasWindowHandle::window_handle(window).ok()?.as_raw() {
                    RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
                    _ => None,
                }
            })
            .ok()
            .flatten()
    }

    /// Hide: the page keeps running unseen.
    pub fn hide(&self, cx: &mut App) {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self
                .window
                .update(cx, |_, window, _| window.set_visible(false));
        }
        #[cfg(target_os = "linux")]
        {
            let _ = cx;
            gtk::prelude::WidgetExt::hide(&self.window);
        }
    }

    /// The window's title (it can follow its page's).
    pub fn set_title(&self, title: &str, cx: &mut App) {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self
                .window
                .update(cx, |_, window, _| window.set_window_title(title));
        }
        #[cfg(target_os = "linux")]
        {
            let _ = cx;
            gtk::prelude::GtkWindowExt::set_title(&self.window, title);
        }
    }
}

/// Opens the window and builds the webview in it; `done` gets the host,
/// or why it couldn't open.
///
/// Windows: a shown window waits for the WebView2 runtime when it's
/// missing (webview_runtime.rs installs it); a hidden page gets
/// [`webview_runtime::MISSING`] at once.
///
/// [`webview_runtime::MISSING`]: super::webview_runtime::MISSING
pub fn create(
    spec: Spec,
    configure: Configure,
    cx: &mut App,
    done: impl FnOnce(Result<Host, String>, &mut App) + 'static,
) {
    #[cfg(windows)]
    {
        // one waiting window per page: a second press replaces the first
        let key = (!spec.hidden).then_some(spec.surface);
        super::webview_runtime::when_ready(key, !spec.hidden, cx, move |ready, cx| {
            if ready {
                windows::create(spec, configure, cx, done);
            } else {
                let _ = super::webview_runtime::report_failure(
                    spec.surface,
                    super::webview_runtime::MISSING,
                );
                done(Err(super::webview_runtime::MISSING.into()), cx);
            }
        });
    }
    #[cfg(target_os = "macos")]
    windows::create(spec, configure, cx, done);
    #[cfg(target_os = "linux")]
    linux::create(spec, configure, cx, done);
}

#[cfg(not(target_os = "linux"))]
mod windows {
    use gpui::{
        AnyWindowHandle, App, AppContext, Bounds, Context, IntoElement, Render, Styled,
        TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, div, point, px, size,
    };

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::{Configure, Host, Spec};

    /// The window behind the webview: nothing painted, the page shows
    /// through. Its render follows the window's size into the webview.
    struct Blank {
        webview: Rc<RefCell<std::rc::Weak<wry::WebView>>>,
        size: Cell<(f32, f32)>,
    }

    impl Render for Blank {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let viewport = window.viewport_size();
            let size = (f32::from(viewport.width), f32::from(viewport.height));
            if self.size.get() != size
                && let Some(webview) = self.webview.borrow().upgrade()
            {
                self.size.set(size);
                let _ = webview.set_bounds(wry::Rect {
                    position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
                    size: wry::dpi::LogicalSize::new(size.0 as f64, size.1 as f64).into(),
                });
            }
            div().size_full()
        }
    }
    /// A window's raw handle, as the parent wry builds the webview in.
    struct Parent(raw_window_handle::RawWindowHandle);

    impl raw_window_handle::HasWindowHandle for Parent {
        fn window_handle(
            &self,
        ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
            // SAFETY: the window outlives the webview (Host::close drops the
            // webview before removing the window).
            Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
        }
    }

    pub(super) fn create(
        spec: Spec,
        configure: Configure,
        cx: &mut App,
        done: impl FnOnce(Result<Host, String>, &mut App) + 'static,
    ) {
        let content = size(px(spec.size.0 as f32), px(spec.size.1 as f32));
        let popup = spec.hidden || spec.overlay;
        let bounds = if popup {
            Bounds::new(point(px(-32000.), px(-32000.)), content)
        } else {
            Bounds::centered(None, content, cx)
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: (!popup).then(|| TitlebarOptions {
                title: Some(spec.title.clone().into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            kind: if popup {
                WindowKind::PopUp
            } else {
                WindowKind::Normal
            },
            focus: !popup,
            // a hidden page is never shown: GPUI CE moves a window whose
            // bounds are off every display back onto the primary one, so the
            // off-screen placement alone let the Steam reads appear (and take
            // the foreground) on every game page
            show: !spec.hidden,
            is_movable: !popup,
            #[cfg(windows)]
            windows_window_background: gpui::WindowsWindowBackground::Transparent,
            ..Default::default()
        };
        let on_closed = RefCell::new(spec.on_closed);
        let slot: Rc<RefCell<std::rc::Weak<wry::WebView>>> = Rc::default();
        let blank_slot = slot.clone();
        let window =
            match crate::services::taskbar_identity::open_window(cx, options, move |window, cx| {
                // the user closed it: the owner forgets the host
                window.on_window_should_close(cx, move |_, cx| {
                    if let Some(closed) = on_closed.borrow_mut().take() {
                        closed(cx);
                    }
                    true
                });
                if let Some(screen) = spec.screen {
                    crate::services::analytics::watch(window, screen, cx);
                }
                cx.new(|_| Blank {
                    webview: blank_slot,
                    size: Cell::new((spec.size.0 as f32, spec.size.1 as f32)),
                })
            }) {
                Ok(handle) => AnyWindowHandle::from(handle),
                Err(error) => return done(Err(error.to_string()), cx),
            };
        let raw = window.update(cx, |_, window, _| {
            use raw_window_handle::HasWindowHandle;
            HasWindowHandle::window_handle(window)
                .map(|h| h.as_raw())
                .ok()
        });
        let Ok(Some(raw)) = raw else {
            let _ = window.update(cx, |_, window, _| window.remove_window());
            return done(Err("the window has no native handle".into()), cx);
        };
        // WebView2's creation pumps window messages while it waits: done
        // with the App borrowed, GPUI's window procedure would re-enter it.
        // A task builds it with nothing borrowed.
        let (w, h) = spec.size;
        let profile = spec.profile.clone();
        let is_focused = !spec.hidden;
        #[cfg(windows)]
        let surface = spec.surface;
        cx.spawn(async move |cx| {
            let parent = Parent(raw);
            let mut context = wry::WebContext::new(profile);
            let builder = wry::WebViewBuilder::new_with_web_context(&mut context)
                .with_focused(is_focused)
                .with_bounds(wry::Rect {
                    position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
                    size: wry::dpi::LogicalSize::new(w, h).into(),
                });
            let built = configure(builder).build_as_child(&parent);
            let _ = cx.update(|cx| match built {
                Ok(webview) => {
                    let webview = Rc::new(webview);
                    *slot.borrow_mut() = Rc::downgrade(&webview);
                    done(
                        Ok(Host {
                            webview,
                            _context: context,
                            window,
                        }),
                        cx,
                    )
                }
                Err(error) => {
                    let _ = window.update(cx, |_, window, _| window.remove_window());
                    let error = error.to_string();
                    #[cfg(windows)]
                    let _ = crate::services::webview_runtime::report_failure(surface, &error);
                    done(Err(error), cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::Cell;
    use std::time::Duration;

    use gpui::App;
    use gtk::prelude::*;
    use wry::WebViewBuilderExtUnix;

    use super::{Configure, Host, Spec};
    use crate::services::auth_gtk;

    thread_local! {
        /// Open GTK hosts (the pump runs while there are any).
        static OPEN: Cell<usize> = const { Cell::new(0) };
        static NEXT: Cell<u64> = const { Cell::new(0) };
        /// The shown windows and their close callbacks.
        static CLOSED: std::cell::RefCell<std::collections::HashMap<u64, Closed>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }

    type Closed = (gtk::Window, Box<dyn FnOnce(&mut App)>);

    pub(super) fn released() {
        OPEN.with(|o| o.set(o.get().saturating_sub(1)));
        auth_gtk::pump();
    }

    fn start_pump(cx: &mut App) {
        let first = OPEN.with(|o| {
            o.set(o.get() + 1);
            o.get() == 1
        });
        if !first {
            return;
        }
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                if OPEN.with(Cell::get) == 0 {
                    break;
                }
                auth_gtk::pump();
            }
        })
        .detach();
    }

    pub(super) fn create(
        spec: Spec,
        configure: Configure,
        cx: &mut App,
        done: impl FnOnce(Result<Host, String>, &mut App) + 'static,
    ) {
        if !auth_gtk::ensure_gtk() {
            return done(Err("GTK failed to start".into()), cx);
        }
        let (w, h) = (spec.size.0 as i32, spec.size.1 as i32);
        let window: gtk::Window = if spec.hidden {
            gtk::OffscreenWindow::new().upcast()
        } else {
            let window = gtk::Window::new(gtk::WindowType::Toplevel);
            window.set_title(&spec.title);
            window.set_position(gtk::WindowPosition::Center);
            window.set_default_size(w, h);
            // a fixed size floats there instead of tiling
            if crate::services::prefs::hyprland() {
                window.set_resizable(false);
            }
            window
        };
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_size_request(w, h);
        window.add(&content);
        // the window manager's close: the owner forgets the host (dropping
        // its webview), then the window goes
        if let Some(closed) = spec.on_closed {
            let id = NEXT.with(|n| {
                n.set(n.get() + 1);
                n.get()
            });
            CLOSED.with(|c| c.borrow_mut().insert(id, (window.clone(), closed)));
            window.connect_delete_event(move |_, _| {
                crate::ui_thread::invoke(move |cx| {
                    if let Some((window, closed)) = CLOSED.with(|c| c.borrow_mut().remove(&id)) {
                        closed(cx);
                        // SAFETY: the window is ours and nothing else holds it.
                        unsafe { window.destroy() };
                        released();
                    }
                });
                gtk::glib::Propagation::Stop
            });
            // Host::close: no callback
            window.connect_destroy(move |_| {
                let forgotten = CLOSED.with(|c| c.borrow_mut().remove(&id));
                drop(forgotten);
            });
        }
        window.show_all();
        let mut context = wry::WebContext::new(spec.profile.clone());
        let builder = wry::WebViewBuilder::new_with_web_context(&mut context);
        let built = configure(builder).build_gtk(&content);
        match built {
            Ok(webview) => {
                content.show_all();
                start_pump(cx);
                done(
                    Ok(Host {
                        webview: std::rc::Rc::new(webview),
                        _context: context,
                        window,
                    }),
                    cx,
                );
            }
            Err(error) => {
                // SAFETY: the window is ours and nothing else holds it.
                unsafe { window.destroy() };
                auth_gtk::pump();
                done(Err(error.to_string()), cx);
            }
        }
    }
}
