use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

use cef::*;
use hydra_profile_web::{ProfileServer, Session, dist_dir};

#[cfg(target_os = "macos")]
mod mac;

static STARTED: OnceLock<Instant> = OnceLock::new();
static URL: OnceLock<String> = OnceLock::new();

fn elapsed_ms() -> u128 {
    STARTED
        .get()
        .map(|s| s.elapsed().as_millis())
        .unwrap_or_default()
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

wrap_window_delegate! {
    struct ProfileWindowDelegate {
        browser_view: RefCell<Option<BrowserView>>,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1280, height: 800 }
        }

        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 800, height: 600 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let browser_view = self.browser_view.borrow();
            let (Some(window), Some(browser_view)) = (window, browser_view.as_ref()) else {
                return;
            };
            let mut view = View::from(browser_view);
            window.add_child_view(Some(&mut view));
            window.set_title(Some(&CefString::from("Hydra profile · cef")));
            window.show();
            eprintln!("window: {} ms", elapsed_ms());
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.browser_view.borrow_mut() = None;
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            let browser_view = self.browser_view.borrow();
            match browser_view.as_ref().and_then(|view| view.browser()) {
                Some(browser) => browser.host().map(|host| host.try_close_browser()).unwrap_or(1),
                None => 1,
            }
        }
    }
}

wrap_browser_view_delegate! {
    struct ProfileBrowserViewDelegate {}

    impl ViewDelegate {}

    impl BrowserViewDelegate {}
}

wrap_client! {
    struct ProfileClient {}

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(ProfileDisplayHandler::new())
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ProfileLifeSpanHandler::new())
        }
    }
}

wrap_display_handler! {
    struct ProfileDisplayHandler {}

    impl DisplayHandler {
        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let message = message.map(CefString::to_string).unwrap_or_default();
            if let Some(payload) = message.strip_prefix("[hydra-host] ") {
                if payload.contains("\"type\":\"ready\"") {
                    eprintln!("profile ready: {} ms", elapsed_ms());
                } else {
                    eprintln!("host: {payload}");
                }
                return 1;
            }
            0
        }
    }
}

wrap_life_span_handler! {
    struct ProfileLifeSpanHandler {}

    impl LifeSpanHandler {
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            quit_message_loop();
        }
    }
}

wrap_browser_process_handler! {
    struct ProfileBrowserProcessHandler {}

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let url = CefString::from(URL.get().map(String::as_str).unwrap_or("about:blank"));
            let settings = BrowserSettings {
                background_color: 0xFF121212,
                ..Default::default()
            };
            let mut client = Some(ProfileClient::new());
            let mut view_delegate = ProfileBrowserViewDelegate::new();
            let browser_view = browser_view_create(
                client.as_mut(),
                Some(&url),
                Some(&settings),
                None,
                None,
                Some(&mut view_delegate),
            );
            let mut window_delegate = ProfileWindowDelegate::new(RefCell::new(browser_view));
            window_create_top_level(Some(&mut window_delegate));
        }
    }
}

wrap_app! {
    struct ProfileApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ProfileBrowserProcessHandler::new())
        }
    }
}

fn main() {
    STARTED.get_or_init(Instant::now);

    #[cfg(target_os = "macos")]
    let _library = {
        let loader = library_loader::LibraryLoader::new(&std::env::current_exe().unwrap(), false);
        assert!(loader.load(), "CEF framework not found: run bundle-cef-app");
        loader
    };

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    #[cfg(target_os = "macos")]
    mac::install_application();

    let args = args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        eprintln!("hydra-profile-cef: bad command line");
        std::process::exit(1);
    };
    let is_browser_process = cmd_line.has_switch(Some(&CefString::from("type"))) != 1;
    let code = execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());
    if !is_browser_process {
        std::process::exit(code);
    }

    let session = Session::load();
    eprintln!("session: {}", session.source);
    eprintln!("api: {}", session.api_base());
    let server = match ProfileServer::start(dist_dir(), session) {
        Ok(server) => server,
        Err(e) => {
            eprintln!("hydra-profile-cef: {e}");
            std::process::exit(1);
        }
    };
    let user = arg("--user").unwrap_or_else(|| "me".into());
    let language = arg("--lang").unwrap_or_else(|| "pt-BR".into());
    let url = server.url("cef", &format!("/profile/{user}"), &language);
    eprintln!("url: {url}");
    let _ = URL.set(url);

    let cache = std::env::temp_dir().join("hydra-profile-cef");
    let settings = Settings {
        no_sandbox: 1,
        root_cache_path: CefString::from(cache.to_string_lossy().as_ref()),
        background_color: 0xFF121212,
        locale: CefString::from(language.as_str()),
        log_severity: LogSeverity::WARNING,
        ..Default::default()
    };
    let mut app = ProfileApp::new();
    if initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    ) != 1
    {
        eprintln!("hydra-profile-cef: CEF did not start");
        std::process::exit(1);
    }

    run_message_loop();
    shutdown();
}
