use super::ffi::Result;
use data_encoding::{BASE32_NOPAD, HEXLOWER};
use serde_json::Value;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, UdpSocket};

const DEFAULT_METADATA_TIMEOUT_MS: i64 = 30_000;
const MIN_METADATA_TIMEOUT_MS: i64 = 5_000;
const MAX_METADATA_TIMEOUT_MS: i64 = 120_000;
const MAX_MAGNET_LENGTH: usize = 8192;
const HEX_INFO_HASH_LENGTH: usize = 40;
const BASE32_INFO_HASH_LENGTH: usize = 32;

const PORTS_TO_TRY: u16 = 10;

/// A port this computer lets the session listen on: `preferred`, one of the
/// ports after it, or any free one. Windows reserves whole port ranges (for
/// Hyper-V, WSL and Docker), and libtorrent doesn't try another port when one
/// of those is refused: the session would then never reach a peer.
pub fn usable_port(preferred: u16) -> u16 {
    let usable = |port: u16| {
        let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).ok()?;
        let port = tcp.local_addr().ok()?.port();
        UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).ok()?;
        Some(port)
    };
    (preferred..=preferred.saturating_add(PORTS_TO_TRY))
        .chain(std::iter::repeat_n(0, usize::from(PORTS_TO_TRY)))
        .find_map(usable)
        .unwrap_or(preferred)
}

/// This computer's addresses on the network that reaches the internet. Given
/// every address, libtorrent sends each uTP connection from a random one of
/// them: those of virtual adapters (WSL, Hyper-V, Docker) reach nobody, and
/// next to a VPN's the plain one goes around it. Connecting a UDP socket sends
/// nothing, it only asks the system for the route.
pub fn internet_addresses() -> Vec<IpAddr> {
    let routes: [(IpAddr, IpAddr); 2] = [
        (
            Ipv4Addr::UNSPECIFIED.into(),
            Ipv4Addr::new(1, 1, 1, 1).into(),
        ),
        (
            Ipv6Addr::UNSPECIFIED.into(),
            Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111).into(),
        ),
    ];
    routes
        .into_iter()
        .filter_map(|(any, internet)| {
            let socket = UdpSocket::bind((any, 0)).ok()?;
            socket.connect((internet, 53)).ok()?;
            Some(socket.local_addr().ok()?.ip())
        })
        .filter(|address| !address.is_unspecified() && !address.is_loopback())
        .collect()
}

