//! The libtorrent settings Hydra changes. The library's defaults suit a
//! small background client: they reach few peers and leave speed unused.
//! The values follow qBittorrent's where it has one.

/// `name=value` lines, with libtorrent's setting names. Most addresses a
/// tracker hands out are dead, so connecting is faster than qBittorrent's 30 a
/// second: that many would take half a minute to reach the live ones. The live
/// ones answer well before `peer_connect_timeout`.
pub const SETTINGS: &str = "\
announce_to_all_tiers=1
announce_to_all_trackers=1
stop_tracker_timeout=2
dht_bootstrap_nodes=dht.libtorrent.org:25401,dht.transmissionbt.com:6881,router.bittorrent.com:6881,router.utorrent.com:6881
connections_limit=500
connection_speed=100
torrent_connect_boost=100
min_reconnect_time=10
peer_connect_timeout=7
mixed_mode_algorithm=0
rate_limit_ip_overhead=0
disk_io_write_mode=0
unchoke_slots_limit=20
active_downloads=-1
alert_mask=0
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrent::ffi::Session;

    /// libtorrent refuses an unknown name or a value of the wrong type.
    #[test]
    fn every_setting_is_known() {
        let local = "listen_interfaces=127.0.0.1:0\nenable_dht=0\nenable_upnp=0\nenable_natpmp=0\nenable_lsd=0";
        assert!(Session::new(&format!("{SETTINGS}{local}"), None).is_ok());
        assert!(Session::new(&format!("{SETTINGS}{local}\nnot_a_setting=1"), None).is_err());
    }
}
