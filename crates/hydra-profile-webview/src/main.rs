use std::time::Instant;

use hydra_profile_web::{ProfileServer, Session, dist_dir};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

enum UserEvent {
    Ready,
}

fn renderer_name() -> &'static str {
    if cfg!(windows) {
        "webview2"
    } else if cfg!(target_os = "macos") {
        "wkwebview"
    } else {
        "webkitgtk"
    }
}

fn main() {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let user = args
        .iter()
        .position(|a| a == "--user")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "me".into());
    let language = args
        .iter()
        .position(|a| a == "--lang")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "pt-BR".into());

    let session = Session::load();
    eprintln!("session: {}", session.source);
    eprintln!("api: {}", session.api_base());
    let server = match ProfileServer::start(dist_dir(), session) {
        Ok(server) => server,
        Err(e) => {
            eprintln!("hydra-profile-webview: {e}");
            std::process::exit(1);
        }
    };
    let url = server.url(renderer_name(), &format!("/profile/{user}"), &language);
    eprintln!("url: {url}");

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(format!("Hydra profile · {}", renderer_name()))
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(800.0, 600.0))
        .build(&event_loop)
        .expect("window");

    let builder = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((18, 18, 18, 255))
        .with_devtools(true)
        .with_ipc_handler(move |request| {
            let body = request.body();
            match serde_json::from_str::<serde_json::Value>(body) {
                Ok(message) if message["type"] == "ready" => {
                    let _ = proxy.send_event(UserEvent::Ready);
                }
                Ok(message) if message["type"] == "navigate" => {
                    eprintln!("host: the page asked to open {}", message["path"]);
                }
                _ => eprintln!("host: {body}"),
            }
        });

    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window).expect("webview");
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder
            .build_gtk(window.default_vbox().unwrap())
            .expect("webview")
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _ = &webview;
        match event {
            Event::NewEvents(StartCause::Init) => {
                eprintln!("window: {} ms", started.elapsed().as_millis());
            }
            Event::UserEvent(UserEvent::Ready) => {
                eprintln!("profile ready: {} ms", started.elapsed().as_millis());
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
