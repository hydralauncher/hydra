//! Keeps a download on the internet: neither a hoster's redirect nor its DNS
//! can lead it to this computer or its network.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, PoisonError, RwLock};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{ClientBuilder, Url, redirect};

const MOST_REDIRECTS: usize = 10;

/// The names that may only lead to public addresses. Not every name: the
/// user's proxy can be on their own network.
static GUARDED: RwLock<BTreeSet<String>> = RwLock::new(BTreeSet::new());

pub fn guard(name: &str) {
    let mut guarded = GUARDED.write().unwrap_or_else(PoisonError::into_inner);
    guarded.insert(name.to_ascii_lowercase());
}

fn is_guarded(name: &str) -> bool {
    let guarded = GUARDED.read().unwrap_or_else(PoisonError::into_inner);
    guarded.contains(&name.to_ascii_lowercase())
}

/// The builder of a client that downloads files.
pub fn client_builder() -> ClientBuilder {
    reqwest::Client::builder()
        .dns_resolver(Arc::new(GuardedNames))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > MOST_REDIRECTS {
                return attempt.error("Too many redirects");
            }
            // A link that starts on the user's network may stay there.
            if attempt.previous().last().is_some_and(is_local) {
                return attempt.follow();
            }
            // Names such as `localhost` are refused, not guarded: the user's
            // proxy can have one.
            if is_local(attempt.url()) {
                return attempt.error("The link redirects to a local address");
            }
            if let Some(name) = attempt.url().host_str() {
                guard(name);
            }
            attempt.follow()
        }))
}

struct GuardedNames;

impl Resolve for GuardedNames {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if is_guarded(name.as_str()) && !found.iter().all(|address| is_public(address.ip())) {
                return Err(format!("{} leads to a local address", name.as_str()).into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// Whether an address is on the internet. 198.18.0.0/15 counts: some VPN apps
/// answer every DNS query with an address from it.
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(a == 0
                || (a == 100 && (64..128).contains(&b))
                || v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast())
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = embedded_v4(v6) {
                return is_public(v4.into());
            }
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
                || v6.is_multicast())
        }
    }
}

/// The IPv4 address in a mapped (::ffff:0:0/96) or NAT64 (64:ff9b::/96) one.
fn embedded_v4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    let nat64 = s[..6] == [0x64, 0xff9b, 0, 0, 0, 0];
    let [a, b] = s[6].to_be_bytes();
    let [c, d] = s[7].to_be_bytes();
    v6.to_ipv4_mapped()
        .or_else(|| nat64.then(|| Ipv4Addr::new(a, b, c, d)))
}

/// An IP address in the URL never reaches the resolver.
pub fn has_local_address(url: &Url) -> bool {
    url.host_str()
        .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|address| !is_public(address))
}

/// A local address, or a name without a dot, which only local names are.
fn is_local(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(address) => !is_public(address),
        Err(_) => !host.trim_end_matches('.').contains('.'),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    /// A server on this computer that redirects to `location`.
    fn redirects_to(location: &str) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answer = match location {
            "" => "HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string(),
            _ => format!(
                "HTTP/1.1 302 Found\r\nlocation: {location}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            ),
        };
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.read(&mut [0; 2048]);
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        port
    }

    #[tokio::test]
    async fn a_redirect_cannot_reach_this_computer() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let start = SocketAddr::from(([127, 0, 0, 1], 0));
        let client = client_builder()
            .no_proxy()
            .resolve("internet.example", start)
            .build()
            .unwrap();
        let file = redirects_to("");
        for target in ["127.0.0.1", "[::1]", "localhost"] {
            let port = redirects_to(&format!("http://{target}:{file}/"));
            let sent = client
                .get(format!("http://internet.example:{port}/"))
                .send()
                .await;
            assert!(sent.is_err(), "{target}");
        }
        // a refused name still works for the user's proxy
        assert!(!is_guarded("localhost"));
        let local = format!("http://localhost:{file}/");
        assert!(client.get(&local).send().await.is_ok());
        // a name that leads here
        guard("localhost");
        let client = client_builder().no_proxy().build().unwrap();
        assert!(client.get(&local).send().await.is_err());
    }

    #[tokio::test]
    async fn a_local_link_still_works() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = client_builder().no_proxy().build().unwrap();
        let file = redirects_to("");
        let port = redirects_to(&format!("http://127.0.0.1:{file}/"));
        let sent = client.get(format!("http://127.0.0.1:{port}/")).send().await;
        assert!(sent.unwrap().status().is_success());
    }
}
