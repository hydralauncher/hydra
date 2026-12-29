//! The Linux side of managed Epic installs that doesn't run anything: the
//! runtime constants and protocol, ownership tokens, Linux save paths and
//! the pure parts of the runtime (the receipt, the prefix generation
//! marker, the prefix key, the umu environment, the launch options guard,
//! epic-umu-map.json's game ids, read from the file beside the executable).
//!
//! Hydra launches a Windows Epic build on Linux through the bundled
//! umu-run 1.4.4 (run by Legendary's private Python), in a Wine prefix per
//! owner and artifact. A receipt in the managed workspace pins what was
//! prepared (umu, Proton, prefix generation, build, install folder) so an
//! offline launch never bootstraps anything.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::error::{EpicError, Result, err};
use crate::launch::LaunchParameters;
use crate::managed::Owner;

pub const PREPARE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const PATH_TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 65_536;
pub const RECEIPT_MAX_BYTES: u64 = 65_536;
pub const PROCESS_POLL: Duration = Duration::from_millis(250);
pub const PROCESS_SNAPSHOT_ATTEMPTS: usize = 2;
pub const LAUNCH_OBSERVATION: Duration = Duration::from_secs(2);
pub const MANAGED_UMU_MAX_BYTES: u64 = 20 * 1024 * 1024;
pub const TERMINATE_GRACE: Duration = Duration::from_secs(2);
pub const TERMINATE_TIMEOUT: Duration = Duration::from_secs(10);
pub const INVOCATION_ENV: &str = "HYDRA_EPIC_INVOCATION_ID";
pub const UMU_VERSION: &str = "1.4.4";
pub const RECEIPT_SCHEMA: u64 = 2;
pub const RECEIPT_FILE: &str = "linux-runtime.json";
pub const PREFIX_ID_FILE: &str = ".hydra-epic-prefix.json";

/// epic-linux-runtime-manifest.json: the umu-run the protocol was checked with.
pub const SUPERVISED_UMU_SHA256: &str =
    "d0005a58602041229cc467dab03dc0c0b9e8cce09a8145b16b7683244cf17804";

// ---- the runtime protocol --------------------------------------------------

fn sha_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// The sha256 of the value's compact JSON, the text the Electron app hashes
/// (serde_json writes the same compact text for arrays and strings).
pub fn digest(value: &Value) -> String {
    sha_hex(&value.to_string())
}

/// The default prefix folder of an owner's artifact.
pub fn prefix_key(owner: &Owner, artifact_id: &str) -> String {
    digest(&json!([
        owner.environment,
        owner.user_id,
        owner.epic_account_id,
        artifact_id,
        "Windows"
    ]))
}

/// Where a managed Windows install's prefix lives under the prefixes' root.
pub fn default_prefix(root: &Path, owner: &Owner, artifact_id: &str) -> PathBuf {
    root.join("epic").join(prefix_key(owner, artifact_id))
}

/// The prerequisite identity (an object: its keys in this order).
pub fn prerequisite_identity(
    version: &str,
    executable_hash: &str,
    args: &[String],
    prefix_generation: &str,
    proton_fingerprint: &str,
) -> String {
    let text = |v: &str| Value::String(v.to_string()).to_string();
    sha_hex(&format!(
        "{{\"version\":{},\"executableHash\":{},\"args\":{},\"prefixGeneration\":{},\"protonFingerprint\":{}}}",
        text(version),
        text(executable_hash),
        json!(args),
        text(prefix_generation),
        text(proton_fingerprint),
    ))
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            // [0-9;]* then one letter
            while let Some(&n) = chars.peek() {
                if n.is_ascii_digit() || n == ';' {
                    chars.next();
                } else {
                    break;
                }
            }
            if chars.peek().is_some_and(|n| n.is_ascii_alphabetic()) {
                chars.next();
                continue;
            }
            // not an escape after all: keep what was read
            out.push('\u{1b}');
            out.push('[');
            continue;
        }
        out.push(c);
    }
    out
}

/// The last `PROTONPATH=/…` assignment of umu-run's debug output (the
/// effective Proton of a bootstrap).
#[derive(Default)]
pub struct ProtonPathDecoder {
    pending: String,
    selected: Option<String>,
}

