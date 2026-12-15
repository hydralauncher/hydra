use std::path::Path;

use cef::*;

pub fn start(helper: &Path, cache: &Path, log: Option<&Path>, language: &str) -> bool {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args: &'static args::Args = Box::leak(Box::new(args::Args::new()));
    let runtime = helper.parent().unwrap_or(helper);
    let settings = Settings {
        resources_dir_path: CefString::from(runtime.to_string_lossy().as_ref()),
        locales_dir_path: CefString::from(runtime.join("locales").to_string_lossy().as_ref()),
        no_sandbox: 1,
        external_message_pump: 1,
        browser_subprocess_path: CefString::from(helper.to_string_lossy().as_ref()),
        root_cache_path: CefString::from(cache.to_string_lossy().as_ref()),
        background_color: 0xFF121212,
        locale: CefString::from(language),
        log_severity: LogSeverity::WARNING,
        log_file: CefString::from(
            log.map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
                .as_str(),
        ),
        ..Default::default()
    };
    initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut HostApp::new()),
        std::ptr::null_mut(),
    ) == 1
}

pub fn create(window_info: WindowInfo, url: &str) {
    let settings = BrowserSettings {
        background_color: 0xFF121212,
        ..Default::default()
    };
    let mut client = HostClient::new();
    browser_host_create_browser(
        Some(&window_info),
        Some(&mut client),
        Some(&CefString::from(url)),
        Some(&settings),
        None,
        None,
    );
}

pub fn load(browser: &Browser, url: &str) {
    if let Some(frame) = browser.main_frame() {
        frame.load_url(Some(&CefString::from(url)));
    }
}

wrap_app! {
    struct HostApp;

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let browser = process_type.map(CefString::to_string).unwrap_or_default().is_empty();
            if let (true, true, Some(command_line)) = (cfg!(target_os = "linux"), browser, command_line) {
                command_line.append_switch_with_value(
                    Some(&CefString::from("ozone-platform")),
                    Some(&CefString::from("x11")),
                );
            }
        }
    }
}

wrap_client! {
    struct HostClient {}

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(HostDisplayHandler::new())
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(HostLifeSpanHandler::new())
        }
    }
}

wrap_display_handler! {
    struct HostDisplayHandler {}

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
            match message.strip_prefix("[hydra-host] ") {
                Some(payload) => {
                    let payload = payload.to_string();
                    crate::ui_thread::invoke(move |cx| super::super::on_message(&payload, cx));
                    1
                }
                None => 0,
            }
        }
    }
}

wrap_life_span_handler! {
    struct HostLifeSpanHandler {}

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if let Some(url) = target_url {
                super::open_outside(&url.to_string());
            }
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else {
                return;
            };
            let handle = browser
                .host()
                .map(|host| handle_value(host.window_handle()))
                .unwrap_or_default();
            super::created(browser.clone(), handle);
        }
    }
}

#[cfg(windows)]
fn handle_value(handle: sys::cef_window_handle_t) -> u64 {
    handle.0 as usize as u64
}

#[cfg(not(windows))]
fn handle_value(handle: sys::cef_window_handle_t) -> u64 {
    handle as u64
}
