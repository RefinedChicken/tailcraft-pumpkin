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

#[cfg(test)]
mod tests {
    use super::forward_target;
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
}
