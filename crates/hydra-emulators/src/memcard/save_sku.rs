//! The game serial in a memory card save's folder name (PS2) or identifier
//! (PS1).
//!
//! On-card folders are named B<region><serial><game suffix>, e.g.
//! BASCUS-97481GOWII or BESLES-52988XXX: the leading B<region> marker is
//! dropped, the serial is matched from the start and the suffix ignored.
//! System folders (BIEXEC-SYSTEM, BWNETCNF, ...) carry no serial.

const KNOWN_PREFIXES: [&str; 24] = [
    "SLUS", "SLES", "SLPS", "SLPM", "SCUS", "SCES", "SCPS", "SCAJ", "SLAJ", "SLKA", "SCKA", "TCPS",
    "PBPX", "CPCS", "PAPX", "TLES", "TLUS", "TCES", "ALCH", "HAKU", // PS1 serial prefixes
    "SLED", "SCED", "SIPS", "ESPM",
];

/// BIOS, system, network and shared-data folders.
pub fn is_system_save_folder(folder_name: &str) -> bool {
    let u = super::js_trim(folder_name).to_uppercase();
    if u.is_empty() || u == "." || u == ".." {
        return true;
    }
    u.ends_with("-SYSTEM")
        || u.starts_with("BWNETCNF")
        || u == "BIOS"
        || u.starts_with("BOOT")
        || ["BADATA", "BEDATA", "BIDATA", "BJDATA"]
            .iter()
            .any(|p| u.starts_with(p))
        || u.starts_with("POCKETSTN")
        || u.starts_with("POCKETSTATION")
}

fn is_sep(c: u8) -> bool {
    matches!(c, b'-' | b'_' | b' ' | b'.')
}

/// Four capital letters, an optional `-`, `_`, space or `.`, then five
/// digits at the start of `body`: the prefix and the digits.
fn serial_at_start(body: &[u8]) -> Option<(&[u8], &[u8])> {
    if body.len() < 9 || !body[..4].iter().all(u8::is_ascii_uppercase) {
        return None;
    }
    let digits_at = if is_sep(body[4]) { 5 } else { 4 };
    let digits = body.get(digits_at..digits_at + 5)?;
    digits
        .iter()
        .all(u8::is_ascii_digit)
        .then_some((&body[..4], digits))
}

/// "BASLUS-20552" -> "SLUS-20552".
pub fn extract_sku_from_save_folder(folder_name: &str) -> Option<String> {
    let u = super::js_trim(folder_name).to_uppercase();
    if u.is_empty() || is_system_save_folder(&u) {
        return None;
    }
    let bytes = u.as_bytes();
    // drop the B<region> marker only when a serial follows it
    let body = if bytes.len() > 2
        && bytes[0] == b'B'
        && bytes[1].is_ascii_uppercase()
        && serial_at_start(&bytes[2..]).is_some()
    {
        &bytes[2..]
    } else {
        bytes
    };
    let (prefix, digits) = serial_at_start(body)?;
    let prefix = std::str::from_utf8(prefix).ok()?;
    if !KNOWN_PREFIXES.contains(&prefix) {
        return None;
    }
    Some(format!("{prefix}-{}", std::str::from_utf8(digits).ok()?))
}
