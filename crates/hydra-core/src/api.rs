//! Hydra API client: the base URL, `User-Agent`, bearer token, refresh rule
//! (refresh when the stored expiration has passed; expirations are saved 5
//! minutes early) and sign-out on 401. Blocking: call it from worker threads
//! only.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hydra_db::{Db, keys};
use reqwest::Method;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};

use crate::api_rows::Rows;
use crate::{config, log_payload};

/// A dev-only stand-in for some API calls (`HYDRA_SCREENSHOTS_MOCK`): given
/// the method, the path (with its query) and the body, it answers the call
/// from memory, or returns None to let it go out.
pub type MockResponder =
    dyn Fn(&str, &str, Option<&Value>) -> Option<Result<Value, ApiError>> + Send + Sync;

static MOCK: std::sync::OnceLock<Box<MockResponder>> = std::sync::OnceLock::new();

/// Installs the dev mock (once per process).
pub fn set_mock(responder: Box<MockResponder>) {
    let _ = MOCK.set(responder);
}

fn mocked(method: &str, path: &str, body: Option<&Value>) -> Option<Result<Value, ApiError>> {
    if let Some(answer) = crate::collections_dev::answer(method, path, body) {
        return Some(answer);
    }
    // test mode: a write that reaches other people, or an account write
    // only a press sends, never goes out
    if crate::test_mode::social_write_blocked(method, path)
        || crate::test_mode::pressed_write_blocked(method, path)
    {
        return Some(Err(ApiError::Network(format!(
            "test mode: blocked {method} {path}"
        ))));
    }
    if let Some(answer) = crate::dry_run::souvenir_write(method, path) {
        return Some(Ok(answer));
    }
    let answer = MOCK.get()?(method, path, body)?;
    log::info!(target: "api", "[mock] {method} {path}");
    Some(answer)
}

/// axios's query encoding: `encodeURIComponent`, then `:` `$` `,` `[` `]`
/// back as they are and a space as `+`. The API sits behind an edge cache
/// keyed on the raw URL (`max-age=300`): a GET must go out byte for byte as
/// the other Hydra clients (axios) send it, or they read different cache
/// entries (Home's Trending came back in two orders minutes apart).
pub fn axios_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')'
            | b':'
            | b'$'
            | b','
            | b'['
            | b']' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `path` with axios's serialization of `query` after its own query
/// (`key=value` pairs through [`axios_encode`], joined by `&`, in order).
fn path_with_query(path: &str, query: &[(&str, String)]) -> Result<String, ApiError> {
    let url = reqwest::Url::parse(&format!("http://q{path}"))
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let mut parts: Vec<String> = url
        .query()
        .filter(|q| !q.is_empty())
        .map(str::to_string)
        .into_iter()
        .collect();
    parts.extend(
        query
            .iter()
            .map(|(k, v)| format!("{}={}", axios_encode(k), axios_encode(v))),
    );
    let mut out = url.path().to_string();
    if !parts.is_empty() {
        out.push('?');
        out.push_str(&parts.join("&"));
    }
    Ok(out)
}

const EXPIRATION_OFFSET_MS: i64 = 5 * 60 * 1000;
const AUTH_REFRESH_TIMEOUT: Duration = Duration::from_secs(20);
const LARGE_DOCUMENT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone)]
pub enum ApiError {
    /// Signed out, for a call that needs a session.
    NotLoggedIn,
    /// The API answered with an error status (body kept for `code`/`message`).
    Status {
        status: u16,
        body: Option<Value>,
    },
    Network(String),
}

