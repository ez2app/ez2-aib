//! Loopback HTTP CONNECT tunnel for a `grok` work seat (`DESIGN-grok-work-001c4-1214` §A).
//!
//! Binds `127.0.0.1:0` only. Allows `CONNECT <host>:443` only when `<host>` matches
//! [`GROK_TUNNEL_HOSTS`] in full (`api.x.ai`, `accounts.x.ai`), resolves once and connects
//! only to public addresses, and forwards bytes without TLS inspection or payload logging.

use crate::egress::{http_head, Host, MAX_HEAD};
use crate::host_addr::{classify, Class};
use std::io::ErrorKind;
use std::net::SocketAddr;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Hosts `grok 1.0.100` may connect to over `HTTPS_PROXY` (measured on 1.0.100).
pub const GROK_TUNNEL_HOSTS: &[&str] = &["api.x.ai", "accounts.x.ai"];

/// Port `HTTPS_PROXY` tunnels for.
pub const TUNNEL_PORT: u16 = 443;

/// Judge an HTTP proxy request head for the grok work tunnel.
pub fn judge_connect(head: &str) -> Result<String, &'static str> {
    let want = http_head(head)?;
    if !want.tunnel {
        return Err("tunnel_only");
    }
    if want.port != TUNNEL_PORT {
        return Err("port_not_443");
    }
    match want.host {
        Host::Name(name) if GROK_TUNNEL_HOSTS.contains(&name.as_str()) => Ok(name),
        Host::Name(_) => Err("host_not_allowed"),
        Host::Ip(_) => Err("ip_not_allowed"),
    }
}

/// Running loopback CONNECT tunnel for one grok work seat.
pub struct TunnelHandle {
    pub port: u16,
    stop_tx: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

impl TunnelHandle {
    pub async fn stop(mut self) {
        let _ = self.stop_tx.send(true);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for TunnelHandle {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
    }
}

/// Start the loopback CONNECT tunnel on `127.0.0.1:0`.
pub async fn start_tunnel() -> std::io::Result<TunnelHandle> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { break; };
                    let rx = stop_rx.clone();
                    tokio::spawn(async move {
                        let _ = handle_conn(stream, rx).await;
                    });
                }
            }
        }
    });
    Ok(TunnelHandle {
        port,
        stop_tx,
        task: Some(task),
    })
}

async fn read_chunk(stream: &TcpStream, buf: &mut [u8]) -> std::io::Result<usize> {
    loop {
        stream.readable().await?;
        match stream.try_read(buf) {
            Ok(n) => return Ok(n),
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e),
        }
    }
}

async fn write_all_stream(stream: &TcpStream, mut data: &[u8]) -> std::io::Result<()> {
    while !data.is_empty() {
        stream.writable().await?;
        match stream.try_write(data) {
            Ok(0) => return Err(std::io::Error::from(ErrorKind::WriteZero)),
            Ok(n) => data = &data[n..],
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

async fn handle_conn(client: TcpStream, mut stop_rx: watch::Receiver<bool>) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    let head_end = loop {
        if let Some(pos) = find_head_end(&buf) {
            break pos;
        }
        if buf.len() >= MAX_HEAD {
            let _ = write_all_stream(
                &client,
                b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n",
            )
            .await;
            return Ok(());
        }
        let n = tokio::select! {
            _ = stop_rx.changed() => return Ok(()),
            res = read_chunk(&client, &mut tmp) => res?,
        };
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
    };

    let head = match std::str::from_utf8(&buf[..head_end]) {
        Ok(s) => s,
        Err(_) => {
            let _ = write_all_stream(
                &client,
                b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n",
            )
            .await;
            return Ok(());
        }
    };

    let host = match judge_connect(head) {
        Ok(h) => h,
        Err(_) => {
            let _ = write_all_stream(
                &client,
                b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n",
            )
            .await;
            return Ok(());
        }
    };

    let addrs = tokio::net::lookup_host((host.as_str(), TUNNEL_PORT)).await?;
    let mut public_addrs: Vec<SocketAddr> = addrs
        .filter(|a| classify(a.ip(), &[]) == Class::Public)
        .collect();
    if public_addrs.is_empty() {
        let _ = write_all_stream(
            &client,
            b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n",
        )
        .await;
        return Ok(());
    }

    let target = public_addrs.remove(0);
    let upstream = TcpStream::connect(target).await?;
    write_all_stream(
        &client,
        b"HTTP/1.1 200 Connection Established\r\nConnection: close\r\n\r\n",
    )
    .await?;

    tokio::select! {
        _ = stop_rx.changed() => {}
        _ = relay(&client, &upstream) => {}
        _ = relay(&upstream, &client) => {}
    }
    Ok(())
}

async fn relay(src: &TcpStream, dst: &TcpStream) {
    let mut buf = [0u8; 8192];
    loop {
        match read_chunk(src, &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if write_all_stream(dst, &buf[..n]).await.is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn judge_allows_xai_hosts_and_refuses_others() {
        assert_eq!(
            judge_connect("CONNECT api.x.ai:443 HTTP/1.1\r\nHost: api.x.ai:443\r\n\r\n"),
            Ok("api.x.ai".to_owned())
        );
        assert_eq!(
            judge_connect("CONNECT accounts.x.ai:443 HTTP/1.1\r\nHost: accounts.x.ai:443\r\n\r\n"),
            Ok("accounts.x.ai".to_owned())
        );
        assert_eq!(
            judge_connect("CONNECT evil.example:443 HTTP/1.1\r\nHost: evil.example:443\r\n\r\n"),
            Err("host_not_allowed")
        );
        assert_eq!(
            judge_connect("CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n"),
            Err("ip_not_allowed")
        );
        assert!(judge_connect("GET https://api.x.ai/ HTTP/1.1\r\nHost: api.x.ai\r\n\r\n").is_err());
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
