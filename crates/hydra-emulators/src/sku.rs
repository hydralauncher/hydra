//! The serial a disc image boots as, which the LaunchBox shop-details
//! lookup matches on (also the trophy sets of an ISO's TROPDIR). CHD images
//! go through `crate::chd`.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// "SLUS_213.76" -> "SLUS-21376".
pub fn normalize(raw: &str) -> String {
    let stripped: String = raw
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let bytes = stripped.as_bytes();
    if bytes.len() > 4
        && bytes[..4].iter().all(u8::is_ascii_uppercase)
        && bytes[4..].iter().all(u8::is_ascii_digit)
    {
        return format!("{}-{}", &stripped[..4], &stripped[4..]);
    }
    stripped
}

/// The shop-details lookup key: uppercase alphanumerics only.
pub fn lookup_key(raw: &str) -> String {
    raw.to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn is_sep(c: u8) -> bool {
    matches!(
        c,
        b'_' | b'-' | b'.' | b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c
    )
}

/// `BOOT2?\s*=\s*cdrom0?:\\?([A-Z]{4}[_\-.\s]?\d{2,3}[_\-.\s]?\d{2,3})`, any case:
/// the boot line's serial.
pub fn find_boot_sku(text: &[u8]) -> Option<String> {
    let upper: Vec<u8> = text.iter().map(u8::to_ascii_uppercase).collect();
    let mut start = 0;
    while let Some(found) = find(&upper[start..], b"BOOT") {
        let at = start + found;
        start = at + 1;
        let mut i = at + 4;
        if upper.get(i) == Some(&b'2') {
            i += 1;
        }
        while upper.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        if upper.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while upper.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        if !upper[i..].starts_with(b"CDROM") {
            continue;
        }
        i += 5;
        if upper.get(i) == Some(&b'0') {
            i += 1;
        }
        if upper.get(i) != Some(&b':') {
            continue;
        }
        i += 1;
        if upper.get(i) == Some(&b'\\') {
            i += 1;
        }
        if let Some(end) = match_serial(&upper, i) {
            return Some(latin1(&text[i..end]));
        }
    }
    None
}

/// [A-Z]{4}[_\-.\s]?\d{2,3}[_\-.\s]?\d{2,3} at `i` (greedy, with backtracking
/// over the digit counts); the end index.
fn match_serial(s: &[u8], i: usize) -> Option<usize> {
    if s.len() < i + 4 || !s[i..i + 4].iter().all(u8::is_ascii_uppercase) {
        return None;
    }
    let after_letters = i + 4;
    for sep1 in [true, false] {
        let mut j = after_letters;
        if sep1 {
            if !s.get(j).is_some_and(|&c| is_sep(c)) {
                continue;
            }
            j += 1;
        }
        for first in [3usize, 2] {
            if s.len() < j + first || !s[j..j + first].iter().all(u8::is_ascii_digit) {
                continue;
            }
            let k0 = j + first;
            for sep2 in [true, false] {
                let mut k = k0;
                if sep2 {
                    if !s.get(k).is_some_and(|&c| is_sep(c)) {
                        continue;
                    }
                    k += 1;
                }
                for second in [3usize, 2] {
                    if s.len() >= k + second && s[k..k + second].iter().all(u8::is_ascii_digit) {
                        return Some(k + second);
                    }
                }
            }
        }
    }
    None
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// `([A-Z]{4})_(\d{2,3})\.(\d{2,3});1` (case-sensitive): an ISO file name's
/// serial.
pub fn find_iso_filename_sku(text: &[u8]) -> Option<String> {
    let mut start = 0;
    while let Some(found) = find(&text[start..], b";1") {
        let semi = start + found;
        start = semi + 1;
        // walk back: digits{2,3} '.' digits{2,3} '_' letters{4}
        for second in [3usize, 2] {
            if semi < second || !text[semi - second..semi].iter().all(u8::is_ascii_digit) {
                continue;
            }
            let dot = semi - second;
            if dot == 0 || text[dot - 1] != b'.' {
                continue;
            }
            for first in [3usize, 2] {
                let end = dot - 1;
                if end < first || !text[end - first..end].iter().all(u8::is_ascii_digit) {
                    continue;
                }
                let underscore = end - first;
                if underscore < 5 || text[underscore - 1] != b'_' {
                    continue;
                }
                let letters = &text[underscore - 5..underscore - 1];
                if letters.iter().all(u8::is_ascii_uppercase) {
                    return Some(format!(
                        "{}_{}.{}",
                        latin1(letters),
                        latin1(&text[end - first..end]),
                        latin1(&text[dot..semi])
                    ));
                }
            }
        }
    }
    None
}

const TAIL_BYTES: usize = 128;

/// The raw serial scan over chunks, keeping a tail across boundaries.
pub fn scan_chunks_for_sku<'a>(chunks: impl IntoIterator<Item = &'a [u8]>) -> Option<String> {
    let mut tail: Vec<u8> = Vec::new();
    let mut fallback = None;
    for chunk in chunks {
        let mut text = std::mem::take(&mut tail);
        text.extend_from_slice(chunk);
        if let Some(sku) = find_boot_sku(&text) {
            return Some(normalize(&sku));
        }
        if fallback.is_none() {
            fallback = find_iso_filename_sku(&text);
        }
        tail = text[text.len().saturating_sub(TAIL_BYTES)..].to_vec();
    }
    fallback.map(|f| normalize(&f))
}

const CHUNK_SIZE: usize = 1024 * 1024;
const SCAN_LIMIT: u64 = 64 * 1024 * 1024;

/// The first 64 MiB of a raw image.
fn scan_target_for_sku(target: &Path) -> Option<String> {
    let mut file = fs::File::open(target).ok()?;
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut offset = 0u64;
    let mut tail: Vec<u8> = Vec::new();
    let mut fallback = None;
    while offset < SCAN_LIMIT {
        let read = file.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        let mut text = std::mem::take(&mut tail);
        text.extend_from_slice(&buf[..read]);
        if let Some(sku) = find_boot_sku(&text) {
            return Some(normalize(&sku));
        }
        if fallback.is_none() {
            fallback = find_iso_filename_sku(&text);
        }
        tail = text[text.len().saturating_sub(TAIL_BYTES)..].to_vec();
        offset += read as u64;
    }
    fallback.map(|f| normalize(&f))
}

// ---- the disc platform

fn resolve_case_insensitive(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let wanted = name.to_lowercase();
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find_map(|e| (e.file_name().to_string_lossy().to_lowercase() == wanted).then(|| e.path()))
}

/// FILE "name" TYPE lines, resolved next to the cue.
pub fn cue_referenced_files(cue: &Path) -> Vec<PathBuf> {
    let Ok(content) = fs::read_to_string(cue) else {
        return Vec::new();
    };
    let dir = cue.parent().unwrap_or(Path::new(""));
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed
            .get(..4)
            .filter(|p| p.eq_ignore_ascii_case("FILE"))
            .map(|_| &trimmed[4..])
        else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            continue;
        };
        let Some(end) = rest.find('"') else { continue };
        let reference = rest[..end].replace('\\', "/");
        let base = reference.rsplit('/').next().unwrap_or(&reference);
        if let Some(path) = resolve_case_insensitive(dir, base) {
            out.push(path);
        }
    }
    out
}

