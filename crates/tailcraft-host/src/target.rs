use std::net::{Ipv4Addr, SocketAddr};

/// Where the helper should forward tunnel connections: the Java listener itself,
/// or loopback when the listener is bound to every interface.
pub fn forward_target(java: SocketAddr) -> SocketAddr {
    if java.ip().is_unspecified() {
        SocketAddr::from((Ipv4Addr::LOCALHOST, java.port()))
    } else {
        java
    }
}

/// Whether a player connected through the tunnel. The helper dials `target`, so
/// tunnel connections arrive from the target's own IP (loopback in the usual setup).
pub fn is_tunnel_peer(peer: SocketAddr, target: SocketAddr) -> bool {
    peer.ip().to_canonical() == target.ip().to_canonical()
}

#[cfg(test)]
mod tests {
    use super::{forward_target, is_tunnel_peer};
    use std::net::SocketAddr;

    fn target(java: &str) -> String {
        forward_target(java.parse::<SocketAddr>().unwrap()).to_string()
    }

    #[test]
    fn unspecified_ipv4_becomes_loopback() {
        assert_eq!(target("0.0.0.0:25565"), "127.0.0.1:25565");
    }

    #[test]
    fn unspecified_ipv6_becomes_ipv4_loopback() {
        assert_eq!(target("[::]:25570"), "127.0.0.1:25570");
    }

    #[test]
    fn loopback_is_kept() {
        assert_eq!(target("127.0.0.1:25565"), "127.0.0.1:25565");
        assert_eq!(target("[::1]:25565"), "[::1]:25565");
    }

    #[test]
    fn specific_address_is_kept() {
        assert_eq!(target("192.0.2.10:25565"), "192.0.2.10:25565");
    }

    fn tunnel(peer: &str, target: &str) -> bool {
        is_tunnel_peer(peer.parse().unwrap(), target.parse().unwrap())
    }

    #[test]
    fn loopback_peer_is_tunnel_when_target_is_loopback() {
        assert!(tunnel("127.0.0.1:51234", "127.0.0.1:25565"));
        assert!(tunnel("[::ffff:127.0.0.1]:51234", "127.0.0.1:25565"));
    }

    #[test]
    fn remote_peer_is_not_tunnel() {
        assert!(!tunnel("192.0.2.50:51234", "127.0.0.1:25565"));
        assert!(!tunnel("203.0.113.7:51234", "192.0.2.10:25565"));
    }

    #[test]
    fn peer_from_specific_target_ip_is_tunnel() {
        assert!(tunnel("192.0.2.10:51234", "192.0.2.10:25565"));
        assert!(!tunnel("127.0.0.1:51234", "192.0.2.10:25565"));
    }
}