impl ApiError {
    /// The API's error code (`{ code, message }` bodies), when there is one.
    pub fn code(&self) -> Option<&str> {
        match self {
            ApiError::Status {
                body: Some(body), ..
            } => body.get("code").and_then(Value::as_str),
            _ => None,
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::NotLoggedIn => f.write_str("user not logged in"),
            ApiError::Status { status, body } => match body
                .as_ref()
                .and_then(|b| Some((b.get("code")?.as_str()?, b.get("message")?.as_str()?)))
            {
                // The API's code and message, then the status (what the
                // analytics read for `error_code`)
                Some((code, message)) => {
                    write!(f, "Request failed with {code} {message} (status {status})")
                }
                None => write!(f, "Request failed with status code {status}"),
            },
            ApiError::Network(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ApiError {}

/// The JSON text of `body`, gzipped. `None` if encoding fails, so the caller
/// can send it plain.
fn gzip_json(body: &Value) -> Option<Vec<u8>> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    serde_json::to_writer(&mut encoder, body).ok()?;
    encoder.finish().ok()
}

fn with_body(
    builder: reqwest::blocking::RequestBuilder,
    body: &Value,
) -> reqwest::blocking::RequestBuilder {
    if body.is_null() {
        builder
    } else {
        builder.json(body)
    }
}

#[derive(Clone, Default)]
struct UserAuth {
    auth_token: String,
    refresh_token: String,
    expiration_timestamp: i64,
}

/// Per-request options.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub needs_auth: bool,
    pub timeout: Option<Duration>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            needs_auth: true,
            timeout: None,
        }
    }
}

impl Options {
    pub fn public() -> Self {
        Options {
            needs_auth: false,
            timeout: None,
        }
    }
}

