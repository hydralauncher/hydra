//! Hydra's downloads.
//!
//! - [`http`]: one file over HTTP with retries, stall detection, resume
//!   (verified overlap, If-Range) and parallel byte ranges whose progress
//!   survives restarts ([`range_state`]).
//! - [`throttle`]: the shared speed limit.
//! - [`filename`]: Content-Disposition and URL file names.
//! - [`hosters`]: direct links from file hosters' pages.
//! - [`debrid`]: Real-Debrid, AllDebrid, Premiumize and TorBox.
//! - [`errors`]: download error keys and the messages the UI shows.
//! - [`user_agent`]: the browser User-Agent sent to hosters.

pub mod batch;
pub mod connections;
pub mod debrid;
pub mod errors;
pub mod eta;
pub mod extraction;
pub mod filename;
pub mod global_trackers;
pub mod hosters;
pub mod http;
pub mod installer;
pub mod layout;
pub mod manager;
pub mod ps4_pkg;
mod public_hosts;
pub mod range_state;
pub mod removal;
pub mod segments;
pub mod throttle;
pub mod torbox_batch;
pub mod transfer;
pub mod user_agent;