impl ProtonPathDecoder {
    pub fn push(&mut self, chunk: &str) -> Result<()> {
        let joined = std::mem::take(&mut self.pending) + chunk;
        let mut lines: Vec<&str> = joined.split(['\r', '\n']).collect();
        self.pending = lines.pop().unwrap_or_default().to_string();
        if self.pending.len() > MAX_LINE_BYTES {
            return err("invalid-response");
        }
        for line in lines {
            self.line(line);
        }
        Ok(())
    }

    pub fn finish(mut self) -> Option<String> {
        let pending = std::mem::take(&mut self.pending);
        self.line(&pending);
        self.selected
    }

    fn line(&mut self, value: &str) {
        let clean = strip_ansi(value);
        let clean = clean.trim();
        // `(?:^|\s)PROTONPATH=(/[^\0\r\n]*)$`
        let mut search = 0;
        while let Some(found) = clean[search..].find("PROTONPATH=") {
            let at = search + found;
            let boundary = at == 0 || clean[..at].ends_with(char::is_whitespace);
            let value = &clean[at + "PROTONPATH=".len()..];
            if boundary && value.starts_with('/') && !value.contains('\0') {
                self.selected = Some(value.to_string());
                return;
            }
            search = at + 1;
        }
    }
}

/// The helper's exit code for this request.
pub fn parse_prerequisite_result(value: &Value, nonce: &str) -> Result<u32> {
    let valid = value.get("schemaVersion").and_then(Value::as_u64) == Some(1)
        && value.get("nonce").and_then(Value::as_str) == Some(nonce);
    let code = value
        .get("exitCode")
        .filter(|c| c.is_u64() || c.as_f64().is_some_and(|f| f.fract() == 0.0 && f >= 0.0))
        .and_then(Value::as_f64)
        .filter(|c| *c <= f64::from(u32::MAX));
    match (valid, code) {
        (true, Some(code)) => Ok(code as u32),
        _ => err("prerequisites-required"),
    }
}

/// One line, a drive path (`windows`) or an absolute POSIX path.
pub fn parse_mapped_path(output: &str, windows: bool) -> Result<String> {
    let cleaned = output.replace('\r', "");
    let lines: Vec<&str> = cleaned.split('\n').filter(|l| !l.is_empty()).collect();
    let [mapped] = lines.as_slice() else {
        return err("invalid-path");
    };
    let bytes = mapped.as_bytes();
    let shaped = if windows {
        bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/')
    } else {
        mapped.starts_with('/')
    };
    if mapped.contains('\0') || !shaped {
        return err("invalid-path");
    }
    Ok(mapped.to_string())
}

// ---- epic-umu-map.json -----------------------------------------------------

/// The map comes from umu-database, which is GPL-3.0-only, so it ships as a
/// data file beside the executable (with UMU-DATABASE-LICENSE and
/// UMU-DATABASE-NOTICE.md) instead of inside it.
const UMU_MAP_FILE: &str = "epic-umu-map.json";

/// Where epic-umu-map.json is: `epic/` beside the executable in a package,
/// else this crate's `data/` (debug builds only).
fn umu_map_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("epic").join(UMU_MAP_FILE)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| dev_data_dir().join(UMU_MAP_FILE))
}

/// This crate's `data/` in debug builds (the map's dev location); release
/// builds look in `epic/` beside the executable only, and carry no source
/// path.
fn dev_data_dir() -> PathBuf {
    #[cfg(debug_assertions)]
    {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
    }
    #[cfg(not(debug_assertions))]
    {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join("epic")))
            .unwrap_or_default()
    }
}

/// The map's entries (Epic codename to umu GAMEID). A missing or unreadable
/// file logs a warning and leaves the map empty, so every game gets
/// `umu-default`.
fn umu_map() -> &'static Map<String, Value> {
    static MAP: OnceLock<Map<String, Value>> = OnceLock::new();
    MAP.get_or_init(|| {
        let path = umu_map_path();
        let entries = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                serde_json::from_str::<Value>(&text)
                    .map_err(|e| e.to_string())?
                    .get("entries")
                    .and_then(Value::as_object)
                    .cloned()
                    .ok_or_else(|| "no \"entries\" object".to_string())
            });
        entries.unwrap_or_else(|error| {
            log::warn!(
                "[epic] the umu game id map wasn't loaded ({}: {error}); every game uses umu-default",
                path.display()
            );
            Map::new()
        })
    })
}