pub fn sidecar_with_ext(file: &Path, ext: &str) -> Option<PathBuf> {
    let dir = file.parent()?;
    let stem = file.file_stem()?.to_string_lossy();
    resolve_case_insensitive(dir, &format!("{stem}{ext}"))
}

/// The data file an image's descriptor points at.
pub fn sniff_target(file: &Path) -> Option<PathBuf> {
    let lower = file.to_string_lossy().to_lowercase();
    if lower.ends_with(".cue") {
        return cue_referenced_files(file).into_iter().next();
    }
    if lower.ends_with(".mds") {
        return sidecar_with_ext(file, ".mdf");
    }
    if lower.ends_with(".ccd") {
        return sidecar_with_ext(file, ".img");
    }
    [
        ".iso", ".img", ".bin", ".mdf", ".gcm", ".rvz", ".wia", ".tgc",
    ]
    .iter()
    .any(|e| lower.ends_with(e))
    .then(|| file.to_path_buf())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscPlatform {
    Ps1,
    Ps2,
    Ps3,
    GameCube,
    Wii,
    Unknown,
}

impl DiscPlatform {
    pub fn as_system(self) -> &'static str {
        match self {
            DiscPlatform::Ps1 => "ps1",
            DiscPlatform::Ps2 => "ps2",
            DiscPlatform::Ps3 => "ps3",
            DiscPlatform::GameCube => "gamecube",
            DiscPlatform::Wii => "wii",
            DiscPlatform::Unknown => "unknown",
        }
    }
}

