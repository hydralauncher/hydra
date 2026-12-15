use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use hydra_db::Db;
use tiny_http::{Header, Method, Request, Response, Server};

const SKIPPED_REQUEST_HEADERS: &[&str] = &[
    "host",
    "origin",
    "referer",
    "cookie",
    "connection",
    "content-length",
    "accept-encoding",
    "user-agent",
];

const SKIPPED_RESPONSE_HEADERS: &[&str] = &[
    "connection",
    "content-length",
    "transfer-encoding",
    "content-encoding",
    "set-cookie",
    "access-control-allow-origin",
    "access-control-allow-credentials",
];

pub type TokenProvider = Box<dyn Fn() -> Option<String> + Send + Sync>;

pub enum Auth {
    Token(String),
    Provider(TokenProvider),
    Stored(Mutex<StoredAuth>),
    Anonymous,
}

pub struct StoredAuth {
    access_token: String,
    refresh_token: String,
    expires_at_ms: u128,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default()
}

fn api_url() -> String {
    std::env::var("MAIN_VITE_API_URL")
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| env!("HYDRA_BUILD_MAIN_VITE_API_URL").to_string())
        .trim_end_matches('/')
        .to_string()
}

fn http_client() -> reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let _ = rustls::crypto::ring::default_provider().install_default();
            reqwest::blocking::Client::builder()
                .user_agent(concat!("Hydra Launcher v", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("HTTP client")
        })
        .clone()
}

pub struct Session {
    auth: Auth,
    api_base: String,
    pub source: String,
}

impl Session {
    pub fn load() -> Session {
        let api_base = api_url();

        if let Ok(token) = std::env::var("HYDRA_ACCESS_TOKEN") {
            return Session {
                auth: Auth::Token(token),
                api_base,
                source: "HYDRA_ACCESS_TOKEN".into(),
            };
        }

        let Some(user_data) = hydra_db::paths::native_user_data() else {
            return Session::anonymous(api_base, "no user data folder");
        };
        let db_dir = user_data.join(hydra_db::paths::database_name(&api_base));
        if !db_dir.join("CURRENT").exists() {
            return Session::anonymous(api_base, "Hydra has no database here yet");
        }

        match stored_auth(&db_dir) {
            Some(auth) => Session {
                auth: Auth::Stored(Mutex::new(auth)),
                api_base,
                source: format!("session read from {}", db_dir.display()),
            },
            None => Session::anonymous(api_base, "signed out in Hydra"),
        }
    }

    pub fn from_provider(api_base: &str, provider: TokenProvider) -> Session {
        Session {
            auth: Auth::Provider(provider),
            api_base: api_base.trim_end_matches('/').to_string(),
            source: "the app's session".into(),
        }
    }

    fn anonymous(api_base: String, why: &str) -> Session {
        Session {
            auth: Auth::Anonymous,
            api_base,
            source: format!("anonymous ({why})"),
        }
    }

    pub fn is_signed_in(&self) -> bool {
        !matches!(self.auth, Auth::Anonymous)
    }

    fn bearer(&self) -> Option<String> {
        match &self.auth {
            Auth::Token(token) => Some(token.clone()),
            Auth::Provider(provider) => provider(),
            Auth::Stored(stored) => {
                let mut stored = stored.lock().ok()?;
                if stored.expires_at_ms <= now_ms() {
                    self.renew(&mut stored);
                }
                Some(stored.access_token.clone()).filter(|t| !t.is_empty())
            }
            Auth::Anonymous => None,
        }
    }

    fn renew(&self, stored: &mut StoredAuth) {
        let response = http_client()
            .post(format!("{}/auth/refresh", self.api_base))
            .json(&serde_json::json!({ "refreshToken": stored.refresh_token }))
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json::<serde_json::Value>());
        match response {
            Ok(body) => {
                stored.access_token = body["accessToken"].as_str().unwrap_or_default().to_string();
                let expires_in = body["expiresIn"].as_f64().unwrap_or(0.0);
                stored.expires_at_ms = now_ms() + (expires_in * 1000.0) as u128 - 60_000;
            }
            Err(e) => {
                log::warn!("profile server: token refresh failed: {e}");
                eprintln!("session: token refresh failed: {e}");
            }
        }
    }

    pub fn api_base(&self) -> &str {
        &self.api_base
    }
}