/// The umu GAMEID of an Epic artifact (its codename, lower case), else
/// `umu-default`.
pub fn umu_game_id(artifact_id: &str) -> String {
    umu_map()
        .get(&artifact_id.to_lowercase())
        .and_then(Value::as_str)
        .unwrap_or("umu-default")
        .to_string()
}

// ---- the prepared context and its environment -----------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub python_runner_path: PathBuf,
    pub umu_binary_path: PathBuf,
    pub umu_version: String,
    pub umu_fingerprint: String,
    pub install_path: PathBuf,
    pub proton_path: PathBuf,
    pub proton_fingerprint: String,
    pub wine_prefix_path: PathBuf,
    pub prefix_generation: String,
    pub game_id: String,
    pub offline: bool,
}

/// The runtime's environment variables.
pub fn runtime_environment(context: &Context) -> Vec<(String, String)> {
    let path = |p: &Path| p.to_string_lossy().into_owned();
    [
        ("WINEPREFIX", path(&context.wine_prefix_path)),
        ("PROTONPATH", path(&context.proton_path)),
        ("STORE", "egs".into()),
        ("GAMEID", context.game_id.clone()),
        ("STEAM_COMPAT_INSTALL_PATH", path(&context.install_path)),
        ("PROTON_VERB", "waitforexitandrun".into()),
        // Proton's log holds the launch command, which carries Epic credentials.
        ("PROTON_LOG", "0".into()),
        ("PROTON_DUMP_DEBUG_COMMANDS", "0".into()),
        ("UMU_LOG", "error".into()),
        (
            "UMU_RUNTIME_UPDATE",
            if context.offline { "0" } else { "1" }.into(),
        ),
        // UMU 1.4.4 tests truthiness: "" suppresses both Zenity and the Python download.
        ("UMU_ZENITY", String::new()),
        ("UMU_NO_PROTON", "0".into()),
        ("UMU_NO_RUNTIME", "0".into()),
        ("UMU_CONTAINER_NSENTER", "0".into()),
        ("LEGENDARY_WRAPPER_EXE", String::new()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// The launch guard: launch options may not carry Epic's own authentication
/// arguments (`-AUTH_…`, `-epicapp…`, `-epicovt…`, …).
pub fn forbidden_launch_option(argument: &str) -> bool {
    // any case:
    // `^-+(?:auth_|epic(?:app|env|userid|username|sandboxid|ovt|locale))(?:[^=]*=|$)`
    let rest = argument.trim_start_matches('-');
    if rest.len() == argument.len() {
        return false;
    }
    let lower = rest.to_lowercase();
    let names = [
        "auth_",
        "epicapp",
        "epicenv",
        "epicuserid",
        "epicusername",
        "epicsandboxid",
        "epicovt",
        "epiclocale",
    ];
    // (?:[^=]*=|$): anything up to an "=", or the end
    names.iter().any(|name| {
        lower
            .strip_prefix(name)
            .is_some_and(|tail| tail.is_empty() || tail.contains('='))
    })
}

// ---- private JSON files ----------------------------------------------------

/// A regular file (no link) of at most 64 KiB.
pub fn read_private_json(file: &Path) -> std::io::Result<Value> {
    let meta = std::fs::symlink_metadata(file)?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > RECEIPT_MAX_BYTES {
        return Err(std::io::Error::other("invalid-path"));
    }
    serde_json::from_str(&std::fs::read_to_string(file)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// A 0700 folder, a 0600 temporary file, then a rename.
pub fn write_private_json(file: &Path, value: &Value) -> Result<()> {
    let directory = file
        .parent()
        .ok_or_else(|| EpicError::new("invalid-path"))?;
    create_private_dir(directory).map_err(|_| EpicError::new("invalid-path"))?;
    let meta = std::fs::symlink_metadata(directory).map_err(|_| EpicError::new("invalid-path"))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return err("invalid-path");
    }
    let temporary = directory.join(format!(".hydra-{}.tmp", uuid::Uuid::new_v4()));
    let written = (|| -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut handle = options.open(&temporary)?;
        handle.write_all(value.to_string().as_bytes())?;
        drop(handle);
        std::fs::rename(&temporary, file)
    })();
    let _ = std::fs::remove_file(&temporary);
    written.map_err(|_| EpicError::new("invalid-path"))
}

fn create_private_dir(directory: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory)
}

// ---- the receipt (linux-runtime.json) --------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub umu_version: String,
    pub umu_fingerprint: String,
    pub artifact_id: String,
    pub platform: String,
    pub build_version: Option<String>,
    pub install_path: String,
    pub wine_prefix_path: String,
    pub prefix_generation: String,
    pub proton_path: String,
    pub proton_fingerprint: String,
    pub prerequisite: Option<String>,
}

impl Receipt {
    pub fn to_json(&self) -> Value {
        let mut value = json!({
            "schemaVersion": RECEIPT_SCHEMA,
            "umuVersion": self.umu_version,
            "umuFingerprint": self.umu_fingerprint,
            "artifactId": self.artifact_id,
            "platform": self.platform,
            "buildVersion": self.build_version,
            "installPath": self.install_path,
            "winePrefixPath": self.wine_prefix_path,
            "prefixGeneration": self.prefix_generation,
            "protonPath": self.proton_path,
            "protonFingerprint": self.proton_fingerprint,
        });
        if let Some(prerequisite) = &self.prerequisite {
            value["prerequisite"] = json!(prerequisite);
        }
        value
    }

    /// The receipt's checks against the target.
    pub fn parse(value: &Value, artifact_id: &str, platform: &str) -> Option<Receipt> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        let build_version = match value.get("buildVersion") {
            Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            _ => return None,
        };
        let receipt = Receipt {
            umu_version: text("umuVersion")?,
            umu_fingerprint: text("umuFingerprint")?,
            artifact_id: text("artifactId")?,
            platform: text("platform")?,
            build_version,
            install_path: text("installPath")?,
            wine_prefix_path: text("winePrefixPath")?,
            prefix_generation: text("prefixGeneration")?,
            proton_path: text("protonPath")?,
            proton_fingerprint: text("protonFingerprint")?,
            prerequisite: text("prerequisite"),
        };
        (value.get("schemaVersion").and_then(Value::as_u64) == Some(RECEIPT_SCHEMA)
            // absolute as on Linux (a POSIX path also counts elsewhere, for
            // the tests)
            && (Path::new(&receipt.install_path).is_absolute()
                || receipt.install_path.starts_with('/'))
            && receipt.artifact_id == artifact_id
            && receipt.platform == platform)
            .then_some(receipt)
    }
}