fn has_assign(text: &[u8], key: &[u8]) -> bool {
    let mut start = 0;
    while let Some(found) = find(&text[start..], key) {
        let mut i = start + found + key.len();
        while text.get(i).is_some_and(|c| c.is_ascii_whitespace()) {
            i += 1;
        }
        if text.get(i) == Some(&b'=') {
            return true;
        }
        start += found + 1;
    }
    false
}

pub fn classify_playstation(data: &[u8]) -> DiscPlatform {
    let hits = ["PS3_GAME", "PS3_DISC.SFB", "PARAM.SFO", "EBOOT.BIN"]
        .iter()
        .filter(|m| find(data, m.as_bytes()).is_some())
        .count();
    if hits >= 2 {
        return DiscPlatform::Ps3;
    }
    if has_assign(data, b"BOOT2") {
        return DiscPlatform::Ps2;
    }
    if has_assign(data, b"BOOT") {
        return DiscPlatform::Ps1;
    }
    if hits == 1 {
        DiscPlatform::Ps3
    } else {
        DiscPlatform::Unknown
    }
}

fn classify_dolphin(header: &[u8]) -> DiscPlatform {
    if header.len() < 0x20 {
        return DiscPlatform::Unknown;
    }
    let be = |at: usize| {
        u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    if be(0x18) == 0x5d1c_9ea3 {
        DiscPlatform::Wii
    } else if be(0x1c) == 0xc233_9f3d {
        DiscPlatform::GameCube
    } else {
        DiscPlatform::Unknown
    }
}

const SNIFF_BYTES: usize = 16 * 1024 * 1024;

pub fn sniff_disc_image(file: &Path) -> DiscPlatform {
    if let Some(header) = read_dolphin_disc_header(file) {
        let platform = classify_dolphin(&header);
        if platform != DiscPlatform::Unknown {
            return platform;
        }
    }
    let Ok(mut f) = fs::File::open(file) else {
        return DiscPlatform::Unknown;
    };
    let mut data = Vec::with_capacity(SNIFF_BYTES.min(4 * 1024 * 1024));
    if f.by_ref()
        .take(SNIFF_BYTES as u64)
        .read_to_end(&mut data)
        .is_err()
    {
        return DiscPlatform::Unknown;
    }
    classify_playstation(&data)
}

// ---- Dolphin's disc images

fn read_exact_at(file: &mut fs::File, len: usize, at: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

const DISC_HEADER_SIZE: usize = 0x20;
const MAX_DOLPHIN_BLOCK_SIZE: u32 = 16 * 1024 * 1024;

fn valid_block_size(size: u32) -> bool {
    size >= DISC_HEADER_SIZE as u32 && size <= MAX_DOLPHIN_BLOCK_SIZE
}

fn read_gcz_header(file: &mut fs::File) -> Option<Vec<u8>> {
    let header = read_exact_at(file, 0x20, 0)?;
    let le32 = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let le64 = |b: &[u8], at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap_or([0; 8]));
    if le32(&header, 0) != 0xb10b_c001 {
        return None;
    }
    let compressed_size = le64(&header, 0x08);
    let block_size = le32(&header, 0x18);
    let block_count = le32(&header, 0x1c);
    if !valid_block_size(block_size) || block_count == 0 {
        return None;
    }
    let pointer = |file: &mut fs::File, index: u64| {
        read_exact_at(file, 8, 0x20 + index * 8).map(|b| le64(&b, 0))
    };
    let uncompressed_flag = 1u64 << 63;
    let mask = uncompressed_flag - 1;
    let first = pointer(file, 0)?;
    let next = if block_count == 1 {
        compressed_size
    } else {
        pointer(file, 1).unwrap_or(0) & mask
    };
    let first_offset = first & mask;
    let encoded_size = next.checked_sub(first_offset).filter(|s| *s > 0)?;
    if encoded_size > block_size as u64 + 64 {
        return None;
    }
    let data_offset = 0x20 + block_count as u64 * 12;
    let encoded = read_exact_at(file, encoded_size as usize, data_offset + first_offset)?;
    let decoded = if first & uncompressed_flag != 0 {
        (encoded.len() == block_size as usize).then_some(encoded)?
    } else {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(&encoded[..])
            .take(block_size as u64)
            .read_to_end(&mut out)
            .ok()?;
        (out.len() == block_size as usize).then_some(out)?
    };
    Some(decoded[..DISC_HEADER_SIZE].to_vec())
}

/// The 0x20-byte disc header inside each container.
pub fn read_dolphin_disc_header(path: &Path) -> Option<Vec<u8>> {
    let mut file = fs::File::open(path).ok()?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "wia" | "rvz" => read_exact_at(&mut file, DISC_HEADER_SIZE, 0x58),
        "tgc" => {
            let header = read_exact_at(&mut file, 0x0c, 0)?;
            let offset = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
            read_exact_at(&mut file, DISC_HEADER_SIZE, offset as u64)
        }
        "wbfs" => {
            let header = read_exact_at(&mut file, 0x0d, 0)?;
            if &header[..4] != b"WBFS" {
                return None;
            }
            let shift = header[0x09] as u32;
            let first = header[0x0c] as u64;
            if !(9..=31).contains(&shift) || first == 0 {
                return None;
            }
            read_exact_at(&mut file, DISC_HEADER_SIZE, first << shift)
        }
        "ciso" => {
            let header = read_exact_at(&mut file, 9, 0)?;
            if &header[..4] != b"CISO" {
                return None;
            }
            let block_size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
            if !valid_block_size(block_size) || header[8] != 1 {
                return None;
            }
            read_exact_at(&mut file, DISC_HEADER_SIZE, 0x8000)
        }
        "gcz" => read_gcz_header(&mut file),
        _ => read_exact_at(&mut file, DISC_HEADER_SIZE, 0),
    }
}

