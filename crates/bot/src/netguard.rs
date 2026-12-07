//! Addresses typed on the dashboard (status panel websites, player count,
//! Minecraft server) are reached by the bot. They must never let a client of
//! the panel make the bot reach the host's own network: loopback, private
//! ranges, Docker networks, cloud metadata (169.254.169.254)… Only public
//! addresses are allowed, checked after DNS resolution and on every redirect.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
    redirect,
};

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        // Carrier-grade NAT, benchmarking, reserved.
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (b == 18 || b == 19))
        || a >= 240
        // IETF protocol assignments.
        || (a == 192 && b == 0 && ip.octets()[2] == 0))
}

/// Is this address on the public internet?
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return is_public_v4(v4);
            }
            let first = ip.segments()[0];
            // NAT64 embeds an IPv4 address.
            if ip.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let [.., c, d] = ip.segments();
                let v4 = Ipv4Addr::new((c >> 8) as u8, c as u8, (d >> 8) as u8, d as u8);
                return is_public_v4(v4);
            }
            !(ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_multicast()
                || (first & 0xfe00) == 0xfc00 // unique local
                || (first & 0xffc0) == 0xfe80 // link local
                || first == 0x2001 && ip.segments()[1] == 0x0db8 // documentation
                || ip == Ipv6Addr::UNSPECIFIED)
        }
    }
}

/// A URL whose host, when written as an IP address, is public. Host names
/// are checked when they are resolved.
fn url_allowed(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && match url.host() {
            Some(url::Host::Ipv4(ip)) => is_public_v4(ip),
            Some(url::Host::Ipv6(ip)) => is_public(IpAddr::V6(ip)),
            Some(url::Host::Domain(domain)) => {
                let domain = domain.trim_end_matches('.').to_ascii_lowercase();
                domain != "localhost" && !domain.ends_with(".localhost")
            }
            None => false,
        }
}

/// Resolves host names to their public addresses only.
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|addr| is_public(addr.ip()))
                .collect();
            if addrs.is_empty() {
                return Err(format!("{} has no public address", name.as_str()).into());
            }
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

/// HTTP client for addresses typed on the dashboard.
pub fn client() -> reqwest::Client {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if url_allowed(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("redirect to a private address")
        }
    });
    reqwest::Client::builder()
        .dns_resolver(Arc::new(PublicOnly))
        .redirect(policy)
        .connect_timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_default()
}

/// Sends a GET to a dashboard address, refused when it is not public.
pub async fn get(
    client: &reqwest::Client,
    url: &str,
    timeout: Duration,
) -> Option<reqwest::Response> {
    let parsed = Url::parse(url).ok()?;
    if !url_allowed(&parsed) {
        return None;
    }
    client.get(parsed).timeout(timeout).send().await.ok()
}

/// The first public address of `host:port`, for raw connections.
pub async fn public_socket(host: &str, port: u16) -> Option<SocketAddr> {
    tokio::net::lookup_host((host, port))
        .await
        .ok()?
        .find(|addr| is_public(addr.ip()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.0.0.5",
            "172.17.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "64:ff9b::7f00:1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "8.8.8.8", "2606:4700::1111", "::ffff:1.1.1.1"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        let url = |u: &str| url_allowed(&Url::parse(u).unwrap());
        assert!(url("https://example.com/status"));
        assert!(!url("http://127.0.0.1:8080/"));
        assert!(!url("http://[::1]/"));
        assert!(!url("http://localhost:3000/"));
        assert!(!url("http://169.254.169.254/latest/meta-data"));
        assert!(!url("file:///etc/passwd"));
    }
}
