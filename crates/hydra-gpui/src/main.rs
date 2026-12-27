//! Hydra Launcher, drawn with GPUI CE.
//!
//!   hydra [--size 1600x1000] [--locale pt-BR] [--game steam:1091500]
//!
//! Data: `HYDRA_USER_DATA`, else `<config>/hydralauncher-native`, imported
//! from the Electron app's data on first run (that data is never written).
//! Benchmark flags: --auto-scroll --frames <csv> --quit-after <s>
//! --native-backdrop --hover X,Y --lightbox --modal --video-height <px>

#![cfg_attr(not(feature = "console"), windows_subsystem = "windows")]

mod achievement_notification;
mod analytics_names;
mod anim_image;
mod app;
mod assets;
mod autoscroll;
mod big_picture;
mod card;
mod card_large;
mod chat_window;
mod clipboard_image;
mod cloud_gift;
mod cloud_mark;
mod cloud_save;
mod components;
mod custom_theme;
mod data;
mod emulation_saves;
mod frames;
mod friends_window;
mod frost;
mod game;
mod game_launcher;
mod game_overlay;
mod geom;
mod gifs;
mod gradients;
mod hydra_cloud;
#[cfg(windows)]
mod hydra_cloud_page;
#[cfg(target_os = "linux")]
#[path = "hydra_cloud_page_linux.rs"]
mod hydra_cloud_page;
mod images;
mod library;
mod library_modals;
mod nav;
mod overlay;
mod pace;
mod pages;
mod recap_takeover;
mod retroachievements_window;
mod screenshot_ui;
mod screenshots;
mod scroll;
mod search;
mod services;
mod shell;
mod sidebar;
mod souvenir_capture;
mod souvenir_sync;
mod startup;
mod theme;
mod titlebar;
mod ui_thread;
mod update_callout;
mod update_indicator;
mod web_profile;
mod whats_new;

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px, size,
};

pub struct Args {
    pub size: Option<(f32, f32)>,
    pub auto_scroll: bool,
    pub frames: Option<String>,
    pub quit_after: Option<f32>,
    pub native_backdrop: bool,
    /// `--hover X,Y`: act as if the pointer rested there (window coordinates)
    /// once the covers are in, for hover screenshots without real input.
    pub hover: Option<(f32, f32)>,
    /// `--game steam:1091500`: open straight on a game page.
    pub game: Option<nav::GameRoute>,
    /// `--native-blur`: the game page's hero panel and glass buttons blur
    /// live (backdrop_blur) instead of painting the pre-blurred hero, which
    /// costs a blur pass per element per frame.
    pub native_blur: bool,
    /// `--video-height 1080`: the trailer rendition.
    pub video_height: u32,
    /// `--lightbox`: open the first gallery item in the lightbox once loaded.
    pub lightbox: bool,
    /// `--modal`: open the download options modal once loaded (blur benchmark).
    pub modal: bool,
    /// `--locale pt-BR`: the UI language, over the saved preference.
    pub locale: Option<String>,
    /// `--path /catalogue`: the route to open on.
    pub path: Option<String>,
    /// `--hidden`: start in the tray (auto-launch).
    pub hidden: bool,
    /// A `hydralauncher://` link the OS started the app with.
    pub link: Option<String>,
    /// `--big-picture`: open in Big Picture.
    pub big_picture: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        size: None,
        auto_scroll: false,
        frames: std::env::var("HYDRA_FRAMES").ok(),
        quit_after: None,
        native_backdrop: false,
        hover: None,
        game: None,
        native_blur: false,
        video_height: 1080,
        lightbox: false,
        modal: false,
        locale: None,
        path: None,
        hidden: false,
        link: None,
        big_picture: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--size" => {
                args.size = it.next().and_then(|s| {
                    let (w, h) = s.split_once('x')?;
                    Some((w.parse().ok()?, h.parse().ok()?))
                })
            }
            "--auto-scroll" => args.auto_scroll = true,
            "--frames" => args.frames = it.next(),
            "--quit-after" => args.quit_after = it.next().and_then(|s| s.parse().ok()),
            "--native-backdrop" => args.native_backdrop = true,
            "--native-blur" => args.native_blur = true,
            // the default since 2026-11-21
            "--no-native-blur" => args.native_blur = false,
            "--lightbox" => args.lightbox = true,
            // Linux: X11 (XWayland) even inside a Wayland session.
            // SAFETY: parsed on the main thread before any other thread starts.
            "--x11" => unsafe { std::env::remove_var("WAYLAND_DISPLAY") },
            "--modal" => args.modal = true,
            "--locale" => args.locale = it.next(),
            "--path" => args.path = it.next(),
            "--game" => args.game = it.next().and_then(|s| nav::GameRoute::parse(&s)),
            "--video-height" => {
                args.video_height = it.next().and_then(|s| s.parse().ok()).unwrap_or(1080)
            }
            "--hover" => {
                args.hover = it.next().and_then(|s| {
                    let (x, y) = s.split_once(',')?;
                    Some((x.parse().ok()?, y.parse().ok()?))
                })
            }
            "--hidden" => args.hidden = true,
            "--big-picture" => args.big_picture = true,
            // the updater's restart (services::app_update::wait_for_previous)
            "--updated-from" => {
                it.next();
            }
            // the restart after a page panicked (services::error_screen)
            "--error-report" => {
                it.next();
            }
            link if link.starts_with("hydralauncher://") => args.link = Some(link.to_string()),
            other => eprintln!("unknown argument {other:?}"),
        }
    }
    args
}

