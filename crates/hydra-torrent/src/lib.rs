//! The torrent engine: libtorrent through the bridge. `Torrent` starts a
//! session, takes JSON requests and shuts it down.

#[allow(dead_code, unused_imports)]
mod torrent;

pub use torrent::{rewrite_api::Torrent, Options};