/// `linux-runtime.json` in the artifact's managed workspace.
pub fn receipt_path(workspace: &Path) -> PathBuf {
    workspace.join(RECEIPT_FILE)
}

/// None when missing or unreadable as a receipt; an error for a file that
/// isn't a private regular file.
pub fn load_receipt(
    workspace: &Path,
    artifact_id: &str,
    platform: &str,
) -> Result<Option<Receipt>> {
    match read_private_json(&receipt_path(workspace)) {
        Ok(value) => Ok(Receipt::parse(&value, artifact_id, platform)),
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                || e.kind() == std::io::ErrorKind::InvalidData =>
        {
            Ok(None)
        }
        Err(_) => err("invalid-path"),
    }
}

// ---- Wine prefixes ---------------------------------------------------------

/// Wine's registry files are all there.
pub fn validate_prefix(prefix: &Path) -> bool {
    ["system.reg", "user.reg", "userdef.reg"]
        .iter()
        .all(|f| prefix.join(f).exists())
        && ["dosdevices", "drive_c"]
            .iter()
            .all(|d| std::fs::symlink_metadata(prefix.join(d)).is_ok_and(|m| m.is_dir()))
}

/// The prefix's user profiles (`drive_c/users/<name>`, not Public).
pub fn prefix_user_profiles(prefix: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(prefix.join("drive_c").join("users")) else {
        return Vec::new();
    };
    let mut profiles: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            name != "public" && e.path().is_dir()
        })
        .map(|e| e.path())
        .collect();
    profiles.sort();
    profiles
}