pub struct HydraApi {
    client: Client,
    base: String,
    db: Arc<Db>,
    auth: Mutex<UserAuth>,
    /// Called after a 401 cleared the session.
    on_sign_out: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Bumped on every sign-in and sign-out, so work started for one session
    /// can tell it is stale.
    generation: AtomicU64,
    /// Callers that find the token expired at the same time share one
    /// POST /auth/refresh instead of sending one each.
    refreshing: Mutex<()>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// `GET /profile/me` without the WorkWonders token: the API skips its
/// authorize call (about 10 ms instead of up to 300). Nothing here reads the
/// token from this answer; `GET /profile/workwonders-token` has it. An API
/// without the option ignores the parameter.
pub fn me_query() -> [(&'static str, String); 1] {
    [("includeWorkwondersJwt", "false".to_string())]
}

impl HydraApi {
    /// The base URL, `User-Agent`, and the stored session.
    pub fn new(db: Arc<Db>, client: Client) -> Self {
        let api = HydraApi {
            client,
            base: config::api_url().trim_end_matches('/').to_string(),
            db,
            auth: Mutex::new(UserAuth::default()),
            on_sign_out: Mutex::new(None),
            generation: AtomicU64::new(0),
            refreshing: Mutex::new(()),
        };
        api.reload_auth();
        api
    }

    pub fn user_agent() -> String {
        format!("Hydra Launcher v{}", config::app_version())
    }

    /// Reads the stored `auth` session again (after sign-in wrote it).
    pub fn reload_auth(&self) {
        let stored: Option<Value> = self.db.get(keys::AUTH);
        let field = |name: &str| stored.as_ref().and_then(|a| a.get(name)).cloned();
        let auth = UserAuth {
            auth_token: field("accessToken")
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
            refresh_token: field("refreshToken")
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
            expiration_timestamp: field("tokenExpirationTimestamp")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i64,
        };
        if let Ok(mut current) = self.auth.lock() {
            *current = auth;
        }
    }

    pub fn set_on_sign_out(&self, callback: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.on_sign_out.lock() {
            *slot = Some(Box::new(callback));
        }
    }

    /// The session's generation; compare with
    /// [`HydraApi::is_generation_current`].
    pub fn auth_generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn is_generation_current(&self, generation: u64) -> bool {
        self.auth_generation() == generation
    }

    pub fn is_logged_in(&self) -> bool {
        if crate::collections_dev::signed_out() {
            return false;
        }
        self.auth
            .lock()
            .map(|a| !a.auth_token.is_empty())
            .unwrap_or(false)
    }

    /// The auth window's redirect signed in: store the session.
    pub fn sign_in(&self, access_token: &str, refresh_token: &str, expires_in_seconds: f64) {
        let expiration = now_ms() + (expires_in_seconds * 1000.0) as i64 - EXPIRATION_OFFSET_MS;
        let _ = self.db.put(
            keys::AUTH,
            &json!({
                "accessToken": access_token,
                "refreshToken": refresh_token,
                "tokenExpirationTimestamp": expiration,
            }),
        );
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.reload_auth();
    }

    /// A fresh access token (the auth site's update-email / update-password
    /// pages take it).
    pub fn fresh_access_token(&self) -> Result<String, ApiError> {
        self.refresh_token()?;
        Ok(self
            .auth
            .lock()
            .map(|a| a.auth_token.clone())
            .unwrap_or_default())
    }

    pub fn valid_access_token(&self) -> Option<String> {
        self.validate(Options::default()).ok()?;
        self.auth
            .lock()
            .ok()
            .map(|a| a.auth_token.clone())
            .filter(|token| !token.is_empty())
    }

    /// Local half of sign-out: forget the session.
    pub fn clear_session(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut auth) = self.auth.lock() {
            *auth = UserAuth::default();
        }
        let _ = self.db.delete(keys::AUTH);
        let _ = self.db.delete(keys::USER);
    }

    fn refresh_token(&self) -> Result<(), ApiError> {
        let refresh = self
            .auth
            .lock()
            .map(|a| a.refresh_token.clone())
            .unwrap_or_default();
        let request_body = json!({ "refreshToken": refresh });
        let call = Call::new("post", "/auth/refresh", Some(&request_body));
        call.log_request();
        let response = self
            .client
            .post(format!("{}/auth/refresh", self.base))
            .header("User-Agent", Self::user_agent())
            .json(&request_body)
            .timeout(AUTH_REFRESH_TIMEOUT)
            .send()
            .map_err(|e| call.network_error(&e))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let body: Option<Value> = response.json().ok();
            call.log_response(status, body.as_ref());
            return Err(ApiError::Status { status, body });
        }
        let body: Value = response.json().map_err(|e| call.network_error(&e))?;
        call.log_response(status, Some(&body));
        let access = body
            .get("accessToken")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let expires_in = body.get("expiresIn").and_then(Value::as_f64).unwrap_or(0.0);
        let expiration = now_ms() + (expires_in * 1000.0) as i64 - EXPIRATION_OFFSET_MS;
        if let Ok(mut auth) = self.auth.lock() {
            auth.auth_token = access.clone();
            auth.expiration_timestamp = expiration;
        }
        log::info!(target: "network", "Token refreshed. New expiration: {expiration}");
        let mut stored: Value = self.db.get(keys::AUTH).unwrap_or_else(|| json!({}));
        if let Some(obj) = stored.as_object_mut() {
            obj.insert("accessToken".into(), Value::String(access));
            obj.insert("tokenExpirationTimestamp".into(), Value::from(expiration));
        }
        let _ = self.db.put(keys::AUTH, &stored);
        Ok(())
    }

    fn handle_unauthorized(&self, error: &ApiError) {
        if let ApiError::Status { status: 401, body } = error {
            log::error!(
                target: "network",
                "401 - Current credentials: {{\"credentials\":\"[REDACTED]\",\"response\":{}}}",
                body.as_ref()
                    .map(log_payload::sanitized)
                    .unwrap_or_else(|| "null".into())
            );
            self.clear_session();
            if let Ok(callback) = self.on_sign_out.lock()
                && let Some(callback) = callback.as_ref()
            {
                callback();
            }
        }
    }

