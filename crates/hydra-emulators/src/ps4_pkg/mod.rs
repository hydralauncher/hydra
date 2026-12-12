//! PS4 "fake" PKGs, read and extracted into the folder dumps shadPS4 plays.
//!
//! - `info`: the header, the entry table, the kind (game, update, add-on)
//!   from the embedded param.sfo.
//! - `crypto` and `xts`: the RSA-wrapped keys, the entry keys, AES-128-XTS
//!   on the game image.
//! - `extract`: the PFS image inside the PKG, its compressed blocks and
//!   file tree, written out per shard.
//! - `install`: worker threads that split the files, staging folders, one
//!   install at a time.
//! - `keys`: the keys from the Hydra API, kept in
//!   `<userData>/ps4-pkg-keys.json`.
//! - `job`: the one PKG job that runs at a time, with its events for the
//!   downloads list and the toasts.
//! - `actions`: check, apply an update, extract a game PKG disc, link the
//!   extracted folder.
//! - `download`: a finished download's PKGs, through
//!   `hydra_downloads::ps4_pkg`.

pub mod actions;
pub mod crypto;
pub mod download;
pub mod extract;
pub mod info;
pub mod install;
pub mod job;
pub mod keys;
mod xts;

pub use info::{Error, ErrorCode, Info, Kind, read_info};
pub use install::{
    Cancel, InstallOptions, InstallResult, assert_update_fits, install, is_pkg_path,
    read_folder_param,
};