/// The 6-character game id at the start of the header.
pub fn dolphin_game_id(path: &Path) -> Option<String> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wad"))
    {
        return None;
    }
    let header = read_dolphin_disc_header(path)?;
    let id = &header[..6];
    id.iter()
        .all(u8::is_ascii_alphanumeric)
        .then(|| latin1(id).to_uppercase())
}

// ---- CSO images

const CSO_SCAN_LIMIT: usize = 16 * 1024 * 1024;
const MAX_BLOCKS_SCANNED: u64 = 24_000;

/// Up to 16 MiB of decoded blocks (CISO v0/v1).
pub fn cso_leading_data(path: &Path) -> Option<Vec<Vec<u8>>> {
    let mut file = fs::File::open(path).ok()?;
    let header = read_exact_at(&mut file, 24, 0)?;
    if &header[..4] != b"CISO" {
        return None;
    }
    let total = u64::from_le_bytes(header[8..16].try_into().ok()?);
    let block_size = u32::from_le_bytes(header[16..20].try_into().ok()?) as u64;
    let version = header[20];
    let shift = header[21] as u32;
    if block_size == 0 || total == 0 || version > 1 {
        return None;
    }
    let blocks = total.div_ceil(block_size).min(MAX_BLOCKS_SCANNED);
    let index = read_exact_at(&mut file, ((blocks + 1) * 4) as usize, 24)?;
    let entry = |b: u64| {
        let at = (b * 4) as usize;
        u32::from_le_bytes([index[at], index[at + 1], index[at + 2], index[at + 3]])
    };
    let mut chunks = Vec::new();
    let mut decoded = 0usize;
    for b in 0..blocks {
        if decoded >= CSO_SCAN_LIMIT {
            break;
        }
        let (e, n) = (entry(b), entry(b + 1));
        let start = ((e & 0x7fff_ffff) as u64) << shift;
        let end = ((n & 0x7fff_ffff) as u64) << shift;
        if end <= start {
            continue;
        }
        let Some(raw) = read_exact_at(&mut file, (end - start) as usize, start).or_else(|| {
            // the last block may run short
            file.seek(SeekFrom::Start(start)).ok()?;
            let mut buf = Vec::new();
            file.by_ref().take(end - start).read_to_end(&mut buf).ok()?;
            Some(buf)
        }) else {
            continue;
        };
        let chunk = if e & 0x8000_0000 != 0 {
            raw[..raw.len().min(block_size as usize)].to_vec()
        } else {
            let mut out = Vec::new();
            if flate2::read::DeflateDecoder::new(&raw[..])
                .read_to_end(&mut out)
                .is_err()
            {
                out.clear();
                if flate2::read::ZlibDecoder::new(&raw[..])
                    .read_to_end(&mut out)
                    .is_err()
                {
                    continue;
                }
            }
            out
        };
        if chunk.is_empty() {
            continue;
        }
        decoded += chunk.len();
        chunks.push(chunk);
    }
    (!chunks.is_empty()).then_some(chunks)
}