/// A valid prefix with a user profile.
pub fn prefix_ready(prefix: &Path) -> bool {
    validate_prefix(prefix) && !prefix_user_profiles(prefix).is_empty()
}

/// `<dev>:<ino>:<birth time in ms>` of the prefix folder.
#[cfg(unix)]
pub fn prefix_identity(prefix: &Path) -> std::io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(prefix)?;
    let birth = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Ok(format!(
        "{}:{}:{}",
        meta.dev(),
        meta.ino(),
        js_number(birth)
    ))
}

#[cfg(not(unix))]
pub fn prefix_identity(prefix: &Path) -> std::io::Result<String> {
    let meta = std::fs::metadata(prefix)?;
    let birth = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Ok(format!("0:0:{}", js_number(birth)))
}

/// A number as the Electron app prints it (integers without a fraction).
fn js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn valid_generation(value: &str) -> bool {
    value.len() == 36
        && value
            .bytes()
            .all(|b| matches!(b, b'a'..=b'f' | b'0'..=b'9' | b'-'))
}

/// The marker's generation when it still describes this folder.
pub fn read_prefix_generation(prefix: &Path) -> Option<String> {
    if !prefix_ready(prefix) {
        return None;
    }
    let identity = prefix_identity(prefix).ok()?;
    let value = read_private_json(&prefix.join(PREFIX_ID_FILE)).ok()?;
    (value.get("identity").and_then(Value::as_str) == Some(identity.as_str()))
        .then(|| value.get("generation")?.as_str().map(str::to_string))
        .flatten()
}

