//! Hydra's secrets, encrypted in Chromium's OSCrypt layouts. The Electron
//! app's `safeStorage` writes the same layouts, so Hydra reads its values.
//!
//! - Windows: DPAPI for the current user (CryptProtectData), stored as the
//!   bare blob: Chromium's layout before "v10", which the Electron app reads
//!   too. The Electron app's values ("v10": AES-256-GCM under the key its
//!   `Local State` keeps DPAPI-protected) are opened with that key, read
//!   only.
//! - Linux: Chromium's "v11" layout (AES-128-CBC under a key derived with
//!   PBKDF2-HMAC-SHA1 from a random password kept in the Secret Service, or
//!   the secret portal's keyring in a sandbox) under the application
//!   `hydralauncher-native`. The Electron app's values are opened with its
//!   own password (application `hydralauncher`), which Hydra never creates.
//!   With no Secret Service encryption is unavailable and callers store
//!   plain values.
//! - Elsewhere (macOS): unavailable. TODO(macos): the Keychain.
//!
//! Records have the Electron app's shape: the value (base64 of the
//! encrypted bytes) and an `encrypted` flag; [`seal`] and [`open`] make and
//! read the pair, so plain values stored earlier still read.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No OS key store: encryption is unavailable.
    Unavailable,
    /// Not a layout this platform reads, or the key doesn't open it.
    Undecryptable,
    Os(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable => f.write_str("encryption is not available"),
            Error::Undecryptable => f.write_str("the value can't be decrypted"),
            Error::Os(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

/// Whether this platform has a key store to encrypt with.
pub fn is_encryption_available() -> bool {
    platform::available()
}

/// The string encrypted in this platform's layout.
pub fn encrypt_string(plain: &str) -> Result<Vec<u8>, Error> {
    platform::encrypt(plain.as_bytes())
}

/// The string behind an encrypted blob, in any layout this platform reads.
pub fn decrypt_string(blob: &[u8]) -> Result<String, Error> {
    String::from_utf8(platform::decrypt(blob)?).map_err(|_| Error::Undecryptable)
}

/// The value and `encrypted` flag of a record: base64 of the encrypted
/// string when encryption is available, else the string. Fails when
/// encryption is available but encrypting fails.
pub fn seal(plain: &str) -> Result<(String, bool), Error> {
    if !is_encryption_available() {
        return Ok((plain.to_string(), false));
    }
    Ok((B64.encode(encrypt_string(plain)?), true))
}

/// The string behind a record [`seal`] (or the Electron app) stored; `None`
/// when an encrypted value can't be decrypted.
pub fn open(value: &str, encrypted: bool) -> Option<String> {
    if !encrypted {
        return Some(value.to_string());
    }
    let blob = B64.decode(value).ok()?;
    match decrypt_string(&blob) {
        Ok(plain) => Some(plain),
        Err(e) => {
            log::warn!("safeStorage: {e}");
            None
        }
    }
}

static TEST_KEYS: AtomicBool = AtomicBool::new(false);

/// For tests in any crate: never reach the user's key stores. Linux uses an
/// in-memory password instead of the Secret Service, and no platform looks
/// for the Electron app's key. (Windows' DPAPI keeps nothing, so it runs as
/// is.)
#[doc(hidden)]
pub fn use_test_keys() {
    TEST_KEYS.store(true, Ordering::SeqCst);
}

fn test_keys() -> bool {
    TEST_KEYS.load(Ordering::SeqCst)
}

/// Chromium's OSCrypt layouts.
#[allow(dead_code)]
mod chromium {
    use std::num::NonZeroU32;

    use cbc::cipher::block_padding::Pkcs7;
    use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};

    pub const V10: &[u8] = b"v10";
    pub const V11: &[u8] = b"v11";
    /// The password of Linux's basic_text backend ("v10").
    pub const BASIC_TEXT_PASSWORD: &str = "peanuts";

    const NONCE_LEN: usize = 12;
    const TAG_LEN: usize = 16;
    const CBC_IV: [u8; 16] = [b' '; 16];

    /// Windows "v10": the 12-byte nonce, then the AES-256-GCM ciphertext
    /// and tag.
    pub fn open_gcm(key: &[u8], body: &[u8]) -> Option<Vec<u8>> {
        use ring::aead;
        if body.len() < NONCE_LEN + TAG_LEN {
            return None;
        }
        let (nonce, sealed) = body.split_at(NONCE_LEN);
        let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, key).ok()?);
        let nonce = aead::Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut buf = sealed.to_vec();
        let plain = key
            .open_in_place(nonce, aead::Aad::empty(), &mut buf)
            .ok()?;
        Some(plain.to_vec())
    }

    /// Linux's key: PBKDF2-HMAC-SHA1 of the password, salt "saltysalt",
    /// one iteration, 16 bytes.
    pub fn cbc_key(password: &str) -> [u8; 16] {
        let mut key = [0u8; 16];
        ring::pbkdf2::derive(
            ring::pbkdf2::PBKDF2_HMAC_SHA1,
            NonZeroU32::new(1).unwrap(),
            b"saltysalt",
            password.as_bytes(),
            &mut key,
        );
        key
    }

    /// AES-128-CBC with 16 spaces for the IV and PKCS#7 padding.
    pub fn seal_cbc(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
        cbc::Encryptor::<aes::Aes128>::new(key.into(), &CBC_IV.into())
            .encrypt_padded_vec_mut::<Pkcs7>(plain)
    }

    /// [`seal_cbc`] undone; a wrong key fails the padding or (checked by
    /// the caller) the UTF-8.
    pub fn open_cbc(key: &[u8; 16], body: &[u8]) -> Option<Vec<u8>> {
        cbc::Decryptor::<aes::Aes128>::new(key.into(), &CBC_IV.into())
            .decrypt_padded_vec_mut::<Pkcs7>(body)
            .ok()
    }
}