// ---- PARAM.SFO

/// A PARAM.SFO value (`crate::param_sfo`).
pub fn param_sfo_value(data: &[u8], key: &str) -> Option<String> {
    crate::param_sfo::value(data, key)
}

/// PARAM.SFO's TITLE_ID (`crate::param_sfo`).
pub fn param_sfo_title_id(data: &[u8]) -> Option<String> {
    crate::param_sfo::title_id(data)
}

// ---- PS3

/// [A-Z]{4}\d{5}
fn find_title_id(text: &str) -> Option<String> {
    let b = text.as_bytes();
    (0..b.len().saturating_sub(8)).find_map(|i| {
        (b[i..i + 4].iter().all(u8::is_ascii_uppercase)
            && b[i + 4..i + 9].iter().all(u8::is_ascii_digit))
        .then(|| text[i..i + 9].to_string())
    })
}

/// The content id in a PS3 .pkg header.
pub fn title_id_from_pkg(pkg: &Path) -> Option<String> {
    let mut file = fs::File::open(pkg).ok()?;
    let mut head = vec![0u8; 0x80];
    let read = file.read(&mut head).ok()?;
    if read < 0x54 || head[..4] != [0x7f, b'P', b'K', b'G'] {
        return None;
    }
    find_title_id(&latin1(&head[0x30..0x30 + 36]))
        .or_else(|| find_title_id(&latin1(&head[..read])))
        .map(|id| normalize(&id))
}

struct IsoEntry {
    name: String,
    lba: u32,
    size: u32,
    is_dir: bool,
}

fn parse_iso_dir(buf: &[u8]) -> Vec<IsoEntry> {
    let mut entries = Vec::new();
    let mut pos = 0;
    while pos < buf.len() {
        let len = buf[pos] as usize;
        if len == 0 {
            let next = (pos / 2048 + 1) * 2048;
            if next <= pos {
                break;
            }
            pos = next;
            continue;
        }
        if pos + len > buf.len() || pos + 33 > buf.len() {
            break;
        }
        let lba = u32::from_le_bytes(buf[pos + 2..pos + 6].try_into().unwrap_or([0; 4]));
        let size = u32::from_le_bytes(buf[pos + 10..pos + 14].try_into().unwrap_or([0; 4]));
        let flags = buf[pos + 25];
        let name_len = buf[pos + 32] as usize;
        let raw = &buf[pos + 33..(pos + 33 + name_len).min(buf.len())];
        let name = if name_len == 1 && (raw[0] == 0 || raw[0] == 1) {
            if raw[0] == 0 { "." } else { ".." }.to_string()
        } else {
            latin1(raw)
                .split(';')
                .next()
                .unwrap_or_default()
                .to_string()
        };
        entries.push(IsoEntry {
            name,
            lba,
            size,
            is_dir: flags & 0x02 != 0,
        });
        pos += len;
    }
    entries
}

fn read_extent(file: &mut fs::File, lba: u32, len: u32, cap: usize) -> Option<Vec<u8>> {
    let len = (len as usize).min(cap);
    file.seek(SeekFrom::Start(lba as u64 * 2048)).ok()?;
    let mut buf = vec![0u8; len];
    let read = file.read(&mut buf).ok()?;
    buf.truncate(read);
    Some(buf)
}

