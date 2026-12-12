//! The `.sav` container. `ArchiveSaveFile.N.sav` is a protobuf `ArchiveFile`
//! (1 `ArchiveInfo` header, 2 payload bytes); `ShareArchiveSaveFile.sav` is a
//! `ShareArchiveFile` (1 `ShareArchiveInfo`, 2 payload bytes). The payload is
//! a protobuf message XORed with a fixed 8-byte key when the header's
//! encrypt flag is set, and the header stores
//! `md5(payload as stored + salt)` in lowercase hex. The game refuses to load
//! a slot whose MD5 does not match (`ReadArchiveResult.CheckMd5Failed`).

use crate::formats::{md5, protobuf};

/// `BitConverter.GetBytes(4024806562674138235L)`: the game-wide XOR key.
const XOR_KEY: [u8; 8] = 4_024_806_562_674_138_235u64.to_le_bytes();
const MD5_SALT: &[u8] = b"lhx2tkh6lj1wj8jmrgs3k1xb2brusehx";

/// What the slot header (`ArchiveInfo`) tells us. Ids that identify the
/// player (`SdkUid`, the platform user id) are never read.
#[derive(Debug, Clone, Default)]
pub struct SlotHeader {
    pub md5: Option<String>,
    /// `ArchiveVersion`: goes up by one on every save.
    pub save_count: Option<u32>,
    pub last_save_time: Option<i64>,
    pub create_time: Option<i64>,
    pub protocol_tag: Option<u32>,
    pub encrypted: bool,
    /// Random per-slot GUID, only compared, never output.
    pub archive_uid: Option<String>,
    pub create_build: Option<u32>,
    pub save_build: Option<u32>,
    /// GUID shared with `ShareArchiveSaveFile.sav`, only compared.
    pub shared_archive_uid: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ShareHeader {
    pub share_uid: Option<String>,
    pub md5: Option<String>,
    pub encrypted: bool,
}

/// A decoded container: header, checksum result and the plain payload.
pub struct Opened<H> {
    pub header: H,
    pub checksum_valid: bool,
    pub payload: Vec<u8>,
}

pub fn open_slot(bytes: &[u8]) -> Option<Opened<SlotHeader>> {
    let (info, stored) = split(bytes)?;
    let mut header = SlotHeader::default();
    for (field, value) in protobuf::fields(info) {
        match field {
            1 => header.md5 = value.as_str().map(str::to_owned),
            4 => header.save_count = value.as_u32(),
            5 => header.last_save_time = value.as_i64(),
            6 => header.create_time = value.as_i64(),
            7 => header.protocol_tag = value.as_u32(),
            8 => header.encrypted = value.as_bool().unwrap_or(false),
            9 => header.archive_uid = value.as_str().map(str::to_owned),
            10 => header.create_build = value.as_u32(),
            11 => header.save_build = value.as_u32(),
            13 => header.shared_archive_uid = value.as_str().map(str::to_owned),
            _ => {}
        }
    }
    let checksum_valid = checksum_matches(header.md5.as_deref(), stored);
    let payload = decrypt(stored, header.encrypted);
    Some(Opened {
        header,
        checksum_valid,
        payload,
    })
}

pub fn open_share(bytes: &[u8]) -> Option<Opened<ShareHeader>> {
    let (info, stored) = split(bytes)?;
    let mut header = ShareHeader::default();
    for (field, value) in protobuf::fields(info) {
        match field {
            1 => header.share_uid = value.as_str().map(str::to_owned),
            2 => header.md5 = value.as_str().map(str::to_owned),
            3 => header.encrypted = value.as_bool().unwrap_or(false),
            _ => {}
        }
    }
    let checksum_valid = checksum_matches(header.md5.as_deref(), stored);
    let payload = decrypt(stored, header.encrypted);
    Some(Opened {
        header,
        checksum_valid,
        payload,
    })
}

/// Field 1 (header message) and field 2 (payload) of the outer message. The
/// outer message must hold nothing else, which also rejects files that are
/// not Wukong saves.
fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (mut info, mut payload) = (None, None);
    let mut walk = protobuf::fields(bytes);
    for (field, value) in walk.by_ref() {
        match (field, value) {
            (1, protobuf::Value::Bytes(raw)) if info.is_none() => info = Some(raw),
            (2, protobuf::Value::Bytes(raw)) if payload.is_none() => payload = Some(raw),
            _ => return None,
        }
    }
    if walk.malformed() {
        return None;
    }
    let info = info?;
    protobuf::is_message(info).then_some((info, payload.unwrap_or(&[])))
}

fn checksum_matches(stored_md5: Option<&str>, payload: &[u8]) -> bool {
    let Some(stored_md5) = stored_md5 else {
        return false;
    };
    let mut salted = Vec::with_capacity(payload.len() + MD5_SALT.len());
    salted.extend_from_slice(payload);
    salted.extend_from_slice(MD5_SALT);
    md5::hex(&md5::digest(&salted)).eq_ignore_ascii_case(stored_md5)
}

fn decrypt(stored: &[u8], encrypted: bool) -> Vec<u8> {
    if !encrypted {
        return stored.to_vec();
    }
    stored
        .iter()
        .zip(XOR_KEY.iter().cycle())
        .map(|(byte, key)| byte ^ key)
        .collect()
}
