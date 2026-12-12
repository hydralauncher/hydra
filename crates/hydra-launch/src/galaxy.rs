use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const DATABASE: [&str; 4] = ["GOG.com", "Galaxy", "storage", "galaxy-2.0.db"];
const INSTALLS_QUERY: &CStr = c"SELECT installs.installationPath, states.installation FROM InstalledBaseProducts installs LEFT JOIN ProductStates states ON states.productId = installs.productId";
const STATELESS_INSTALLS_QUERY: &CStr = c"SELECT installationPath, NULL FROM InstalledBaseProducts";
const OFFLINE_UNPLAYABLE: c_int = 1;
const OFFLINE: c_int = 2;
const SQLITE_OK: c_int = 0;
const SQLITE_ERROR: c_int = 1;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;
const SQLITE_OPEN_READONLY: c_int = 0x1;
const WHOLE_STATEMENT: c_int = -1;
const BUSY_TIMEOUT_MS: c_int = 250;
const PATH_COLUMN: c_int = 0;
const STATE_COLUMN: c_int = 1;

#[link(name = "winsqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        database: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_busy_timeout(database: *mut c_void, milliseconds: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        database: *mut c_void,
        sql: *const c_char,
        bytes: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const u8;
    fn sqlite3_column_bytes(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_int(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_close(database: *mut c_void) -> c_int;
}

struct Database(*mut c_void);

impl Drop for Database {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}

struct Statement(*mut c_void);

impl Drop for Statement {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}

pub(crate) fn installed_by_galaxy(executable: &Path) -> bool {
    let Some(paths) = install_paths() else {
        let gog = crate::store_copies::gog_game(executable);
        if gog {
            log::info!(
                "{} is a GOG game and Galaxy's install list can't be read: treated as a Galaxy install",
                executable.display()
            );
        }
        return gog;
    };
    let found = std::fs::canonicalize(executable).is_ok_and(|resolved| {
        paths
            .iter()
            .filter(|folder| !folder.is_empty())
            .filter_map(|folder| std::fs::canonicalize(folder).ok())
            .any(|folder| resolved.starts_with(folder))
    });
    if found {
        log::info!("{} belongs to a GOG Galaxy install", executable.display());
    }
    found
}

fn database() -> Option<PathBuf> {
    std::env::var_os("PROGRAMDATA")
        .map(PathBuf::from)
        .map(|root| DATABASE.iter().fold(root, |path, part| path.join(part)))
        .filter(|path| path.is_file())
}

fn prepare(database: &Database, query: &CStr) -> Result<Statement, c_int> {
    let mut handle = null_mut();
    let prepared = unsafe {
        sqlite3_prepare_v2(
            database.0,
            query.as_ptr(),
            WHOLE_STATEMENT,
            &mut handle,
            null_mut(),
        )
    };
    let statement = Statement(handle);
    if prepared == SQLITE_OK {
        Ok(statement)
    } else {
        Err(prepared)
    }
}

fn install_paths() -> Option<Vec<String>> {
    let Some(path) = database() else {
        return Some(Vec::new());
    };
    let name = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let mut handle = null_mut();
    let opened =
        unsafe { sqlite3_open_v2(name.as_ptr(), &mut handle, SQLITE_OPEN_READONLY, null()) };
    let database = Database(handle);
    if opened != SQLITE_OK {
        log::warn!("Could not open {} (SQLite {opened})", path.display());
        return None;
    }
    unsafe {
        sqlite3_busy_timeout(database.0, BUSY_TIMEOUT_MS);
    }
    let prepared = match prepare(&database, INSTALLS_QUERY) {
        Err(SQLITE_ERROR) => prepare(&database, STATELESS_INSTALLS_QUERY),
        prepared => prepared,
    };
    let statement = match prepared {
        Ok(statement) => statement,
        Err(error) => {
            log::warn!("Could not read {} (SQLite {error})", path.display());
            return None;
        }
    };
    let mut paths = Vec::new();
    loop {
        let step = unsafe { sqlite3_step(statement.0) };
        if step == SQLITE_DONE {
            return Some(paths);
        }
        if step != SQLITE_ROW {
            log::warn!("Could not read {} (SQLite {step})", path.display());
            return None;
        }
        let state = unsafe { sqlite3_column_int(statement.0, STATE_COLUMN) };
        if matches!(state, OFFLINE_UNPLAYABLE | OFFLINE) {
            continue;
        }
        let text = unsafe { sqlite3_column_text(statement.0, PATH_COLUMN) };
        let length = unsafe { sqlite3_column_bytes(statement.0, PATH_COLUMN) };
        if text.is_null() || length <= 0 {
            continue;
        }
        let bytes = unsafe { std::slice::from_raw_parts(text, length as usize) };
        paths.push(String::from_utf8_lossy(bytes).into_owned());
    }
}