const ISO_DIR_READ_CAP: usize = 256 * 1024;

/// An entry by name, any case (not `.` or `..`).
fn find_iso_entry(entries: Vec<IsoEntry>, name: &str) -> Option<IsoEntry> {
    entries
        .into_iter()
        .find(|e| e.name != "." && e.name != ".." && e.name.eq_ignore_ascii_case(name))
}

/// The entries of an ISO 9660 image's PS3_GAME folder.
fn iso_ps3_game_entries(file: &mut fs::File) -> Option<Vec<IsoEntry>> {
    let pvd = read_exact_at(file, 2048, 16 * 2048)?;
    if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
        return None;
    }
    let root_lba = u32::from_le_bytes(pvd[158..162].try_into().ok()?);
    let root_size = u32::from_le_bytes(pvd[166..170].try_into().ok()?);
    let root = read_extent(file, root_lba, root_size, ISO_DIR_READ_CAP)?;
    let ps3 = find_iso_entry(parse_iso_dir(&root), "PS3_GAME").filter(|e| e.is_dir)?;
    let dir = read_extent(file, ps3.lba, ps3.size, ISO_DIR_READ_CAP)?;
    Some(parse_iso_dir(&dir))
}

/// PS3_GAME/PARAM.SFO through the ISO 9660 tree.
pub fn title_id_from_iso(iso: &Path) -> Option<String> {
    let mut file = fs::File::open(iso).ok()?;
    let entries = iso_ps3_game_entries(&mut file)?;
    let sfo = find_iso_entry(entries, "PARAM.SFO").filter(|e| !e.is_dir)?;
    let data = read_extent(&mut file, sfo.lba, sfo.size, 1024 * 1024)?;
    param_sfo_title_id(&data)
}

/// The folders of an ISO's PS3_GAME/TROPDIR (its trophy sets,
/// `NPWR00000_00`).
pub fn iso_ps3_trophy_dir_names(iso: &Path) -> Vec<String> {
    let names = || -> Option<Vec<String>> {
        let mut file = fs::File::open(iso).ok()?;
        let entries = iso_ps3_game_entries(&mut file)?;
        let trop = find_iso_entry(entries, "TROPDIR").filter(|e| e.is_dir)?;
        let dir = read_extent(&mut file, trop.lba, trop.size, ISO_DIR_READ_CAP)?;
        Some(
            parse_iso_dir(&dir)
                .into_iter()
                .filter(|e| e.is_dir && e.name != "." && e.name != "..")
                .map(|e| e.name)
                .collect(),
        )
    };
    names().unwrap_or_default()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn ps3_title_id(primary: &Path) -> Option<String> {
    let meta = fs::metadata(primary).ok()?;
    if meta.is_dir() {
        // a PS4 folder dump keeps it in sce_sys
        for sfo in [
            primary.join("PARAM.SFO"),
            primary.join("PS3_GAME").join("PARAM.SFO"),
            primary.join("sce_sys").join("param.sfo"),
        ] {
            if let Ok(data) = fs::read(&sfo)
                && let Some(id) = param_sfo_title_id(&data)
            {
                return Some(id);
            }
        }
        return find_title_id(&file_name(primary)).map(|id| normalize(&id));
    }
    let lower = primary.to_string_lossy().to_lowercase();
    if lower.ends_with(".iso")
        && let Some(id) = title_id_from_iso(primary)
    {
        return Some(id);
    }
    if lower.ends_with(".pkg")
        && let Some(id) = title_id_from_pkg(primary)
    {
        return Some(id);
    }
    find_title_id(&file_name(primary))
        .or_else(|| find_title_id(&file_name(primary.parent().unwrap_or(Path::new("")))))
        .map(|id| normalize(&id))
}

/// Only what the disc itself says, never a file name. A folder's PARAM.SFO
/// (or PS3_GAME/PARAM.SFO), an ISO's PS3_GAME/PARAM.SFO, a PKG header's
/// content id, an EBOOT.BIN's PARAM.SFO one or two folders up.
pub fn verified_ps3_title_id(primary: &Path) -> Option<String> {
    let meta = fs::metadata(primary).ok()?;
    let candidates = if meta.is_dir() {
        vec![
            primary.join("PARAM.SFO"),
            primary.join("PS3_GAME").join("PARAM.SFO"),
        ]
    } else if !meta.is_file() {
        return None;
    } else {
        let extension = primary
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "iso" => return title_id_from_iso(primary),
            "pkg" => {
                let mut file = fs::File::open(primary).ok()?;
                let mut head = vec![0u8; 0x80];
                let read = file.read(&mut head).ok()?;
                if read < 0x54 || head[..4] != [0x7f, b'P', b'K', b'G'] {
                    return None;
                }
                return find_title_id(&latin1(&head[0x30..0x30 + 36])).map(|id| normalize(&id));
            }
            _ if file_name(primary).eq_ignore_ascii_case("eboot.bin") => {
                let parent = primary.parent()?;
                let mut list = vec![parent.join("PARAM.SFO")];
                if let Some(grand) = parent.parent() {
                    list.push(grand.join("PARAM.SFO"));
                }
                list
            }
            _ => Vec::new(),
        }
    };
    candidates.iter().find_map(|sfo| {
        fs::read(sfo)
            .ok()
            .and_then(|data| param_sfo_title_id(&data))
    })
}

