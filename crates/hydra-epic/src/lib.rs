//! The Epic Games integration.
//!
//! It runs the pinned Legendary 0.21.1 release bundled in
//! `resources/legendary` (Windows: the PyInstaller `legendary.exe` plus the
//! managed runtime, an embedded Python running `managed.py` over
//! `managed-legendary.pyz`), and keeps the Electron app's user-data layout:
//!
//! - `epic-sessions-db/`: the Epic session store (LevelDB, JSON values),
//!   keyed by sha256(JSON [environment, userId]);
//! - `epic-temporary/operation-*`: private `LEGENDARY_CONFIG_PATH` folders for
//!   `auth --code`, `list` and `status`, removed after each run;
//! - `epic-managed/<owner>/<artifact>/` and `epic-managed-previews/`: the
//!   managed install workspaces.
//!
//! Everything here is blocking: call it from worker threads.

pub mod attribution;
pub mod cancel;
pub mod cloud_saves;
pub mod download;
pub mod error;
pub mod imports;
pub mod install;
pub mod installation;
pub mod launch;
pub mod legendary;
pub mod library;
pub mod linux;
pub mod linux_runtime;
pub mod managed;
pub mod paths;
pub mod playtime;
pub mod prerequisites;
pub mod process;
pub mod protocol;
pub mod removal;
pub mod runner;
pub mod runtime;
pub mod saves;
pub mod selection;
pub mod service;
pub mod session;
pub mod snapshot;
pub mod sources;
pub mod store;
pub mod store_installs;
pub mod supervised;
pub mod sync;
pub mod time;

pub use cancel::Cancel;
pub use error::EpicError;
