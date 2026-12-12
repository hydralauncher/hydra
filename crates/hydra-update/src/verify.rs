//! What is checked before anything is installed: the downloaded file's
//! sha512 (base64, as electron-builder writes it) and an Ed25519 signature
//! over the update info file when the build carries a public key (an
//! Authenticode check would need a signing certificate Hydra doesn't have).

use std::io::Read;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha512};

/// The running sha512 of a download.
#[derive(Default)]
pub struct Hasher(Sha512);

impl Hasher {
    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn finish_base64(self) -> String {
        STANDARD.encode(self.0.finalize())
    }
}

/// The file's sha512 in base64.
pub fn sha512_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Hasher::default();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish_base64())
}

/// Whether the sha512 sums match, as base64 strings. Hex (128 characters)
/// is accepted too.
pub fn same_sha512(actual_base64: &str, expected: &str) -> bool {
    let expected = expected.trim();
    if expected.len() == 128 && expected.chars().all(|c| c.is_ascii_hexdigit()) {
        let Ok(actual) = STANDARD.decode(actual_base64) else {
            return false;
        };
        let hex: String = actual.iter().map(|b| format!("{b:02x}")).collect();
        return hex.eq_ignore_ascii_case(expected);
    }
    actual_base64 == expected
}

/// The build's public key (base64 of the raw 32 bytes), if any.
pub fn public_key(base64: &str) -> Result<Option<Vec<u8>>, String> {
    let text = base64.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let key = STANDARD
        .decode(text)
        .map_err(|e| format!("invalid update public key: {e}"))?;
    if key.len() != 32 {
        return Err(format!(
            "invalid update public key: {} bytes, expected 32",
            key.len()
        ));
    }
    Ok(Some(key))
}

/// `<file>.sig`: the base64 Ed25519 signature of the file's exact bytes.
pub fn check_signature(bytes: &[u8], signature_base64: &str, key: &[u8]) -> Result<(), String> {
    let signature = STANDARD
        .decode(signature_base64.trim())
        .map_err(|_| "update signature is not base64".to_string())?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(bytes, &signature)
        .map_err(|_| "update signature does not match".to_string())
}
