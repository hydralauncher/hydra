//! The torrent service for the download manager: hydra-torrent's libtorrent
//! engine, started on the first request (port 5881 if it is free), each request bounded
//! by its timeout, stopped when the app quits. Also the network interface
//! binding.
//!
//! `HYDRA_TORRENT_DRY_RUN=1` (and any test run with
//! `HYDRA_LIBRARY_SYNC_DRY_RUN`) never starts the engine: requests are
//! logged and answered as if nothing ran (status null, no seeds), so a test
//! never downloads or seeds anything or reaches trackers and the DHT.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hydra_downloads::manager::TorrentBridge;
use serde_json::Value;

const DEFAULT_TORRENT_PORT: u16 = 5881;
/// The shortest timeout a request gets.
const MIN_REQUEST_TIMEOUT: Duration = Duration::from_millis(1000);

fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

/// The torrent engine stays off in tests.
pub fn dry_run() -> bool {
    flag("HYDRA_TORRENT_DRY_RUN") || flag("HYDRA_LIBRARY_SYNC_DRY_RUN")
}

/// The engine, started on the first request.
#[derive(Default)]
pub struct Engine {
    torrent: Mutex<Option<Arc<hydra_torrent::Torrent>>>,
}

impl Engine {
    fn engine(&self) -> Result<Arc<hydra_torrent::Torrent>, String> {
        let mut slot = self.torrent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(engine) = slot.as_ref() {
            return Ok(engine.clone());
        }
        let engine = Arc::new(hydra_torrent::Torrent::start(hydra_torrent::Options {
            port: DEFAULT_TORRENT_PORT,
            state_dir: hydra_db::paths::native_user_data().map(|dir| dir.join("torrents")),
            ..Default::default()
        })?);
        log::info!("[TorrentService] started, preferred port {DEFAULT_TORRENT_PORT}");
        *slot = Some(engine.clone());
        Ok(engine)
    }
}

impl TorrentBridge for Engine {
    fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let engine = self.engine()?;
        let (sender, receiver) = mpsc::channel();
        let method = method.to_string();
        std::thread::Builder::new()
            .name("torrent-request".into())
            .spawn(move || {
                let _ = sender.send(engine.request(&method, params));
            })
            .map_err(|e| e.to_string())?;
        receiver
            .recv_timeout(timeout.max(MIN_REQUEST_TIMEOUT))
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => "torrent_timeout".to_string(),
                mpsc::RecvTimeoutError::Disconnected => "torrent_shutdown".to_string(),
            })?
    }

    fn shutdown(&self) {
        let engine = self
            .torrent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        // the last handle stops the session (pending requests hold clones)
        if let Some(engine) = engine.and_then(|e| Arc::try_unwrap(e).ok()) {
            engine.shutdown();
        }
    }
}

/// The dry run's stand-in: logs and answers like an idle engine.
pub struct DryRun;

impl TorrentBridge for DryRun {
    fn request(&self, method: &str, params: Value, _: Duration) -> Result<Value, String> {
        // the 2-second status polls stay quiet
        if method == "action" {
            eprintln!("[torrent] dry run: {method} {params}");
        }
        if method == "torrent_files" {
            // HYDRA_DEV_TORRENT_FILES=<json>: a `torrent_files` response to answer
            // with (the file step without the network); else no peers
            let sample = std::env::var_os("HYDRA_DEV_TORRENT_FILES")
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
            eprintln!(
                "[torrent] dry run: torrent_files ({})",
                if sample.is_some() {
                    "HYDRA_DEV_TORRENT_FILES"
                } else {
                    "no metadata"
                }
            );
            return sample.ok_or_else(|| "metadata_timeout".to_string());
        }
        Ok(match method {
            "seed_status" => Value::Array(Vec::new()),
            _ => Value::Null,
        })
    }

    fn shutdown(&self) {}
}

/// The bridge the manager gets.
pub fn bridge() -> Arc<dyn TorrentBridge> {
    if dry_run() {
        eprintln!("[torrent] dry run: the torrent engine stays off");
        Arc::new(DryRun)
    } else {
        Arc::new(Engine::default())
    }
}

/// The network interface binding: "" for none, else the interface's
/// usable addresses (not internal, no IPv6 link-local) joined by commas,
/// else its name.
pub fn resolve_binding(name: Option<&str>) -> String {
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return String::new();
    };
    let usable: Vec<String> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|iface| iface.name == name && !iface.is_loopback())
        .map(|iface| iface.ip())
        .filter(|ip| match ip {
            std::net::IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) != 0xfe80,
            std::net::IpAddr::V4(_) => true,
        })
        .map(|ip| ip.to_string())
        .collect();
    if usable.is_empty() {
        name.to_string()
    } else {
        usable.join(",")
    }
}

/// The stored interface, resolved.
pub fn stored_binding(prefs: &serde_json::Map<String, Value>) -> String {
    resolve_binding(prefs.get("torrentNetworkInterface").and_then(Value::as_str))
}
