//! The keys that open fake PKGs. They are fetched once from the Hydra API
//! (`GET /emulators/ps4/pkg-keys`, no login) and kept in
//! `<userData>/ps4-pkg-keys.json` (the Electron app's file and shape:
//! `{"pkgDerivedKey3":{"modulus","privateExponent"},"fake":{…}}`, hex
//! strings), so extracting works offline afterwards.
//!
//! Neither the response nor the keys are ever logged: the network log only
//! shows the response's shape (`hydra_core::api`) and `Keys` prints nothing
//! of them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use hydra_core::api::{ApiError, HydraApi, Options};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::crypto::{Keys, RsaKey};
use super::info::{Error, ErrorCode};

const KEYS_FILE: &str = "ps4-pkg-keys.json";
const KEYS_PATH: &str = "/emulators/ps4/pkg-keys";

struct Context {
    user_data: PathBuf,
    api: Option<Arc<HydraApi>>,
}

static CONTEXT: OnceLock<Context> = OnceLock::new();
static CACHED: Mutex<Option<Arc<Keys>>> = Mutex::new(None);

/// Where the keys live and the API to fetch them from (the app's startup).
pub fn configure(user_data: PathBuf, api: Option<Arc<HydraApi>>) {
    let _ = CONTEXT.set(Context { user_data, api });
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RsaKeyFile {
    modulus: String,
    private_exponent: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeysFile {
    pkg_derived_key3: RsaKeyFile,
    fake: RsaKeyFile,
}

fn is_hex(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn rsa_key(value: &Value) -> Option<RsaKey> {
    let modulus = value.get("modulus")?.as_str().filter(|s| is_hex(s))?;
    let private_exponent = value
        .get("privateExponent")?
        .as_str()
        .filter(|s| is_hex(s))?;
    Some(RsaKey {
        modulus: modulus.to_string(),
        private_exponent: private_exponent.to_string(),
    })
}

fn parse(value: &Value) -> Option<Keys> {
    Some(Keys {
        pkg_derived_key3: rsa_key(value.get("pkgDerivedKey3")?)?,
        fake: rsa_key(value.get("fake")?)?,
    })
}

fn keys_file() -> Option<PathBuf> {
    CONTEXT.get().map(|c| c.user_data.join(KEYS_FILE))
}

fn read_stored() -> Option<Keys> {
    let contents = std::fs::read_to_string(keys_file()?).ok()?;
    parse(&serde_json::from_str::<Value>(&contents).ok()?)
}

fn cached() -> std::sync::MutexGuard<'static, Option<Arc<Keys>>> {
    CACHED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The next extraction fetches them again (bad keys).
pub fn forget() {
    *cached() = None;
    if let Some(path) = keys_file() {
        let _ = std::fs::remove_file(path);
    }
}

/// What a failed fetch is, without anything from the response body.
fn describe(error: &ApiError) -> String {
    match error {
        ApiError::Status { status, .. } => format!("status {status}"),
        ApiError::Network(_) => "network error".to_string(),
        _ => "request error".to_string(),
    }
}

/// The cached keys, else the stored file, else the API.
pub fn get() -> Result<Arc<Keys>, Error> {
    let mut guard = cached();
    if let Some(keys) = guard.as_ref() {
        return Ok(keys.clone());
    }
    if let Some(stored) = read_stored() {
        let keys = Arc::new(stored);
        *guard = Some(keys.clone());
        return Ok(keys);
    }
    let unavailable = || {
        Error::new(
            ErrorCode::KeysUnavailable,
            "The PS4 PKG keys could not be fetched",
        )
    };
    let api = CONTEXT
        .get()
        .and_then(|c| c.api.clone())
        .ok_or_else(unavailable)?;
    let fetched = match api.get(KEYS_PATH, &[], Options::public()) {
        Ok(value) => value,
        Err(error) => {
            log::error!("Could not fetch the PS4 PKG keys: {}", describe(&error));
            return Err(unavailable());
        }
    };
    let keys = parse(&fetched).ok_or_else(unavailable)?;
    let file = KeysFile {
        pkg_derived_key3: RsaKeyFile {
            modulus: keys.pkg_derived_key3.modulus.clone(),
            private_exponent: keys.pkg_derived_key3.private_exponent.clone(),
        },
        fake: RsaKeyFile {
            modulus: keys.fake.modulus.clone(),
            private_exponent: keys.fake.private_exponent.clone(),
        },
    };
    if let Some(path) = keys_file() {
        let written = serde_json::to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()));
        if let Err(error) = written {
            log::error!("Could not store the PS4 PKG keys: {error}");
        }
    }
    let keys = Arc::new(keys);
    *guard = Some(keys.clone());
    Ok(keys)
}
