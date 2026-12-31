//! The requests of a hoster script: HTTPS to its own hosts, never to this
//! computer or its network.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{
    AUTHORIZATION, COOKIE, HOST, HeaderMap, HeaderName, HeaderValue, LOCATION, USER_AGENT,
};
use reqwest::{Method, Url};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::errors::{DlError, DlResult};
use crate::user_agent;

const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const LONGEST_TIMEOUT_MS: u64 = 60_000;
const MOST_REDIRECTS: usize = 10;
const MOST_BODY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    method: String,
    url: String,
    #[serde(default)]
    headers: std::collections::HashMap<String, String>,
    body: Option<String>,
    timeout_ms: Option<u64>,
    redirect: Option<String>,
    #[serde(default)]
    discard_body: bool,
}

/// Whether `url` is HTTPS and on one of `hosts`. `*.example.com` leaves out
/// `example.com`, and `*` is any host.
pub fn allows(hosts: &[String], url: &Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(|name| matches(hosts, name))
}

fn matches(hosts: &[String], name: &str) -> bool {
    hosts.iter().any(|host| {
        host == "*"
            || host == name
            || host
                .strip_prefix('*')
                .is_some_and(|end| end.starts_with('.') && name.ends_with(end))
    })
}

/// Whether `hosts` already reach `host`, which may be a pattern itself.
pub fn covers(hosts: &[String], host: &str) -> bool {
    match host.strip_prefix('*') {
        Some("") => hosts.iter().any(|known| known == "*"),
        Some(end) => hosts.iter().any(|known| {
            known == "*"
                || known
                    .strip_prefix('*')
                    .is_some_and(|known| known.starts_with('.') && end.ends_with(known))
        }),
        None => matches(hosts, host),
    }
}