/// The marker's generation, or a new one (always new with `force_new`, e.g. a
/// prefix that was just made).
pub fn prefix_generation(prefix: &Path, force_new: bool) -> Result<String> {
    if !prefix_ready(prefix) {
        return err("compatibility-prefix-invalid");
    }
    let identity =
        prefix_identity(prefix).map_err(|_| EpicError::new("compatibility-prefix-invalid"))?;
    let marker = prefix.join(PREFIX_ID_FILE);
    match read_private_json(&marker) {
        Ok(stored) => {
            let generation = stored.get("generation").and_then(Value::as_str);
            if !force_new
                && stored.get("identity").and_then(Value::as_str) == Some(identity.as_str())
                && let Some(generation) = generation.filter(|g| valid_generation(g))
            {
                return Ok(generation.to_string());
            }
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                || e.kind() == std::io::ErrorKind::InvalidData => {}
        Err(_) => return err("invalid-path"),
    }
    let generation = uuid::Uuid::new_v4().to_string();
    write_private_json(
        &marker,
        &json!({ "generation": generation, "identity": identity }),
    )?;
    Ok(generation)
}

// ---- ownership tokens --------------------------------------------------------

/// The token's file name: `<namespace><item>.ovt`.
pub fn ownership_token_basename(object_id: &str) -> Result<String> {
    let parts: Vec<&str> = object_id.split(':').collect();
    let safe = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    match parts.as_slice() {
        [namespace, item] if safe(namespace) && safe(item) => Ok(format!("{namespace}{item}.ovt")),
        _ => err("invalid-path"),
    }
}

#[cfg(unix)]
fn owned_single_file(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid has no preconditions
    meta.nlink() == 1 && meta.uid() == unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn owned_single_file(_: &std::fs::Metadata) -> bool {
    true
}

#[cfg(unix)]
fn owned(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid has no preconditions
    meta.uid() == unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn owned(_: &std::fs::Metadata) -> bool {
    true
}

fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

/// `directory` and `name` joined as a Windows path.
fn win32_join(directory: &str, name: &str) -> String {
    let directory = directory.replace('/', "\\");
    format!("{}\\{name}", directory.trim_end_matches('\\'))
}

/// Legendary writes the game's ownership token (`-epicovt=`) into the
/// workspace's `tmp`; the game gets it as a Windows path inside the prefix.
pub struct OwnershipToken {
    token: PathBuf,
    basename: String,
    windows_directory: Option<String>,
    required: bool,
}

impl OwnershipToken {
    /// Reserve the token's place before Legendary opens it (a stale token
    /// goes), and map its folder to Windows.
    pub fn prepare(
        workspace: &Path,
        object_id: &str,
        required: bool,
        map_directory: impl FnOnce(&Path) -> Result<String>,
    ) -> Result<OwnershipToken> {
        let workspace =
            crate::paths::realpath(workspace).ok_or_else(|| EpicError::new("invalid-path"))?;
        let directory = workspace.join("tmp");
        let basename = ownership_token_basename(object_id)?;
        let token = directory.join(&basename);
        let mut windows_directory = None;
        if required {
            create_private_dir(&directory).map_err(|_| EpicError::new("invalid-path"))?;
            let meta = std::fs::symlink_metadata(&directory)
                .map_err(|_| EpicError::new("invalid-path"))?;
            if !meta.is_dir()
                || meta.file_type().is_symlink()
                || !owned(&meta)
                || crate::paths::realpath(&directory)
                    .is_none_or(|r| !crate::paths::same(&r, &directory))
            {
                return err("invalid-path");
            }
            set_mode(&directory, 0o700);
            match std::fs::symlink_metadata(&token) {
                Ok(previous) => {
                    if !previous.is_file()
                        || previous.file_type().is_symlink()
                        || !owned_single_file(&previous)
                    {
                        return err("invalid-path");
                    }
                    std::fs::remove_file(&token).map_err(|_| EpicError::new("invalid-path"))?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return err("invalid-path"),
            }
            windows_directory = Some(map_directory(&directory)?);
        }
        Ok(OwnershipToken {
            token,
            basename,
            windows_directory,
            required,
        })
    }

    /// Legendary's `-epicovt=<posix path>` becomes the Windows path.
    pub fn translate(&self, parameters: LaunchParameters) -> Result<LaunchParameters> {
        let indexes: Vec<usize> = parameters
            .args
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.get(..9)
                    .is_some_and(|p| p.eq_ignore_ascii_case("-epicovt="))
            })
            .map(|(i, _)| i)
            .collect();
        if indexes.len() != usize::from(self.required) {
            return err("invalid-response");
        }
        if !self.required {
            return Ok(parameters);
        }
        let index = indexes[0];
        let actual = &parameters.args[index][parameters.args[index].find('=').unwrap_or(0) + 1..];
        let actual = Path::new(actual);
        if !actual.is_absolute() || !crate::paths::same(&self.token, actual) {
            return err("invalid-path");
        }
        let meta =
            std::fs::symlink_metadata(&self.token).map_err(|_| EpicError::new("invalid-path"))?;
        if !meta.is_file()
            || meta.file_type().is_symlink()
            || !owned_single_file(&meta)
            || crate::paths::realpath(&self.token)
                .is_none_or(|r| !crate::paths::same(&r, &self.token))
        {
            return err("invalid-path");
        }
        set_mode(&self.token, 0o600);
        let mut args = parameters.args.clone();
        args[index] = format!(
            "-epicovt={}",
            win32_join(
                self.windows_directory.as_deref().unwrap_or_default(),
                &self.basename
            )
        );
        Ok(LaunchParameters { args, ..parameters })
    }

    /// dispose
    pub fn dispose(&self) {
        if self.required {
            let _ = std::fs::remove_file(&self.token);
        }
    }
}

/// Remove this game's token only (never the folder); the caller holds an idle
/// prefix. True when one went.
pub fn dispose_ownership_token_if_stopped(workspace: &Path, object_id: &str) -> Result<bool> {
    let basename = ownership_token_basename(object_id)?;
    let workspace =
        crate::paths::realpath(workspace).ok_or_else(|| EpicError::new("invalid-path"))?;
    let directory = workspace.join("tmp");
    let meta = match std::fs::symlink_metadata(&directory) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return err("invalid-path"),
    };
    if !meta.is_dir()
        || meta.file_type().is_symlink()
        || crate::paths::realpath(&directory).is_none_or(|r| !crate::paths::same(&r, &directory))
    {
        return err("invalid-path");
    }
    let token = directory.join(basename);
    let info = match std::fs::symlink_metadata(&token) {
        Ok(info) => info,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return err("invalid-path"),
    };
    if !info.is_file() || info.file_type().is_symlink() || !owned_single_file(&info) {
        return err("invalid-path");
    }
    std::fs::remove_file(&token).map_err(|_| EpicError::new("invalid-path"))?;
    Ok(true)
}

// ---- Linux save paths ------------------------------------------------------

/// Each existing segment found again without case when the exact name is
/// missing (two case matches are ambiguous); the missing rest is appended as
/// written.
pub fn resolve_linux_save_path(value: &Path) -> Result<PathBuf> {
    let absolute = crate::paths::normalize(value);
    let mut components = absolute.components();
    let mut current = PathBuf::new();
    for c in components.by_ref() {
        current.push(c.as_os_str());
        if matches!(c, std::path::Component::RootDir) {
            break;
        }
    }
    let segments: Vec<String> = components
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    for (index, segment) in segments.iter().enumerate() {
        let rest = |current: &Path| {
            let mut out = current.to_path_buf();
            for s in &segments[index..] {
                out.push(s);
            }
            out
        };
        let entries: Vec<String> = match std::fs::read_dir(&current) {
            Ok(entries) => entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(rest(&current)),
            Err(_) => return err("invalid-path"),
        };
        let matches: Vec<&String> = if entries.contains(segment) {
            vec![segment]
        } else {
            let lower = segment.to_lowercase();
            entries
                .iter()
                .filter(|e| e.to_lowercase() == lower)
                .collect()
        };
        match matches.as_slice() {
            [] => return Ok(rest(&current)),
            [one] => {
                current = crate::paths::realpath(&current.join(one))
                    .ok_or_else(|| EpicError::new("invalid-path"))?;
            }
            _ => return err("invalid-path"),
        }
    }
    Ok(current)
}

/// The string values of a Wine `.reg` file's keys (strings only).
fn reg_string_values(content: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut entries: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                entries.push((rest[..end].to_string(), Vec::new()));
            }
            continue;
        }
        let Some((_, values)) = entries.last_mut() else {
            continue;
        };
        // ^"?(.*?)"?=(.*)$
        let Some(eq) = line.find('=') else { continue };
        let mut key = &line[..eq];
        key = key.strip_prefix('"').unwrap_or(key);
        key = key.strip_suffix('"').unwrap_or(key);
        let raw_value = &line[eq + 1..];
        let value = if raw_value == "\"\"" {
            String::new()
        } else if raw_value.starts_with("dword:") {
            continue;
        } else if raw_value.len() >= 2 && raw_value.starts_with('"') && raw_value.ends_with('"') {
            raw_value[1..raw_value.len() - 1].to_string()
        } else {
            raw_value.to_string()
        };
        values.push((
            if key.is_empty() {
                "@".into()
            } else {
                key.to_string()
            },
            value,
        ));
    }
    entries
}

