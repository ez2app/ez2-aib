//! Loopback HTTP CONNECT tunnel for a `copilot` work seat (`DESIGN-copilot-work-001c4-1214`).
//! Delegates to [`crate::box_tunnel`].

pub use crate::box_tunnel::TunnelHandle;

/// Hosts `copilot 1.0.116` may connect to over `HTTPS_PROXY`.
pub const COPILOT_TUNNEL_HOSTS: &[&str] = &[
    "api.github.com",
    "api.individual.githubcopilot.com",
    "api.business.githubcopilot.com",
    "api.enterprise.githubcopilot.com",
    "github.com",
];

pub fn judge_connect(head: &str) -> Result<String, &'static str> {
    crate::box_tunnel::judge_connect(head, COPILOT_TUNNEL_HOSTS)
}

pub async fn start_tunnel() -> std::io::Result<TunnelHandle> {
    crate::box_tunnel::start_tunnel(COPILOT_TUNNEL_HOSTS).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::box_tunnel::{read_chunk, write_all_stream};
    use tokio::net::TcpStream;

    #[test]
    fn judge_allows_github_copilot_hosts_and_refuses_others() {
        assert_eq!(
            judge_connect(
                "CONNECT api.github.com:443 HTTP/1.1\r\nHost: api.github.com:443\r\n\r\n"
            ),
            Ok("api.github.com".to_owned())
        );
        assert_eq!(
            judge_connect("CONNECT api.individual.githubcopilot.com:443 HTTP/1.1\r\nHost: api.individual.githubcopilot.com:443\r\n\r\n"),
            Ok("api.individual.githubcopilot.com".to_owned())
        );
        assert_eq!(
            judge_connect("CONNECT evil.example:443 HTTP/1.1\r\nHost: evil.example:443\r\n\r\n"),
            Err("host_not_allowed")
        );
        assert_eq!(
            judge_connect("CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n"),
            Err("ip_not_allowed")
        );
    }

    #[tokio::test]
    async fn live_tunnel_refuses_disallowed_connect() {
        let th = start_tunnel().await.unwrap();
        let s = TcpStream::connect(("127.0.0.1", th.port)).await.unwrap();
        write_all_stream(
            &s,
            b"CONNECT evil.example:443 HTTP/1.1\r\nHost: evil.example:443\r\n\r\n",
        )
        .await
        .unwrap();
        let mut buf = [0u8; 64];
        let n = read_chunk(&s, &mut buf).await.unwrap();
        let resp = std::str::from_utf8(&buf[..n]).unwrap();
        assert!(resp.starts_with("HTTP/1.1 403 "), "{resp}");
        th.stop().await;
    }
}