/// Whether an address is on the internet. 198.18.0.0/15 counts: some VPN apps
/// answer every DNS query with an address from it.
fn is_public(address: IpAddr) -> bool {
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

fn refused(what: &str) -> DlError {
    DlError::msg(format!("Host not allowed: {what}"))
}

/// Refuses the script's hosts when they lead to a local address. Other names
/// are the user's proxy.
struct PublicOnly {
    hosts: Vec<String>,
}

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let check = matches(&self.hosts, name.as_str());
        Box::pin(async move {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if check && !found.iter().all(|address| is_public(address.ip())) {
                return Err(refused(name.as_str()).into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

#[derive(Clone)]
pub struct Network {
    client: reqwest::Client,
    hosts: Vec<String>,
    /// Tests use a server on this computer.
    local: bool,
}

impl Network {
    pub fn new(hosts: &[String]) -> DlResult<Network> {
        Network::build(hosts, false)
    }

    #[cfg(test)]
    pub fn local(hosts: &[String]) -> Network {
        Network::build(hosts, true).unwrap()
    }

    fn build(hosts: &[String], local: bool) -> DlResult<Network> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .dns_resolver(Arc::new(PublicOnly {
                hosts: hosts.to_vec(),
            }))
            .build()?;
        Ok(Network {
            client,
            hosts: hosts.to_vec(),
            local,
        })
    }

    /// `url` when a request may go to it.
    pub fn check(&self, url: &str) -> DlResult<Url> {
        let url = Url::parse(url).map_err(|_| DlError::msg(format!("Invalid URL: {url}")))?;
        let named = url
            .host_str()
            .is_some_and(|name| matches(&self.hosts, name));
        if self.local && named {
            return Ok(url);
        }
        if !allows(&self.hosts, &url) || has_local_address(&url) {
            return Err(refused(url.as_str()));
        }
        Ok(url)
    }

    /// Refuses the link a script returned unless it is on `more` or the
    /// script's hosts, and on the internet.
    pub async fn check_link(&self, link: &str, more: &[String]) -> DlResult<()> {
        let url = Url::parse(link).map_err(|_| DlError::msg(format!("Invalid URL: {link}")))?;
        let hosts = [self.hosts.as_slice(), more].concat();
        if self.local {
            return Ok(());
        }
        if !allows(&hosts, &url) || has_local_address(&url) {
            return Err(refused(link));
        }
        let name = url.host_str().unwrap_or_default();
        // Behind a proxy, only the proxy may know the name.
        if let Ok(mut found) = tokio::net::lookup_host((name, 443)).await
            && !found.all(|address| is_public(address.ip()))
        {
            return Err(refused(link));
        }
        Ok(())
    }

    /// Runs a request of prelude.js; both sides are JSON.
    pub async fn request(&self, request: &str) -> DlResult<String> {
        let request: Request =
            serde_json::from_str(request).map_err(|error| DlError::msg(error.to_string()))?;
        let limit = request.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
        let limit = Duration::from_millis(limit.min(LONGEST_TIMEOUT_MS));
        tokio::time::timeout(limit, self.send(request))
            .await
            .unwrap_or_else(|_| {
                Err(DlError::Network {
                    message: "The request timed out".into(),
                    tls: false,
                })
            })
            .map(|response| response.to_string())
    }

    async fn send(&self, request: Request) -> DlResult<Value> {
        let invalid = |what: String| DlError::msg(format!("Invalid header: {what}"));
        let mut method = Method::from_bytes(request.method.as_bytes())
            .map_err(|error| DlError::msg(error.to_string()))?;
        let mut body = request.body;
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(user_agent::browser()));
        for (name, value) in &request.headers {
            let header =
                HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid(name.clone()))?;
            if header == HOST {
                return Err(invalid(name.clone()));
            }
            headers.insert(
                header,
                HeaderValue::from_str(value).map_err(|_| invalid(name.clone()))?,
            );
        }

        let mut url = self.check(&request.url)?;
        for _ in 0..=MOST_REDIRECTS {
            let mut sending = self
                .client
                .request(method.clone(), url.clone())
                .headers(headers.clone());
            if let Some(body) = &body {
                sending = sending.body(body.clone());
            }
            let response = sending.send().await?;
            let status = response.status().as_u16();
            let location = response
                .headers()
                .get(LOCATION)
                .filter(|_| matches!(status, 301 | 302 | 303 | 307 | 308))
                .and_then(|value| value.to_str().ok());
            if request.redirect.as_deref() != Some("manual")
                && let Some(location) = location
            {
                let next = url
                    .join(location)
                    .map_err(|_| DlError::msg(format!("Invalid redirect: {location}")))?;
                let next = self.check(next.as_str())?;
                if next.origin() != url.origin() {
                    headers.remove(AUTHORIZATION);
                    headers.remove(COOKIE);
                }
                if status == 303 || (method == Method::POST && status < 303) {
                    method = Method::GET;
                    body = None;
                }
                url = next;
                continue;
            }
            let pairs: Vec<(String, String)> = response
                .headers()
                .iter()
                .map(|(name, value)| {
                    let value = String::from_utf8_lossy(value.as_bytes());
                    (name.to_string(), value.into_owned())
                })
                .collect();
            let text = if request.discard_body {
                String::new()
            } else {
                let bytes = read_body(response, MOST_BODY_BYTES).await?;
                String::from_utf8_lossy(&bytes).into_owned()
            };
            return Ok(json!({
                "status": status,
                "url": url.as_str(),
                "headers": pairs,
                "body": text,
            }));
        }
        Err(DlError::msg("Too many redirects"))
    }
}

/// An IP address in the URL never reaches the resolver.
fn has_local_address(url: &Url) -> bool {
    url.host_str()
        .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|address| !is_public(address))
}

/// The body, or an error once it is longer than `most`.
pub async fn read_body(mut response: reqwest::Response, most: usize) -> DlResult<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > most {
            return Err(DlError::msg("The response is too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_exact_and_wildcards_cover_subdomains_only() {
        let hosts = ["a.com".to_string(), "*.b.com".to_string()];
        let allowed = |url: &str| allows(&hosts, &Url::parse(url).unwrap());
        assert!(allowed("https://a.com/x"));
        assert!(allowed("https://c.b.com/x"));
        assert!(!allowed("http://a.com/x"));
        assert!(!allowed("https://x.a.com/"));
        assert!(!allowed("https://b.com/"));
        assert!(!allowed("https://evilb.com/"));
        assert!(!allowed("https://a.com@evil.com/"));
    }

    #[test]
    fn local_addresses_are_not_public() {
        for address in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.1",
            "172.16.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.100.1.1",
            "::1",
            "::",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
        for address in ["1.1.1.1", "198.18.0.5", "2606:4700::1111", "::ffff:1.1.1.1"] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn a_literal_local_address_is_refused_even_when_listed() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let network = Network::new(&["*".to_string()]).unwrap();
        for url in [
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://2130706433/",
        ] {
            assert!(network.check(url).is_err(), "{url}");
        }
    }
}