    /// Logged in, and a fresh token.
    fn validate(&self, options: Options) -> Result<(), ApiError> {
        if !options.needs_auth {
            return Ok(());
        }
        if !self.is_logged_in() {
            return Err(ApiError::NotLoggedIn);
        }
        let expired = || {
            self.auth
                .lock()
                .map(|a| a.expiration_timestamp < now_ms())
                .unwrap_or(true)
        };
        if !expired() {
            return Ok(());
        }
        // One refresh at a time; whoever waited finds the new token.
        let _refreshing = self.refreshing.lock().unwrap_or_else(|e| e.into_inner());
        // the refresh this caller waited for failed and signed out
        if !self.is_logged_in() {
            return Err(ApiError::NotLoggedIn);
        }
        if expired()
            && let Err(error) = self.refresh_token()
        {
            self.handle_unauthorized(&error);
            return Err(error);
        }
        Ok(())
    }

    fn request(&self, method: Method, path: &str, options: Options) -> RequestBuilder {
        let token = self
            .auth
            .lock()
            .map(|a| a.auth_token.clone())
            .unwrap_or_default();
        let mut builder = self
            .client
            .request(method, format!("{}{}", self.base, path))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {token}"));
        if let Some(timeout) = options.timeout {
            builder = builder.timeout(timeout);
        }
        builder
    }

    fn send(
        &self,
        call: Call<'_>,
        builder: RequestBuilder,
        options: Options,
    ) -> Result<Value, ApiError> {
        let _slot = crate::api_gate::acquire();
        let (status, text) = Self::exchange(&call, builder)?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        drop(text);
        self.answered(&call, status, body, options)
    }

    fn exchange(call: &Call<'_>, builder: RequestBuilder) -> Result<(u16, String), ApiError> {
        call.log_request();
        let response = builder.send().map_err(|e| call.network_error(&e))?;
        let status = response.status().as_u16();
        let text = response.text().map_err(|e| call.network_error(&e))?;
        Ok((status, text))
    }

    fn answered(
        &self,
        call: &Call<'_>,
        status: u16,
        body: Option<Value>,
        options: Options,
    ) -> Result<Value, ApiError> {
        call.log_response(status, body.as_ref());
        if (200..300).contains(&status) {
            return Ok(body.unwrap_or(Value::Null));
        }
        let error = ApiError::Status { status, body };
        if options.needs_auth {
            self.handle_unauthorized(&error);
        }
        Err(error)
    }

    pub fn get(
        &self,
        path: &str,
        query: &[(&str, String)],
        options: Options,
    ) -> Result<Value, ApiError> {
        self.validate(options)?;
        let path = if query.is_empty() {
            path.to_string()
        } else {
            path_with_query(path, query)?
        };
        if let Some(answer) = mocked("get", &path, None) {
            return answer;
        }
        let builder = self.request(Method::GET, &path, options);
        self.send(Call::new("get", &path, None), builder, options)
    }

    pub fn get_rows(
        &self,
        path: &str,
        query: &[(&str, String)],
        options: Options,
    ) -> Result<Rows, ApiError> {
        self.validate(options)?;
        let path = path_with_query(path, query)?;
        if let Some(answer) = mocked("get", &path, None) {
            return answer.map(|answer| Rows::parse(&answer.to_string()));
        }
        let builder = self.request(Method::GET, &path, options);
        let call = Call::new("get", &path, None);
        let _slot = crate::api_gate::acquire();
        let (status, text) = Self::exchange(&call, builder)?;
        if (200..300).contains(&status) && call.summarize_body() {
            let rows = Rows::parse(&text);
            if let Some(shape) = rows.summary() {
                call.log_answer(status, None, Some(shape));
                return Ok(rows);
            }
        }
        let body: Option<Value> = serde_json::from_str(&text).ok();
        self.answered(&call, status, body, options)
            .map(|body| Rows::parse(&body.to_string()))
    }