// ---- PSP

/// `[A-Z]{4}[-_ ]?\d{5}`: the disc id.
fn find_psp_disc_id(text: &[u8]) -> Option<String> {
    for i in 0..text.len() {
        if text.len() < i + 9 || !text[i..i + 4].iter().all(u8::is_ascii_uppercase) {
            continue;
        }
        let j = i + 4;
        if matches!(text.get(j), Some(b'-' | b'_' | b' '))
            && text.len() >= j + 6
            && text[j + 1..j + 6].iter().all(u8::is_ascii_digit)
        {
            return Some(normalize(&latin1(&text[i..j + 6])));
        }
        if text[j..j + 5].iter().all(u8::is_ascii_digit) {
            return Some(normalize(&latin1(&text[i..j + 5])));
        }
    }
    None
}

fn psp_disc_id(primary: &Path) -> Option<String> {
    let meta = fs::metadata(primary).ok()?;
    if meta.is_dir() {
        return [
            primary.join("PSP_GAME").join("PARAM.SFO"),
            primary.join("PARAM.SFO"),
        ]
        .iter()
        .find_map(|p| {
            fs::read(p)
                .ok()
                .and_then(|d| param_sfo_value(&d, "DISC_ID"))
        });
    }
    let ext = primary
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let id = match ext.as_str() {
        "pbp" => (|| {
            let mut file = fs::File::open(primary).ok()?;
            let header = read_exact_at(&mut file, 0x28, 0)?;
            if header[..4] != [0, b'P', b'B', b'P'] {
                return None;
            }
            let start = u32::from_le_bytes(header[8..12].try_into().ok()?) as u64;
            let icon = u32::from_le_bytes(header[12..16].try_into().ok()?) as u64;
            let end = icon.min(start + 1024 * 1024);
            if start >= end || end > meta.len() {
                return None;
            }
            let data = read_exact_at(&mut file, (end - start) as usize, start)?;
            param_sfo_value(&data, "DISC_ID")
        })(),
        "cso" => cso_leading_data(primary).and_then(|chunks| scan_psp_chunks(&chunks)),
        "chd" => crate::chd::read_leading_data(primary).and_then(|chunks| scan_psp_chunks(&chunks)),
        _ => (|| {
            let mut file = fs::File::open(primary).ok()?;
            let mut data = Vec::new();
            file.by_ref()
                .take(16 * 1024 * 1024)
                .read_to_end(&mut data)
                .ok()?;
            find_psp_disc_id(&data)
        })(),
    };
    id.or_else(|| find_psp_disc_id(file_name(primary).as_bytes()))
}

fn scan_psp_chunks(chunks: &[Vec<u8>]) -> Option<String> {
    let mut tail: Vec<u8> = Vec::new();
    for chunk in chunks {
        let mut text = std::mem::take(&mut tail);
        text.extend_from_slice(chunk);
        if let Some(id) = find_psp_disc_id(&text) {
            return Some(id);
        }
        tail = text[text.len().saturating_sub(16)..].to_vec();
    }
    None
}