/// The profile `USERPROFILE` names in the prefix's `user.reg`
/// (`C:/users/<name>`, not a system profile), as its real folder inside
/// `drive_c/users` and its Windows path.
pub fn prefix_user_profile(prefix: &Path) -> Option<(PathBuf, String)> {
    let content = std::fs::read_to_string(prefix.join("user.reg")).ok()?;
    let raw = reg_string_values(&content)
        .into_iter()
        .find(|(key, _)| key == "Volatile Environment")?
        .1
        .into_iter()
        .find(|(name, _)| name == "USERPROFILE")?
        .1;
    if raw.trim().is_empty() {
        return None;
    }
    // posix.normalize of the slashes, trailing slashes trimmed
    let mut windows = raw.replace('\\', "/");
    while windows.contains("//") {
        windows = windows.replace("//", "/");
    }
    let windows = windows.trim_end_matches('/').to_string();
    let name = windows
        .get(..9)
        .filter(|head| head.eq_ignore_ascii_case("C:/users/"))
        .map(|_| &windows[9..])
        .filter(|name| !name.is_empty() && !name.contains('/'))?;
    let system = [
        "all users",
        "default",
        "default user",
        "defaultuser0",
        "public",
    ];
    if system.contains(&name.to_lowercase().as_str()) {
        return None;
    }
    let users = dunce::canonicalize(prefix.join("drive_c").join("users")).ok()?;
    let profile = dunce::canonicalize(users.join(name)).ok()?;
    (profile != users && profile.starts_with(&users)).then(|| (profile, windows.clone()))
}

