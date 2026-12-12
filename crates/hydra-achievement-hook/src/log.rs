use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 512 * 1024;
const USER_DATA_OVERRIDE: &str = "HYDRA_USER_DATA";
const USER_DATA_FOLDER: &str = "hydralauncher-native";
const LOGS_FOLDER: &str = "logs";
const LOG_FILE: &str = "achievement-hook.txt";
const OLD_LOG_FILE: &str = "achievement-hook.old.txt";
const LOGS_VARIABLE: &str = "HYDRA_HOOK_LOGS";
const LOGS_POINTER: &str = "logs-folder.txt";

static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn data_folder() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|folder| folder.join("hydra-neo").join("achievement-hook"))
}

fn windows_path(path: &str) -> PathBuf {
    if path.starts_with('/') {
        PathBuf::from(format!("Z:{}", path.replace('/', "\\")))
    } else {
        PathBuf::from(path)
    }
}

fn default_logs_folder() -> Option<PathBuf> {
    let user_data = std::env::var_os(USER_DATA_OVERRIDE)
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("APPDATA").map(|folder| PathBuf::from(folder).join(USER_DATA_FOLDER))
        })?;
    Some(user_data.join(LOGS_FOLDER))
}

fn logs_folder() -> Option<PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            std::env::var(LOGS_VARIABLE)
                .ok()
                .or_else(|| {
                    data_folder()
                        .and_then(|folder| std::fs::read_to_string(folder.join(LOGS_POINTER)).ok())
                })
                .map(|named| named.trim().to_string())
                .filter(|named| !named.is_empty())
                .map(|named| windows_path(&named))
                .or_else(default_logs_folder)
        })
        .clone()
}

pub(crate) fn write(message: &str) {
    let Some(folder) = logs_folder() else {
        return;
    };
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let path = folder.join(LOG_FILE);
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        let _ = std::fs::rename(&path, folder.join(OLD_LOG_FILE));
    }
    let file = OpenOptions::new().create(true).append(true).open(&path);
    if let Ok(mut file) = file {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{seconds}] [{}] {message}", std::process::id());
    }
}

macro_rules! info {
    ($($arg:tt)*) => {
        $crate::log::write(&format!($($arg)*))
    };
}

pub(crate) use info;