/// Attach to the parent console so `eprintln!` shows when started from a
/// terminal (release builds use the GUI subsystem).
#[cfg(windows)]
fn attach_console() {
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
    }
    // SAFETY: plain Win32 call; failing (no parent console) is fine.
    unsafe {
        AttachConsole(u32::MAX);
    }
}

/// Counts the Rust heap for HYDRA_MEM_STATS (a flag check when off).
#[global_allocator]
static ALLOCATOR: services::mem_stats::Counting = services::mem_stats::Counting;

/// Runs `job` once the event loop runs. What the startup defers runs in the
/// first update instead, and on Wayland that update can come from GPUI's
/// desktop portal handler, which holds the state that opening a window or
/// reading the displays borrows (a panic).
fn once_running(job: impl FnOnce(&mut gpui::App) + 'static, cx: &mut gpui::App) {
    cx.spawn(async move |cx| {
        let _ = cx.update(job);
    })
    .detach();
}

fn main() {
    // the hidden Steam reads' child process (Linux): it reads one page and
    // exits, before the lock, the logs and the window
    #[cfg(target_os = "linux")]
    {
        services::steam_page_helper::run_if_requested();
        services::hoster_browser::run_if_requested();
    }
    // before the data folder, the lock and the window: a package's check that
    // the program and its libraries load
    if std::env::args().nth(1).as_deref() == Some("--version") {
        #[cfg(windows)]
        attach_console();
        println!("Hydra {}", hydra_core::config::shown_version());
        return;
    }
    services::mem_stats::tune_allocator();
    services::mem_stats::enable_counting();
    let started = Instant::now();
    #[cfg(windows)]
    attach_console();
    hydra_launch::remember_startup_environment();
    hydra_launch::remove_appimage_library_path();
    #[cfg(target_os = "linux")]
    web_profile::prepare();
    let args = parse_args();
    frames::init(started, args.frames.clone());
    hydra_store::init_tls();

    // The app's own data folder, imported from the Electron app's on first run.
    startup::prepare_ca_certificates();
    let Some(user_data) = hydra_db::paths::native_user_data() else {
        startup::fatal("No user data folder (APPDATA or HOME is not set).");
        return;
    };
    // the single-instance lock: a second launch on this data folder hands
    // its arguments (a link, --hidden) to the running app and exits
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let restarted = hydra_update::apply::restarted(&raw_args);
    // started by the updater: the old build lets go of the lock first
    services::app_update::wait_for_previous(&raw_args);
    // restarted after a page panicked: the report, once the crashed run is gone
    services::error_screen::take_report(&raw_args);
    let lock = services::instance::acquire(&user_data, &raw_args, |args| {
        // the listener may hear a launch before the UI thread drains jobs
        while !ui_thread::ready() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        ui_thread::invoke(move |cx| services::deeplink::on_second_instance(args, cx));
    });
    if matches!(lock, services::instance::Lock::Forwarded) {
        eprintln!("hydra: already running; handed the launch over");
        return;
    }
    startup::set_logs(user_data.join(hydra_core::logger::logs_dir_name()));
    startup::install_panic_hook();
    // <userData>/logs, before anything else logs
    hydra_core::logger::init(&user_data.join(hydra_core::logger::logs_dir_name()));
    // a new build that keeps dying puts the old one back and hands over to it
    if services::app_update::on_start(&user_data) {
        log::logger().flush();
        std::process::exit(0);
    }
    // an update the last run never got to install goes in before anything
    // else, and the new build takes over this start
    if services::app_update::install_on_start(&raw_args) {
        log::logger().flush();
        std::process::exit(0);
    }
    services::package_probe::log();
    #[cfg(windows)]
    std::thread::spawn(services::auth_window::remove_old_profile);
    if let Err(e) = startup::check_gpu() {
        startup::fatal(&e);
        return;
    }
    hydra_media::images::set_cache_dir(user_data.join("Cache").join("images"));
    // FuckingFast's hidden page (its own persist:hydra-fuckingfast profile)
    services::hoster_browser::init(&user_data);
    // the Epic integration's session store and Legendary folders live here
    let epic_data = user_data.clone();
    // FFmpeg's OpenSSL needs the Windows certificate store as a PEM file (trailers).
    hydra_media::video::prepare_tls(&user_data);
    let db_name = hydra_db::paths::database_name(&hydra_core::config::api_url());
    let electron = hydra_db::paths::electron_user_data();
    let opened = hydra_db::import::open_or_import(&user_data, electron.as_deref(), db_name);
    let db = match opened {
        Ok((db, origin)) => {
            eprintln!("data: {} ({origin:?})", db.path().display());
            Arc::new(db)
        }
        Err(e) => {
            startup::fatal(&format!("database: {e}"));
            return;
        }
    };
    let api = Arc::new(hydra_core::api::HydraApi::new(
        db.clone(),
        hydra_store::http_client(),
    ));
    let language = app::startup_language(&db, args.locale.as_deref());
    app::install(app::Core {
        db: db.clone(),
        api,
        i18n: std::cell::RefCell::new(Rc::new(hydra_i18n::I18n::new(&language))),
        loader: hydra_media::images::Loader::new(3),
        native_dir: user_data.clone(),
        scale: std::cell::Cell::new(1.0),
    });

    let prefs: serde_json::Value = db
        .get(hydra_db::keys::USER_PREFERENCES)
        .unwrap_or(serde_json::Value::Null);
    // before the application creates the GPU devices
    services::rendering::apply_at_startup(&prefs);
    let usage_on = services::analytics::starts_on(&db, &prefs);
    services::analytics::init(&user_data, usage_on, &language);
    let shared = Rc::new(data::Shared { db: db.clone() });
    // the games' visibility fields migrate once, before anything reads or
    // writes the games (after the first run it is one key read)
    hydra_core::game_visibility_migration::run_startup_migration(&db);

    // The library is read on a worker while the window opens.
    let (lib_tx, lib_rx) = futures::channel::oneshot::channel();
    {
        let db = db.clone();
        std::thread::spawn(move || {
            let loaded = data::load(&db);
            eprintln!(
                "library: {} games, {} rows in {} ms",
                loaded.library_len,
                loaded.groups.len(),
                loaded.millis
            );
            let _ = lib_tx.send(loaded);
        });
    }

    let args = Rc::new(args);
    let application = gpui_platform::application();
    // macOS hands `hydralauncher://` links over as "open URLs" events
    // (Windows and Linux pass them as a launch's arguments)
    if cfg!(target_os = "macos") {
        application.on_open_urls(services::deeplink::on_open_urls);
    }
    application
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            #[cfg(windows)]
            services::taskbar_identity::initialize(cx);

            // Grayscale antialiasing: ClearType's subpixel colors read as
            // colored fringes on the dark theme.
            // HYDRA_TEXT_RENDERING=subpixel or =platform to compare.
            cx.set_text_rendering_mode(match std::env::var("HYDRA_TEXT_RENDERING").as_deref() {
                Ok("subpixel") => gpui::TextRenderingMode::Subpixel,
                Ok("platform") => gpui::TextRenderingMode::PlatformDefault,
                _ => gpui::TextRenderingMode::Grayscale,
            });
            ui_thread::install(cx);
            services::analytics::install(cx);
            services::mem_stats::install(cx);
            components::toast::install(cx);
            components::gamification::effects::install(cx);
            components::modal::install(cx);
            components::image_crop::install(cx);
            components::dropdown::install(cx);
            update_callout::install(cx);
            components::context_menu::install(cx);
            components::prompt::install(cx);
            library_modals::install(cx);
            search::install(cx);
            cloud_save::install(cx);
            hydra_cloud::install(cx);
            cloud_gift::install(cx);
            emulation_saves::install(cx);
            components::content_report::install(cx);
            whats_new::install(cx);
            recap_takeover::install(cx);
            components::feedback_modal::install(cx);
            pages::settings::integrations::install(cx);
            achievement_notification::install(cx);
            pages::settings::replacement::install(cx);
            souvenir_sync::install(cx);
            components::tooltip::install(cx);
            screenshot_ui::install(cx);
            services::downloads::init(cx);
            // the WebView2 runtime, installed in the background when missing
            #[cfg(windows)]
            services::webview_runtime::start();
            services::download_indicator::init(cx);
            services::games::init(cx);
            // the power-save blocker's 20 s sync; the network and sleep watch
            services::power_save::init(cx);
            services::network_watch::init();
            services::steam_sessions::init();
            services::achievements::init(cx);
            services::cloud_saves::init();
            services::achievement_export::init();
            services::save_stats::init();
            services::classics::install(cx);
            services::classics_scan::install(cx);
            // the emulators' RetroAchievements credentials, synced at startup
            ui_thread::invoke(|_| {
                let db = app::db();
                std::thread::spawn(move || {
                    hydra_emulators::ra_credentials::sync(
                        &db,
                        hydra_emulators::ra_credentials::Only::All,
                    )
                });
            });
            services::collections::install(cx);
            services::game_menu::init(cx);
            services::features::load(cx);
            app::start_session(cx);
            services::gamification::install(cx);
            components::gamification::level_up::install(cx);
            components::gamification::level_up::dev_hook(cx);
            components::leaderboard_notification::install(cx);
            components::leaderboard_notification::dev_hook(cx);
            services::decky::install(cx);
            services::realtime::init(cx);
            pages::recompilation::install(cx);
            services::notifications::refresh_count(cx);
            // the update check (the sidebar's update card)
            services::app_update::init(cx);
            let fonts: Vec<Cow<'static, [u8]>> =
                assets::FONTS.iter().map(|f| Cow::Borrowed(*f)).collect();
            if let Err(e) = cx.text_system().add_fonts(fonts) {
                log::error!("fonts: {e}");
            }
            // the active custom theme
            custom_theme::init(cx);
            cx.bind_keys(
                gpui_elements::editable_text::actions::default_bindings().as_keybindings(Some(
                    gpui_elements::editable_text::actions::DEFAULT_INPUT_CONTEXT,
                )),
            );
            // the chat composer's Enter / Shift+Enter / Escape, over the field's own
            cx.bind_keys(chat_window::composer_key_bindings());
            cx.bind_keys(chat_window::window_key_bindings());
            cx.bind_keys(components::prompt::key_bindings());
            cx.bind_keys(search::key_bindings());
            cx.bind_keys(emulation_saves::key_bindings());
            cx.bind_keys(components::content_report::key_bindings());
            cx.bind_keys(whats_new::key_bindings());
            cx.bind_keys(recap_takeover::key_bindings());
            cx.bind_keys(components::feedback_modal::key_bindings());
            cx.bind_keys(retroachievements_window::key_bindings());
            cx.bind_keys(pages::settings::replacement::key_bindings());
            // Tab / Shift+Tab walk the tab stops
            cx.bind_keys(components::focus::key_bindings());
            #[cfg(target_os = "macos")]
            services::app_menu::init(cx);
            // the pointer stays visible while typing (GPUI hides it by
            // default)
            cx.set_cursor_hide_mode(gpui::CursorHideMode::Never);

            let display = cx.primary_display();
            let display_bounds = display
                .as_ref()
                .map(|d| d.bounds())
                .unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.))));
            let window_bounds = match args.size {
                Some((w, h)) => WindowBounds::Windowed(Bounds::centered(
                    display.as_ref().map(|d| d.id()),
                    size(px(w), px(h)),
                    cx,
                )),
                // the saved bounds, kept on the display
                None => services::main_window::restored(display_bounds).unwrap_or_else(|| {
                    WindowBounds::Maximized(Bounds::centered(
                        display.as_ref().map(|d| d.id()),
                        size(
                            px(1200.0f32.min(f32::from(display_bounds.size.width))),
                            px(860.0f32.min(f32::from(display_bounds.size.height))),
                        ),
                        cx,
                    ))
                }),
            };
            // the tray, then --hidden (auto-launch) and cold-start "run"
            // links stay in the tray when there is one to come back from
            services::tray::init();
            let start_hidden = services::tray::available()
                && (args.hidden
                    || services::deeplink::is_background(
                        args.link.as_deref(),
                        &services::deeplink::COLD_START_BACKGROUND_HOSTS,
                    ));
            let mut options = WindowOptions::new()
                .window_bounds(Some(window_bounds))
                .titlebar(Some(TitlebarOptions {
                    title: Some("Hydra".into()),
                    appears_transparent: true,
                    // macOS: the lights centered on the 40px title bar, the
                    // first dot 14px in (the origin is the 16px-tall button
                    // frame's); titlebar.rs keeps their gutter clear
                    traffic_light_position: cfg!(target_os = "macos")
                        .then(|| point(px(13.), px(12.))),
                }))
                .display_id(display.as_ref().map(|d| d.id()))
                // the minimum window size
                .window_min_size(Some(size(px(1024.), px(600.))))
                .inactive_frame_interval(None);
            // launching in Big Picture: the main window waits, unseen, for
            // Big Picture to close (--hidden opens neither; the
            // HYDRA_BP_SIZE test window opens hidden too)
            big_picture::dev::set_hidden(args.hidden);
            let launch_big_picture = big_picture::launches_at_startup(&args)
                && (!start_hidden || big_picture::dev::hidden());
            let start_hidden = start_hidden || launch_big_picture;
            let force_big_picture = args.big_picture;
            options.show = !start_hidden;
            options.focus = !start_hidden;
            // HYDRA_MAIN_TEST=WxH with --hidden: a background test window off
            // the desktop (shown, no focus), driven by HYDRA_MAIN_SCRIPT
            let main_test = big_picture::dev::main_test_bounds(args.hidden, display_bounds);
            if let Some(bounds) = main_test {
                options.window_bounds = Some(bounds);
                options.show = true;
                options.focus = false;
                options.keep_given_bounds = true;
            }
            // Linux: our own title bar (client-side decorations, also on Wayland
            // compositors without server decorations).
            if !cfg!(windows) {
                // the X11 window icon (_NET_WM_ICON; Wayland takes it from the
                // desktop entry): 128px is plenty for task bars and keeps the
                // property small
                options.icon = window_icon();
                options.window_decorations = services::prefs::window_decorations();
                options.app_id = Some(services::taskbar_identity::APP_ID.into());
            }
            let shown_at_open = options.show;
            let shared = shared.clone();
            let start_link = args.link.clone();
            let args = args.clone();
            let window = services::taskbar_identity::open_window(cx, options, move |window, cx| {
                app::core().scale.set(window.scale_factor());
                theme::note_renderer(window, cx);
                // closing the main window: to the tray, or quit
                window.on_window_should_close(cx, services::main_window::on_close);
                services::analytics::watch_main(window, cx);
                cx.new(|cx| shell::Shell::new(shared, args, lib_rx, window, cx))
            });
            if let Err(e) = &window {
                startup::fatal(&format!("Could not open the window: {e}"));
                cx.quit();
                return;
            }
            if shown_at_open {
                services::main_window::mark_shown();
            } else {
                services::main_window::mark_in_tray();
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            if !start_hidden {
                cx.activate(true);
                if restarted && let Ok(window) = &window {
                    let _ = window.update(cx, |_, window, _| services::main_window::raise(window));
                }
            }
            if launch_big_picture {
                once_running(big_picture::open_at_startup, cx);
            }
            if main_test.is_some() {
                big_picture::dev::run_main_script(cx);
            }
            services::deeplink::register_protocol();
            services::notify::register_identity();
            services::autolaunch::sync();
            // before quitting: save the social windows' session (the windows
            // still exist here)
            cx.on_app_quit(|cx| {
                services::social::save_session(cx);
                hydra_analytics::on_quit();
                async {}
            })
            .detach();
            // macOS ends the process inside the event loop (Cmd+Q, the Dock,
            // logging out), so `run` never returns: leave from here, after the
            // other quit handlers and with the windows gone
            #[cfg(target_os = "macos")]
            cx.on_app_quit(|_| async {
                let mut waited = false;
                futures::future::poll_fn(|poll| {
                    if std::mem::replace(&mut waited, true) {
                        return std::task::Poll::Ready(());
                    }
                    poll.waker().wake_by_ref();
                    std::task::Poll::Pending
                })
                .await;
                leave()
            })
            .detach();
            // The services that start with the app, once the main window has
            // presented its first frame: run before it, they held that frame
            // back (a slow PC showed an empty window for a second).
            let start_services = move |cx: &mut App| {
                services::analytics::started(started, start_hidden && !launch_big_picture);
                // the social windows come back once the main window is up
                // (not with --big-picture)
                if !force_big_picture {
                    services::social::restore(cx);
                }
                // before the library's sync, which stops when the account Epic
                // reads here changes while it runs
                // the Epic integration (and its startup sync)
                services::epic::init(&epic_data);
                services::epic_launch::init();
                // the library's account sync (upload + merge)
                services::library_sync::init(cx);
                services::download_sources::init();
                // the Steam library watch (installs and uninstalls Steam makes)
                services::steam_install_watch::watch_libraries();
                // the screenshots (the hotkey, captures, uploads)
                screenshots::init();
                game_overlay::start(cx);
                // the newest release's notes, once per release
                whats_new::schedule(cx);
                recap_takeover::schedule(cx);
                // the Electron app, uninstalled once this one runs (Windows)
                services::electron_cleanup::start();
            };
            match &window {
                // a next-frame callback runs as a frame starts: the second one
                // runs once the first frame is presented
                Ok(handle) if shown_at_open => {
                    let _ = handle.update(cx, |_, window, _| {
                        window.on_next_frame(move |window, _| {
                            window.on_next_frame(move |_, cx| {
                                start_services(cx);
                            });
                        });
                    });
                }
                _ => once_running(start_services, cx),
            }
            // HYDRA_DEV_GAME_LAUNCHER=<shop>:<objectId>: the game launcher window
            if std::env::var_os("HYDRA_DEV_GAME_LAUNCHER").is_some() {
                cx.defer(game_launcher::dev_open);
            }
            // HYDRA_DEV_RA_WINDOW=<s>: the RetroAchievements window after <s>
            retroachievements_window::dev_hook(cx);
            // HYDRA_DEV_EPIC_WINDOW=1: the Epic sign-in window on its own
            if std::env::var_os("HYDRA_DEV_EPIC_WINDOW").is_some() {
                cx.defer(services::epic_auth_window::dev_open);
            }
            // HYDRA_DEV_HOSTER_PAGE=<url>: load it in the hidden hoster page
            if let Ok(url) = std::env::var("HYDRA_DEV_HOSTER_PAGE") {
                cx.defer(move |cx| services::hoster_browser::dev_probe(url, cx));
            }
            // the link the app was started with
            if let Some(link) = start_link {
                once_running(move |cx| services::deeplink::handle(&link, cx), cx);
            }
            // macOS: the link that launched the app, sent before the UI was up
            cx.defer(|cx| {
                for link in services::deeplink::take_pending() {
                    services::deeplink::handle(&link, cx);
                }
            });
            // HYDRA_DEV_AUTH_WINDOW=1: the sign-in window at startup (to look at it)
            if std::env::var_os("HYDRA_DEV_AUTH_WINDOW").is_some() {
                services::auth_window::open(services::auth_window::Page::SignIn, cx);
            }
            // HYDRA_DEV_FRIENDS_WINDOW=1 (or =add): the friends window at startup;
            // =prefetch: the profile menu's prefetch, then the window 4s later
            if let Some(mode) = std::env::var_os("HYDRA_DEV_FRIENDS_WINDOW") {
                if mode == "prefetch" {
                    friends_window::prefetch();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(4))
                            .await;
                        let _ = cx.update(|cx| friends_window::open(false, cx));
                    })
                    .detach();
                } else {
                    friends_window::open(mode == "add", cx);
                }
            }
            // HYDRA_DEV_CONTEXT_MENU=1: a sample context menu, 2s after startup
            if std::env::var_os("HYDRA_DEV_CONTEXT_MENU").is_some() {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    let _ = cx.update(components::context_menu::dev_sample);
                })
                .detach();
            }
            // HYDRA_DEV_GAME_MENU_SHORTCUT=<shop:objectId | auto>: the game menu
            // while its shortcuts are made (fixture folders only), 3s after startup
            // (HYDRA_DEV_GAME_MENU: a game's menu with a submenu held open)
            if std::env::var_os("HYDRA_DEV_GAME_MENU_SHORTCUT").is_some()
                || std::env::var_os("HYDRA_DEV_GAME_MENU").is_some()
            {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    let _ = cx.update(services::game_menu::dev_shortcut);
                })
                .detach();
            }
            // HYDRA_DEV_HYDRA_CLOUD=<feature>: the Hydra Cloud modal after 2s
            if let Ok(feature) = std::env::var("HYDRA_DEV_HYDRA_CLOUD") {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    let _ = cx.update(|_| hydra_cloud::show(&feature));
                })
                .detach();
            }
            // HYDRA_DEV_FEEDBACK=kind|details|sending|sent[-feature|-other]: the
            // feedback modal on that step (nothing is sent)
            if let Ok(state) = std::env::var("HYDRA_DEV_FEEDBACK") {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    cx.update(|cx| components::feedback_modal::dev_open(&state, cx));
                })
                .detach();
            }
            // HYDRA_DEV_PROMPT=1: the create-collection field modal (nothing is sent)
            if std::env::var_os("HYDRA_DEV_PROMPT").is_some() {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    let _ = cx.update(|cx| {
                        components::prompt::show(
                            components::prompt::Prompt {
                                title: app::tr("sidebar.create_collection"),
                                description: Some(app::tr("sidebar.create_collection_description")),
                                body: None,
                                label: app::tr("sidebar.collection_name"),
                                placeholder: app::tr("sidebar.collection_name_placeholder"),
                                text: String::new(),
                                confirm_label: app::tr("sidebar.create"),
                                confirm_icon: None,
                                cancel_label: app::tr("sidebar.cancel"),
                                max_len: Some(60),
                                needs_text: true,
                                submit_on_enter: false,
                                on_submit: std::rc::Rc::new(|text, _, cx| {
                                    log::info!("prompt (dev): {text}");
                                    components::prompt::set_error("Dev: this name is taken", cx);
                                }),
                            },
                            cx,
                        )
                    });
                })
                .detach();
            }
            // HYDRA_DEV_CHAT_WINDOW=1 (with HYDRA_CHAT_MOCK=1): the chat window at
            // startup; =support on the support conversation
            if let Some(which) = std::env::var_os("HYDRA_DEV_CHAT_WINDOW") {
                if which == "support" {
                    services::support::open(cx);
                } else {
                    chat_window::open(
                        hydra_core::chat::UserFriend {
                            id: "MOCKANA1".into(),
                            display_name: "Ana".into(),
                            ..Default::default()
                        },
                        cx,
                    );
                }
            }
            // HYDRA_DEV_RESIGN_IN=1: replay the auth redirect with the stored session
            if std::env::var_os("HYDRA_DEV_RESIGN_IN").is_some() {
                services::auth_window::dev_sign_in_again(cx);
            }
        });
    leave()
}

/// The end of the process, once the event loop is over.
fn leave() -> ! {
    // drop the HTTP clients while their threads still run, then leave
    // without thread-local destructors under parked workers.
    // before quitting: pause the active download, close the playtime sessions
    services::quit::mark_exiting();
    services::quit::before_quit();
    pages::recompilation::shutdown();
    app::shutdown();
    services::quit::will_quit();
    // the staged update installs on quit, last
    services::app_update::on_exit();
    #[cfg(windows)]
    services::quit::detach_window_procs();
    std::process::exit(0);
}

/// Hydra's icon (resources/hydra.png) at 128px, RGBA.
fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    static ICON: &[u8] = include_bytes!("../resources/hydra.png");
    let image = image::load_from_memory(ICON).ok()?;
    Some(std::sync::Arc::new(
        image
            .resize_exact(128, 128, image::imageops::FilterType::Lanczos3)
            .into_rgba8(),
    ))
}