    /// `body` Null sends no body.
    pub fn post(&self, path: &str, body: &Value, options: Options) -> Result<Value, ApiError> {
        self.validate(options)?;
        if let Some(answer) = mocked("post", path, Some(body)) {
            return answer;
        }
        let builder = with_body(self.request(Method::POST, path, options), body);
        self.send(Call::new("post", path, Some(body)), builder, options)
    }

    pub fn put(&self, path: &str, body: &Value, options: Options) -> Result<Value, ApiError> {
        self.validate(options)?;
        if let Some(answer) = mocked("put", path, Some(body)) {
            return answer;
        }
        let builder = with_body(self.request(Method::PUT, path, options), body);
        self.send(Call::new("put", path, Some(body)), builder, options)
    }

    /// `put` with the JSON body gzipped (`Content-Encoding: gzip`), for routes
    /// that take large documents. Falls back to plain JSON if encoding fails.
    pub fn put_gzip(&self, path: &str, body: &Value, options: Options) -> Result<Value, ApiError> {
        self.send_gzip(
            Call::new("put", path, Some(body)),
            Method::PUT,
            body,
            options,
        )
    }

    /// `post` with the JSON body gzipped, as [`Self::put_gzip`]. The body is
    /// not logged.
    pub fn post_gzip(&self, path: &str, body: &Value, options: Options) -> Result<Value, ApiError> {
        self.send_gzip(Call::new("post", path, None), Method::POST, body, options)
    }

    fn send_gzip(
        &self,
        call: Call<'_>,
        method: Method,
        body: &Value,
        options: Options,
    ) -> Result<Value, ApiError> {
        self.validate(options)?;
        if let Some(answer) = mocked(call.method, call.path, Some(body)) {
            return answer;
        }
        let builder = self.request(method, call.path, options);
        let builder = match gzip_json(body) {
            Some(bytes) => builder
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .header(reqwest::header::CONTENT_ENCODING, "gzip")
                .body(bytes),
            None => with_body(builder, body),
        };
        self.send(call, builder, options)
    }

    pub fn patch(&self, path: &str, body: &Value, options: Options) -> Result<Value, ApiError> {
        self.validate(options)?;
        if let Some(answer) = mocked("patch", path, Some(body)) {
            return answer;
        }
        let builder = with_body(self.request(Method::PATCH, path, options), body);
        self.send(Call::new("patch", path, Some(body)), builder, options)
    }

    pub fn delete(&self, path: &str, options: Options) -> Result<Value, ApiError> {
        self.validate(options)?;
        if let Some(answer) = mocked("delete", path, None) {
            return answer;
        }
        let builder = self.request(Method::DELETE, path, options);
        self.send(Call::new("delete", path, None), builder, options)
    }

    /// A GET's body and one of its response headers (`x-hydra-cache` on the
    /// artwork pages).
    pub fn get_with_header(
        &self,
        path: &str,
        query: &[(&str, String)],
        header: &str,
        options: Options,
    ) -> Result<(Value, Option<String>), ApiError> {
        self.validate(options)?;
        let path = path_with_query(path, query)?;
        if let Some(answer) = mocked("get", &path, None) {
            return answer.map(|body| (body, None));
        }
        let builder = self.request(Method::GET, &path, options);
        let call = Call::new("get", &path, None);
        let _slot = crate::api_gate::acquire();
        call.log_request();
        let response = builder.send().map_err(|e| call.network_error(&e))?;
        let status = response.status().as_u16();
        let value = response
            .headers()
            .get(header)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let text = response.text().map_err(|e| call.network_error(&e))?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        call.log_response(status, body.as_ref());
        if (200..300).contains(&status) {
            return Ok((body.unwrap_or(Value::Null), value));
        }
        let error = ApiError::Status { status, body };
        if options.needs_auth {
            self.handle_unauthorized(&error);
        }
        Err(error)
    }

