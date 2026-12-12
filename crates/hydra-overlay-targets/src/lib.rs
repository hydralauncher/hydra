#![cfg(windows)]

mod collect;
mod module;

pub use collect::{CollectError, Collected, collect, collect_d3d12_queue, collect_dxgi, describe};
pub use module::{
    Located, ModuleIdentity, Resolution, address_of, locate, path_of, resolve, stamp_of,
};
