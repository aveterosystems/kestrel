//! Which addresses are asked: public ones, and over https only.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};

use ureq::{
    Error,
    config::Config,
    http::Uri,
    unversioned::{
        resolver::{ResolvedSocketAddrs, Resolver},
        transport::NextTimeout,
    },
};
use url::Url;

const LOCAL: &str = "This address is on this computer or its network. Only documents on the web are fetched.";

/// The address as it is asked. KiCad's libraries hold many old links without encryption, and nearly all of those
/// servers know https by now.
pub(super) fn read(address: &str) -> Result<Url, String> {
    let url = Url::parse(address.trim()).map_err(|_| "This isn't a web address.".to_owned())?;
    over_https(url)
}

/// Where a server sends us on to.
pub(super) fn next(from: &Url, to: &str) -> Result<Url, String> {
    over_https(
        from.join(to)
            .map_err(|_| "The link leads to an address that can't be read.".to_owned())?,
    )
}

fn over_https(mut url: Url) -> Result<Url, String> {
    let is_web = matches!(url.scheme(), "http" | "https");
    // Neither a name nor a password goes to anyone.
    let changed = url
        .set_scheme("https")
        .and_then(|()| url.set_username(""))
        .and_then(|()| url.set_password(None));
    if !is_web || changed.is_err() {
        return Err("This isn't a web address.".to_owned());
    }
    url.set_fragment(None);
    Ok(url)
}

/// Looks up names, and refuses those of this computer and its network. It is asked before each connection, so neither
/// a server that sends us on nor a name that changes gets around it.
#[derive(Debug)]
pub(super) struct PublicOnly;

impl Resolver for PublicOnly {
    // The time is watched from outside, as a lookup can't be stopped.
    fn resolve(&self, uri: &Uri, _: &Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, Error> {
        let host = uri.host().ok_or(Error::HostNotFound)?.trim_matches(['[', ']']);
        let found = (host, uri.port_u16().unwrap_or(443))
            .to_socket_addrs()
            .map_err(|_| Error::HostNotFound)?;
        let mut addresses = self.empty();
        for address in found.take(8) {
            if !is_public(address.ip()) {
                return Err(Error::Other(LOCAL.into()));
            }
            addresses.push(address);
        }
        if addresses.is_empty() {
            Err(Error::HostNotFound)
        } else {
            Ok(addresses)
        }
    }
}

/// Whether an address is one of the web, by the registries of IANA for addresses with a special purpose.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    let is_special = address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_documentation()
        || matches!(
            (a, b, c),
            (0 | 224.., ..) | (100, 64..=127, _) | (192, 0, 0) | (198, 18 | 19, _)
        );
    !is_special
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let parts = address.segments();
    let v4 = |high: u16, low: u16| {
        let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
        is_public_v4(Ipv4Addr::new(a, b, c, d))
    };
    match parts {
        // An address of the older kind inside of a newer one.
        [0, 0, 0, 0, 0, 0xFFFF, high, low] | [0x64, 0xFF9B, 0, 0, 0, 0, high, low] => v4(high, low),
        [0x2002, high, low, ..] => v4(high, low),
        [0x2001, 0xDB8 | 0..=0x1FF, ..] => false,
        // Everything on the web is in here so far.
        [first, ..] => first & 0xE000 == 0x2000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_are_asked() {
        let local = [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "255.255.255.255",
            "224.0.0.1",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.0.1",
            "64:ff9b::a00:1",
            "2002:7f00:1::",
        ];
        for address in local {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
        for address in [
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn links_become_https_and_lose_what_is_private() {
        let read = |address| super::read(address).map(String::from);
        assert_eq!(
            read(" http://www.ti.com/lit/a b.pdf#page=3 ").unwrap(),
            "https://www.ti.com/lit/a%20b.pdf"
        );
        assert_eq!(read("https://me:word@st.com/x").unwrap(), "https://st.com/x");
        // Another way to write 127.0.0.1.
        assert_eq!(read("http://0x7f.1/x").unwrap(), "https://127.0.0.1/x");
        for other in ["file:///etc/passwd", "ftp://ti.com/x", "tps54360.pdf", ""] {
            assert!(read(other).is_err(), "{other}");
        }
        let from = super::read("https://ti.com/a/b").unwrap();
        assert_eq!(next(&from, "../c.pdf").unwrap().as_str(), "https://ti.com/c.pdf");
        assert_eq!(next(&from, "http://other.com/").unwrap().as_str(), "https://other.com/");
        assert!(next(&from, "file:///etc/passwd").is_err());
    }
}