fn stored_auth(db_dir: &Path) -> Option<StoredAuth> {
    let copy = std::env::temp_dir().join(format!("hydra-profile-poc-db-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&copy);
    std::fs::create_dir_all(&copy).ok()?;
    for entry in std::fs::read_dir(db_dir).ok()?.flatten() {
        let name = entry.file_name();
        if name == "LOCK" || !entry.path().is_file() {
            continue;
        }
        std::fs::copy(entry.path(), copy.join(&name)).ok()?;
    }
    let auth: Option<serde_json::Value> = Db::open(&copy).ok()?.get(hydra_db::keys::AUTH);
    let _ = std::fs::remove_dir_all(&copy);
    let auth = auth?;
    let refresh_token = auth.get("refreshToken")?.as_str()?.to_string();
    if refresh_token.is_empty() {
        return None;
    }
    Some(StoredAuth {
        access_token: auth["accessToken"].as_str().unwrap_or_default().to_string(),
        refresh_token,
        expires_at_ms: auth["tokenExpirationTimestamp"].as_f64().unwrap_or(0.0) as u128,
    })
}

pub fn dist_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HYDRA_PROFILE_DIST") {
        return PathBuf::from(dir);
    }
    if let Some(bundled) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("profile-web")))
        .filter(|dir| dir.join("embed.html").exists())
    {
        return bundled;
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist-embed")
}

pub struct ProfileServer {
    pub addr: SocketAddr,
}

impl ProfileServer {
    pub fn start(dist: PathBuf, session: Session) -> std::io::Result<ProfileServer> {
        if !dist.join("embed.html").exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!(
                    "{} has no embed.html: run `yarn build:embed` in web/",
                    dist.display()
                ),
            ));
        }
        let server = Server::http("127.0.0.1:0").map_err(std::io::Error::other)?;
        let addr = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| std::io::Error::other("no TCP address"))?;
        let server = Arc::new(server);
        let shared = Arc::new((dist, session));
        for _ in 0..8 {
            let server = server.clone();
            let shared = shared.clone();
            std::thread::spawn(move || {
                for request in server.incoming_requests() {
                    handle(request, &shared.0, &shared.1);
                }
            });
        }
        Ok(ProfileServer { addr })
    }

    pub fn url(&self, renderer: &str, path: &str, language: &str) -> String {
        format!(
            "http://{}{}?renderer={renderer}&lang={language}",
            self.addr, path
        )
    }
}

fn handle(request: Request, dist: &Path, session: &Session) {
    let url = request.url().to_string();
    let result = if let Some(rest) = url.strip_prefix("/api/") {
        proxy(request, &format!("{}/{rest}", session.api_base), session)
    } else {
        serve_file(request, dist, &url)
    };
    if let Err(e) = result {
        log::warn!("profile server: {url}: {e}");
    }
}

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn proxy(mut request: Request, target: &str, session: &Session) -> std::io::Result<()> {
    let method = reqwest::Method::from_bytes(request.method().as_str().as_bytes())
        .unwrap_or(reqwest::Method::GET);
    let mut outgoing = http_client().request(method, target);
    let mut has_authorization = false;
    for h in request.headers() {
        let name = h.field.as_str().as_str().to_ascii_lowercase();
        if SKIPPED_REQUEST_HEADERS.contains(&name.as_str()) {
            continue;
        }
        has_authorization |= name == "authorization";
        outgoing = outgoing.header(name, h.value.as_str());
    }
    if !has_authorization && let Some(token) = session.bearer() {
        outgoing = outgoing.bearer_auth(token);
    }
    if !matches!(request.method(), Method::Get | Method::Head) {
        let mut body = Vec::new();
        request.as_reader().read_to_end(&mut body)?;
        outgoing = outgoing.body(body);
    }

    match outgoing.send() {
        Ok(upstream) => {
            let status = upstream.status().as_u16();
            let headers: Vec<Header> = upstream
                .headers()
                .iter()
                .filter(|(name, _)| !SKIPPED_RESPONSE_HEADERS.contains(&name.as_str()))
                .filter_map(|(name, value)| header(name.as_str(), value.to_str().ok()?))
                .collect();
            let body = upstream.bytes().map_err(std::io::Error::other)?;
            let mut response = Response::from_data(body.to_vec()).with_status_code(status);
            for h in headers {
                response.add_header(h);
            }
            request.respond(response)
        }
        Err(e) => request.respond(
            Response::from_string(format!("{{\"message\":\"{e}\"}}"))
                .with_status_code(502)
                .with_header(header("Content-Type", "application/json").unwrap()),
        ),
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("")
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn serve_file(request: Request, dist: &Path, url: &str) -> std::io::Result<()> {
    let path = url.split(['?', '#']).next().unwrap_or("/");
    let relative = path.trim_start_matches('/');
    let candidate = (!relative.split('/').any(|part| part == ".."))
        .then(|| dist.join(relative))
        .filter(|p| p.is_file());
    let file = candidate.unwrap_or_else(|| dist.join("embed.html"));
    let data = std::fs::read(&file)?;
    let cache = if relative.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let response = Response::from_data(data)
        .with_header(header("Content-Type", content_type(&file)).unwrap())
        .with_header(header("Cache-Control", cache).unwrap());
    request.respond(response)
}