fn ps12_sku(primary: &Path) -> Option<String> {
    let lower = primary.to_string_lossy().to_lowercase();
    if lower.ends_with(".chd") {
        // no file name fallback
        let chunks = crate::chd::read_leading_data(primary)?;
        return scan_chunks_for_sku(chunks.iter().map(Vec::as_slice));
    }
    if lower.ends_with(".cso") {
        let chunks = cso_leading_data(primary)?;
        return scan_chunks_for_sku(chunks.iter().map(Vec::as_slice));
    }
    let target = sniff_target(primary)?;
    if !target.exists() {
        return None;
    }
    scan_target_for_sku(&target)
}

/// Only a PS4 game PKG counts as a disc (updates and add-ons don't); its
/// TITLE ID is the header's content id's.
fn ps4_pkg_title_id(pkg: &Path) -> Option<String> {
    crate::ps4_pkg::read_info(pkg)
        .ok()
        .filter(|info| info.kind == crate::ps4_pkg::Kind::Game && !info.is_delta_patch)
        .map(|info| normalize(&info.title_id))
}

pub fn extract_disc_sku(primary: &Path, system: &str) -> Option<String> {
    match system {
        "ps1" | "ps2" => ps12_sku(primary),
        "ps3" => ps3_title_id(primary),
        // a folder dump's sce_sys/param.sfo (or its folder name)
        "ps4" if primary.to_string_lossy().to_lowercase().ends_with(".pkg") => {
            ps4_pkg_title_id(primary)
        }
        "ps4" => ps3_title_id(primary),
        "psp" => psp_disc_id(primary),
        "dolphin" => dolphin_game_id(primary),
        _ => None,
    }
}

// ---- disc regions

pub const REGIONS: [&str; 5] = ["US", "EU", "JP", "KR", "ASIA"];

/// `^([A-Z])[A-Z]\d{4}[-_]?[A-Z]{4}\d{5}`: the first letter (a content id
/// raw, `UP9000-CUSA00552_00`, or normalized, `UP9000CUSA0055200`).
pub fn ps4_content_id_prefix(content_id: &str) -> Option<char> {
    let b = content_id.as_bytes();
    let upper = |i: usize| b.get(i).is_some_and(u8::is_ascii_uppercase);
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if !(upper(0) && upper(1) && (2..6).all(digit)) {
        return None;
    }
    let mut at = 6;
    if matches!(b.get(at), Some(b'-' | b'_')) && (at + 1..at + 5).all(upper) {
        at += 1;
    }
    ((at..at + 4).all(upper) && (at + 4..at + 9).all(digit)).then(|| b[0] as char)
}

pub fn ps4_content_region(prefix: char) -> Option<&'static str> {
    Some(match prefix {
        'U' => "US",
        'E' => "EU",
        'J' => "JP",
        'K' => "KR",
        'H' => "ASIA",
        _ => return None,
    })
}

/// PS4 title ids all start with CUSA, so the region comes from the first
/// letter of the dump's CONTENT_ID (`sce_sys/param.sfo`); other systems'
/// discs take it from their serial.
pub fn disc_region(primary: &Path, system: &str) -> Option<&'static str> {
    if system != "ps4" {
        return None;
    }
    let sfo = primary.join("sce_sys").join("param.sfo");
    let content_id = crate::param_sfo::read_value(&sfo, "CONTENT_ID")?;
    ps4_content_region(ps4_content_id_prefix(&content_id)?)
}

/// The disc (a classics disc's JSON) with `region` when one was read.
pub fn attach_disc_region(mut disc: serde_json::Value, system: &str) -> serde_json::Value {
    let region = disc
        .get("path")
        .and_then(serde_json::Value::as_str)
        .and_then(|path| disc_region(Path::new(path), system));
    if let (Some(region), Some(object)) = (region, disc.as_object_mut()) {
        object.insert("region".into(), serde_json::Value::from(region));
    }
    disc
}

pub fn attach_disc_regions(discs: Vec<serde_json::Value>, system: &str) -> Vec<serde_json::Value> {
    discs
        .into_iter()
        .map(|disc| attach_disc_region(disc, system))
        .collect()
}