/// Epic's save path variables inside the prefix (`profile`: the prefix's user
/// profile folder and its Windows path), with the user's shell folders from
/// `user.reg` when they moved.
pub fn linux_save_variables(
    prefix: &Path,
    profile: &Path,
    windows_profile: Option<&str>,
) -> Result<Vec<(String, PathBuf)>> {
    let mut variables: Vec<(String, PathBuf)> = vec![
        ("{userprofile}".into(), profile.to_path_buf()),
        ("{userdir}".into(), profile.join("Documents")),
        ("{usersavedgames}".into(), profile.join("Saved Games")),
        ("{appdata}".into(), profile.join("AppData").join("Local")),
        ("{roaming}".into(), profile.join("AppData").join("Roaming")),
        (
            "{locallow}".into(),
            profile.join("AppData").join("LocalLow"),
        ),
    ];
    let known: [(&str, &[&str]); 5] = [
        (
            "{userdir}",
            &["personal", "{fdd39ad0-238f-46af-adb4-6c85480369c7}"],
        ),
        (
            "{usersavedgames}",
            &["{4c5c32ff-bb9d-43b0-bf2b-84d269d740f9}"],
        ),
        ("{appdata}", &["local appdata"]),
        ("{roaming}", &["appdata"]),
        ("{locallow}", &["{a520a1a4-1780-4ff6-bd18-167343c5af16}"]),
    ];
    let mut folders: Vec<(String, String)> = Vec::new();
    match std::fs::read_to_string(prefix.join("user.reg")) {
        Ok(content) => {
            let entries = reg_string_values(&content);
            // Shell Folders (expanded) wins over User Shell Folders
            for kind in ["user shell folders", "shell folders"] {
                for (key, values) in &entries {
                    let mut normalized = key.clone();
                    while normalized.contains("\\\\") {
                        normalized = normalized.replace("\\\\", "\\");
                    }
                    if !normalized
                        .to_lowercase()
                        .ends_with(&format!("\\explorer\\{kind}"))
                    {
                        continue;
                    }
                    for (name, value) in values {
                        let name = name.to_lowercase();
                        folders.retain(|(n, _)| *n != name);
                        folders.push((name, value.clone()));
                    }
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return err("invalid-path"),
    }
    for (variable, names) in known {
        let Some(stored) = names.iter().find_map(|name| {
            folders
                .iter()
                .find(|(n, v)| n == name && !v.is_empty())
                .map(|(_, v)| v.clone())
        }) else {
            continue;
        };
        let raw = stored
            .strip_prefix("str(2):\"")
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(&stored)
            .to_string();
        let mut expanded =
            replace_ignore_case(&raw, "%USERPROFILE%", windows_profile.unwrap_or_default())
                .replace('/', "\\");
        while expanded.contains("\\\\") {
            expanded = expanded.replace("\\\\", "\\");
        }
        let bytes = expanded.as_bytes();
        if expanded.contains('%')
            || !(bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && bytes[2] == b'\\')
        {
            continue;
        }
        let drive = prefix.join("dosdevices").join(expanded[..2].to_lowercase());
        let Some(root) = crate::paths::realpath(&drive) else {
            continue;
        };
        let relative: Vec<&str> = expanded[3..].split('\\').collect();
        if relative.contains(&"..") {
            return err("invalid-path");
        }
        let mut path = root;
        for segment in relative {
            path.push(segment);
        }
        if let Some(slot) = variables.iter_mut().find(|(name, _)| name == variable) {
            slot.1 = path;
        }
    }
    variables
        .into_iter()
        .map(|(name, value)| Ok((name, resolve_linux_save_path(&value)?)))
        .collect()
}

fn replace_ignore_case(text: &str, pattern: &str, with: &str) -> String {
    let lower = text.to_lowercase();
    let needle = pattern.to_lowercase();
    let mut out = String::new();
    let mut last = 0;
    let mut search = 0;
    while let Some(found) = lower[search..].find(&needle) {
        let at = search + found;
        out.push_str(&text[last..at]);
        out.push_str(with);
        last = at + needle.len();
        search = last;
    }
    out.push_str(&text[last..]);
    out
}