    /// A GET with `If-None-Match`: the body and its ETag, or `NotModified` on
    /// a 304.
    pub fn get_conditional(
        &self,
        path: &str,
        query: &[(&str, String)],
        if_none_match: Option<&str>,
        options: Options,
    ) -> Result<Conditional, ApiError> {
        self.validate(options)?;
        let path = path_with_query(path, query)?;
        let mut builder = self.request(Method::GET, &path, options);
        if let Some(etag) = if_none_match {
            builder = builder.header("If-None-Match", etag);
        }
        let call = Call::new("get", &path, None);
        let _slot = crate::api_gate::acquire();
        call.log_request();
        let response = builder.send().map_err(|e| call.network_error(&e))?;
        let status = response.status().as_u16();
        if status == 304 {
            call.log_response(status, None);
            return Ok(Conditional::NotModified);
        }
        let etag = response
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let text = response.text().map_err(|e| call.network_error(&e))?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        call.log_response(status, body.as_ref());
        if (200..300).contains(&status) {
            return Ok(Conditional::Fresh {
                body: body.unwrap_or(Value::Null),
                etag,
            });
        }
        let error = ApiError::Status { status, body };
        if options.needs_auth {
            self.handle_unauthorized(&error);
        }
        Err(error)
    }

    /// A public GET of a large document: its bytes and its ETag. None when it
    /// still has the ETag `if_none_match`.
    pub fn get_bytes_conditional(
        &self,
        path: &str,
        if_none_match: Option<&str>,
    ) -> Result<Option<(Vec<u8>, Option<String>)>, ApiError> {
        let options = Options {
            needs_auth: false,
            timeout: Some(LARGE_DOCUMENT_TIMEOUT),
        };
        let mut builder = self.request(Method::GET, path, options);
        if let Some(etag) = if_none_match {
            builder = builder.header(reqwest::header::IF_NONE_MATCH, etag);
        }
        let call = Call::new("get", path, None);
        let _slot = crate::api_gate::acquire();
        call.log_request();
        let response = builder.send().map_err(|e| call.network_error(&e))?;
        let status = response.status().as_u16();
        call.log_response(status, None);
        if status == 304 {
            return Ok(None);
        }
        if !(200..300).contains(&status) {
            let body = response.json().ok();
            return Err(ApiError::Status { status, body });
        }
        let etag = response
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = response.bytes().map_err(|e| call.network_error(&e))?;
        Ok(Some((bytes.to_vec(), etag)))
    }

    /// The signed-in account (the API URL and the token's `userId` claim),
    /// or None when signed out.
    pub fn auth_context(&self) -> Option<AuthContext> {
        let token = self.auth.lock().ok()?.auth_token.clone();
        if token.is_empty() {
            return None;
        }
        let payload = crate::realtime::base64url_decode(token.split('.').nth(1)?)?;
        let claims: Value = serde_json::from_slice(&payload).ok()?;
        let user_id = claims.get("userId").and_then(Value::as_str)?.to_string();
        Some(AuthContext {
            environment: self.base.clone(),
            user_id,
        })
    }

    /// `post`, keeping a failed response's `Retry-After` (seconds, as ms):
    /// the screenshot upload honors it for rate limits and moderation waits.
    pub fn post_with_retry_after(
        &self,
        path: &str,
        body: &Value,
        options: Options,
    ) -> Result<Value, (ApiError, Option<u64>)> {
        self.validate(options).map_err(|e| (e, None))?;
        if crate::test_mode::social_write_blocked("post", path)
            || crate::test_mode::pressed_write_blocked("post", path)
        {
            return Err((
                ApiError::Network(format!("test mode: blocked post {path}")),
                None,
            ));
        }
        let builder = with_body(self.request(Method::POST, path, options), body);
        let call = Call::new("post", path, Some(body));
        let _slot = crate::api_gate::acquire();
        call.log_request();
        let response = builder.send().map_err(|e| (call.network_error(&e), None))?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .map(|seconds| (seconds * 1000.0) as u64);
        let text = response
            .text()
            .map_err(|e| (call.network_error(&e), None))?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        call.log_response(status, body.as_ref());
        if (200..300).contains(&status) {
            return Ok(body.unwrap_or(Value::Null));
        }
        let error = ApiError::Status { status, body };
        if options.needs_auth {
            self.handle_unauthorized(&error);
        }
        Err((error, retry_after))
    }
}