pub fn additional_trackers(
    existing: &[(String, i32)],
    custom: &[String],
    fallback: &[String],
) -> Vec<(String, i32)> {
    let mut known: HashSet<String> = existing.iter().map(|(url, _)| url.clone()).collect();
    let mut tiers: Vec<i32> = existing.iter().map(|(_, tier)| *tier).collect();
    let mut result = Vec::new();
    for tracker in custom {
        if known.insert(tracker.clone()) {
            result.push((tracker.clone(), 0));
            tiers.push(0);
        }
    }
    let fallback_tier = tiers.iter().max().map(|t| t + 1).unwrap_or(0);
    for tracker in fallback {
        if known.insert(tracker.clone()) {
            result.push((tracker.clone(), fallback_tier));
        }
    }
    result
}
pub fn trackers(value: &Value) -> Result<Vec<String>> {
    if value.is_null() {
        return Ok(vec![]);
    }
    value
        .as_array()
        .ok_or("invalid_trackers")?
        .iter()
        .map(|v| {
            let s = v.as_str().ok_or("invalid_trackers")?;
            let (scheme, rest) = s.split_once("://").ok_or("invalid_trackers")?;
            if !["http", "https", "udp", "ws", "wss"]
                .contains(&scheme.to_ascii_lowercase().as_str())
                || rest
                    .split(['/', '?', '#'])
                    .next()
                    .unwrap_or_default()
                    .is_empty()
                || s.contains('\0')
            {
                return Err("invalid_trackers".into());
            }
            Ok(s.to_string())
        })
        .collect()
}
pub fn indices(value: &Value) -> Result<Option<Vec<i64>>> {
    if value.is_null() {
        return Ok(None);
    }
    let mut result = value
        .as_array()
        .ok_or("invalid_file_indices")?
        .iter()
        .map(|v| v.as_i64().ok_or_else(|| "invalid_file_indices".into()))
        .collect::<Result<Vec<_>>>()?;
    result.sort_unstable();
    result.dedup();
    Ok(Some(result))
}
// Python int() compatibility for configuration inputs (not file indices).
pub fn integer(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_bool().map(i64::from))
        .or_else(|| v.as_f64().filter(|n| n.is_finite()).map(|n| n as i64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}
pub fn timeout(v: &Value) -> u64 {
    integer(v)
        .unwrap_or(DEFAULT_METADATA_TIMEOUT_MS)
        .clamp(MIN_METADATA_TIMEOUT_MS, MAX_METADATA_TIMEOUT_MS) as u64
}
/// A magnet and its v1 info hash as lowercase hex, however it is written.
pub fn magnet(value: &Value) -> Result<(String, String)> {
    let s = value.as_str().ok_or("invalid_magnet")?.trim();
    if !s.starts_with("magnet:") || s.chars().count() > MAX_MAGNET_LENGTH {
        return Err("invalid_magnet".into());
    }
    let parsed = reqwest::Url::parse(s).map_err(|_| "invalid_magnet")?;
    for (key, value) in parsed.query_pairs() {
        if key != "xt" {
            continue;
        }
        if let Some(hash) = value.strip_prefix("urn:btih:") {
            let hash = hash.trim();
            if hash.len() == HEX_INFO_HASH_LENGTH && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok((s.into(), hash.to_ascii_lowercase()));
            }
            if hash.len() == BASE32_INFO_HASH_LENGTH {
                if let Ok(bytes) = BASE32_NOPAD.decode(hash.to_ascii_uppercase().as_bytes()) {
                    return Ok((s.into(), HEXLOWER.encode(&bytes)));
                }
            }
        }
    }
    Err("invalid_magnet".into())
}
/// libtorrent's listen and outgoing interfaces for the user's choice, or for
/// `own` addresses (every address without any) when there is none.
pub fn binding(value: &Value, port: u16, own: &[IpAddr]) -> (String, String) {
    let interface = value.as_str().unwrap_or_default().trim();
    if interface.is_empty() {
        let listen = if own.is_empty() {
            format!("0.0.0.0:{port},[::]:{port}")
        } else {
            let own: Vec<_> = own
                .iter()
                .map(|address| SocketAddr::new(*address, port).to_string())
                .collect();
            own.join(",")
        };
        return (listen, String::new());
    }
    let tokens: Vec<_> = interface
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    let listen = tokens
        .iter()
        .map(|t| {
            if t.contains(':') {
                format!("[{t}]:{port}")
            } else {
                format!("{t}:{port}")
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    (listen, tokens.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn listens_on_both_address_families() {
        let (listen, outgoing) = binding(&Value::Null, 5881, &[]);
        assert_eq!(listen, "0.0.0.0:5881,[::]:5881");
        assert_eq!(outgoing, "");
        let own = [
            "192.168.1.2".parse().unwrap(),
            "2001:db8::2".parse().unwrap(),
        ];
        let (listen, outgoing) = binding(&json!(""), 5881, &own);
        assert_eq!(listen, "192.168.1.2:5881,[2001:db8::2]:5881");
        assert_eq!(outgoing, "");
        let (listen, outgoing) = binding(&json!("10.0.0.2, fd00::2"), 5881, &own);
        assert_eq!(listen, "10.0.0.2:5881,[fd00::2]:5881");
        assert_eq!(outgoing, "10.0.0.2,fd00::2");
    }

    #[test]
    fn both_spellings_of_an_info_hash_are_the_same() {
        let hash = |text: &str| magnet(&json!(format!("magnet:?xt=urn:btih:{text}"))).map(|m| m.1);
        let hex = "00443214c74254b635cf84653a56d7c675be77df";
        assert_eq!(hash(&hex.to_uppercase()).unwrap(), hex);
        assert_eq!(hash("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567").unwrap(), hex);
        assert_eq!(hash("abcdefghijklmnopqrstuvwxyz234567").unwrap(), hex);
        assert!(hash("abcdefghijklmnopqrstuvwxyz234561").is_err());
    }

    #[test]
    fn a_taken_port_is_replaced() {
        let taken = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let usable = usable_port(port);
        assert_ne!(usable, port);
        assert_ne!(usable, 0);
    }

    #[test]
    fn built_in_trackers_are_valid_and_unique() {
        let list: Value = serde_json::from_str(include_str!("trackers.json")).unwrap();
        let parsed = trackers(&list).unwrap();
        let unique: HashSet<_> = parsed.iter().collect();
        assert_eq!(unique.len(), parsed.len());
    }
}
