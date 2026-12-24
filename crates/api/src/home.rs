//! The home network: loopback, private and link-local addresses. Nothing else may connect.

use std::io;
use std::net::{IpAddr, SocketAddr};

pub fn is_home(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_loopback() || a.is_private() || a.is_link_local(),
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => is_home(IpAddr::V4(v4)),
            None => a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local(),
        },
    }
}

/// The address to listen on: one of the home network, or every address of the machine
/// (`0.0.0.0`), where [`is_home`] still decides who is answered.
pub fn listen(address: &str) -> io::Result<SocketAddr> {
    let bad = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
    let a: SocketAddr = address.parse().map_err(|_| bad(format!("--listen {address}: give an address and a port, such as 127.0.0.1:8717")))?;
    if a.ip().is_unspecified() || is_home(a.ip()) {
        return Ok(a);
    }
    Err(bad(format!("--listen {address}: that is a public address, and the API is for the home network only")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_home_addresses() {
        for a in ["127.0.0.1", "10.1.2.3", "172.16.0.9", "172.31.255.1", "192.168.1.5", "169.254.3.3", "::1", "fd00::5", "fe80::1", "::ffff:192.168.1.5"] {
            assert!(is_home(a.parse().unwrap()), "{a}");
        }
        for a in ["8.8.8.8", "172.32.0.1", "100.64.0.1", "0.0.0.0", "2001:db8::1", "::ffff:8.8.8.8", "::"] {
            assert!(!is_home(a.parse().unwrap()), "{a}");
        }
    }

    #[test]
    fn no_public_listening() {
        assert!(listen("0.0.0.0:8717").is_ok() && listen("192.168.1.5:80").is_ok() && listen("[::1]:80").is_ok());
        assert!(listen("8.8.8.8:80").is_err() && listen("[2001:db8::1]:80").is_err() && listen("localhost").is_err());
    }
}