/// One request as the network log sees it.
struct Call<'a> {
    method: &'static str,
    path: &'a str,
    data: Option<&'a Value>,
}

impl<'a> Call<'a> {
    fn new(method: &'static str, path: &'a str, data: Option<&'a Value>) -> Self {
        Call { method, path, data }
    }

    fn data(&self) -> String {
        self.data
            .filter(|d| !d.is_null())
            .map(log_payload::sanitized)
            .unwrap_or_else(|| "null".into())
    }

    /// The account library pages, the Epic connection/import calls, the
    /// PS4 PKG keys and the download sources only log their shape.
    fn summarize_body(&self) -> bool {
        let path = self.path.split('?').next().unwrap_or_default();
        path.starts_with("/profile/integrations/epic")
            || path.starts_with("/profile/games/epic/")
            || (self.method == "get" && path.starts_with("/profile/games"))
            || path == "/emulators/ps4/pkg-keys"
            || path == "/profile/download-sources"
    }

    fn log_request(&self) {
        log::info!(target: "network", " ---- REQUEST -----");
        log::info!(
            target: "network",
            "{} {} {{\"params\":null,\"data\":{}}}",
            self.method,
            log_payload::redact_url(self.path),
            self.data()
        );
    }

    fn log_response(&self, status: u16, body: Option<&Value>) {
        self.log_answer(status, body, None);
    }

    fn log_answer(&self, status: u16, body: Option<&Value>, summary: Option<String>) {
        let path = log_payload::redact_url(self.path);
        if (200..400).contains(&status) {
            let shown = summary.unwrap_or_else(|| match body {
                None => "null".to_string(),
                Some(body) if self.summarize_body() => log_payload::summarized(body),
                Some(body) => log_payload::sanitized(body),
            });
            log::info!(target: "network", " ---- RESPONSE -----");
            log::info!(target: "network", "{status} {} {path} {shown}", self.method);
            return;
        }
        log::error!(target: "network", " ---- RESPONSE ERROR -----");
        log::error!(
            target: "network",
            "{} {} {path} {{\"headers\":{{\"Authorization\":\"[REDACTED]\"}},\"data\":{}}}",
            self.method,
            config::api_url(),
            self.data()
        );
        log::error!(
            target: "network",
            "Response error: {status} {}",
            body.map(log_payload::sanitized).unwrap_or_else(|| "null".into())
        );
    }

    /// Only the error class and a known code, never the message (it can
    /// carry URLs and credentials).
    fn network_error(&self, error: &reqwest::Error) -> ApiError {
        let code = if error.is_timeout() {
            Some("ECONNABORTED")
        } else if error.is_connect() {
            Some("ERR_NETWORK")
        } else {
            None
        };
        log::error!(target: "network", " ---- RESPONSE ERROR -----");
        match code {
            Some(code) => log::error!(
                target: "network",
                "Request error: {{\"name\":\"AxiosError\",\"code\":\"{code}\"}} ({} {})",
                self.method,
                log_payload::redact_url(self.path)
            ),
            None => log::error!(
                target: "network",
                "Request error: {{\"name\":\"Error\"}} ({} {})",
                self.method,
                log_payload::redact_url(self.path)
            ),
        }
        ApiError::Network(error.to_string())
    }
}

/// A conditional GET's answer.
#[derive(Debug, Clone)]
pub enum Conditional {
    NotModified,
    Fresh { body: Value, etag: Option<String> },
}

/// An account on an API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthContext {
    pub environment: String,
    pub user_id: String,
}