#[cfg(windows)]
mod platform {
    use std::path::Path;
    use std::sync::OnceLock;

    use base64::Engine as _;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    use super::{B64, Error, chromium, test_keys};

    /// DPAPI is always there.
    pub fn available() -> bool {
        true
    }

    pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, Error> {
        dpapi_protect(plain)
    }

    pub fn decrypt(blob: &[u8]) -> Result<Vec<u8>, Error> {
        if let Some(body) = blob.strip_prefix(chromium::V10) {
            let key = electron_key().ok_or(Error::Undecryptable)?;
            return chromium::open_gcm(key, body).ok_or(Error::Undecryptable);
        }
        dpapi_unprotect(blob)
    }

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    /// The bytes DPAPI allocated, copied out and freed.
    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: DPAPI filled `out` with a LocalAlloc'd buffer of cbData bytes.
        let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe { LocalFree(out.pbData.cast()) };
        bytes
    }

    pub(crate) fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, Error> {
        let input = blob(data);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: valid input blob, null optional arguments, an out blob to fill.
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(Error::Os(std::io::Error::last_os_error().to_string()));
        }
        Ok(take(out))
    }

    pub(crate) fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, Error> {
        let input = blob(data);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: as in dpapi_protect; no description is asked for.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(Error::Undecryptable);
        }
        Ok(take(out))
    }

    /// The Electron app's AES key, from its `Local State` (read only).
    fn electron_key() -> Option<&'static [u8]> {
        static KEY: OnceLock<Option<Vec<u8>>> = OnceLock::new();
        if test_keys() {
            return None;
        }
        KEY.get_or_init(|| {
            let path = hydra_db::paths::electron_user_data()?.join("Local State");
            let key = key_from_local_state(&path);
            if key.is_none() {
                log::info!("safeStorage: no Electron key in {}", path.display());
            }
            key
        })
        .as_deref()
    }

    /// `os_crypt.encrypted_key`: base64 of "DPAPI" and the protected key.
    pub(crate) fn key_from_local_state(path: &Path) -> Option<Vec<u8>> {
        let text = std::fs::read_to_string(path).ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        let encoded = json.pointer("/os_crypt/encrypted_key")?.as_str()?;
        let raw = B64.decode(encoded).ok()?;
        let key = dpapi_unprotect(raw.strip_prefix(b"DPAPI")?).ok()?;
        (key.len() == 32).then_some(key)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    use base64::Engine as _;

    use super::{B64, Error, chromium, test_keys};

    /// Hydra's own password (`hydra_db::paths::native_user_data`'s name).
    const NEO_APPLICATION: &str = "hydralauncher-native";
    /// The Electron app's name, the application its OSCrypt key is kept
    /// under.
    const ELECTRON_APPLICATION: &str = "hydralauncher";
    const TEST_PASSWORD: &str = "hydra-safe-storage-test";

    pub fn available() -> bool {
        neo_password().is_some()
    }

    pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, Error> {
        let password = neo_password().ok_or(Error::Unavailable)?;
        let mut out = chromium::V11.to_vec();
        out.extend(chromium::seal_cbc(&chromium::cbc_key(password), plain));
        Ok(out)
    }

    pub fn decrypt(blob: &[u8]) -> Result<Vec<u8>, Error> {
        let (body, passwords) = if let Some(body) = blob.strip_prefix(chromium::V11) {
            (body, vec![neo_password(), electron_password()])
        } else if let Some(body) = blob.strip_prefix(chromium::V10) {
            (body, vec![Some(chromium::BASIC_TEXT_PASSWORD)])
        } else {
            return Err(Error::Undecryptable);
        };
        passwords
            .into_iter()
            .flatten()
            .find_map(|password| {
                chromium::open_cbc(&chromium::cbc_key(password), body)
                    .filter(|plain| std::str::from_utf8(plain).is_ok())
            })
            .ok_or(Error::Undecryptable)
    }

    fn neo_password() -> Option<&'static str> {
        static PASSWORD: OnceLock<Option<String>> = OnceLock::new();
        if test_keys() {
            return Some(TEST_PASSWORD);
        }
        PASSWORD
            .get_or_init(|| keyring_password(NEO_APPLICATION, true))
            .as_deref()
    }

    fn electron_password() -> Option<&'static str> {
        static PASSWORD: OnceLock<Option<String>> = OnceLock::new();
        if test_keys() {
            return None;
        }
        PASSWORD
            .get_or_init(|| keyring_password(ELECTRON_APPLICATION, false))
            .as_deref()
    }

    /// Chromium's new password: base64 of 16 random bytes.
    fn random_password() -> Option<String> {
        let mut random = [0u8; 16];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut random).ok()?;
        Some(B64.encode(random))
    }

    /// KeyStorageLibsecret: the password kept under `application`, or (when
    /// `create`) a new one stored there.
    fn keyring_password(application: &str, create: bool) -> Option<String> {
        let result = futures_lite::future::block_on(async {
            let keyring = oo7::Keyring::new().await?;
            let attributes = HashMap::from([("application", application)]);
            for item in keyring.search_items(&attributes).await? {
                if item.is_locked().await? {
                    item.unlock().await?;
                }
                let secret = item.secret().await?;
                if let Ok(password) = std::str::from_utf8(&secret)
                    && !password.is_empty()
                {
                    return Ok(Some(password.to_string()));
                }
            }
            if !create {
                return Ok(None);
            }
            if keyring.is_locked().await? {
                keyring.unlock().await?;
            }
            let Some(password) = random_password() else {
                return Ok(None);
            };
            keyring
                .create_item(
                    &format!("{application} Safe Storage"),
                    &attributes,
                    password.as_str(),
                    true,
                )
                .await?;
            Ok::<_, oo7::Error>(Some(password))
        });
        match result {
            Ok(password) => password,
            Err(e) => {
                log::info!("safeStorage: no Secret Service ({application}): {e}");
                None
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::Error;

    pub fn available() -> bool {
        false
    }

    pub fn encrypt(_plain: &[u8]) -> Result<Vec<u8>, Error> {
        Err(Error::Unavailable)
    }

    pub fn decrypt(_blob: &[u8]) -> Result<Vec<u8>, Error> {
        Err(Error::Undecryptable)
    }
}
