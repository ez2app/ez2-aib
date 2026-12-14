//! The brain box's HTTP CONNECT tunnel (`DESIGN-agy-work-001c4-1214-r2c` §C).
//!
//! Binds `127.0.0.1:0` only. Accepts `CONNECT <host>:443` only when `<host>` matches
//! [`crate::agy_box::TUNNEL_HOSTS`] in full (`daily-cloudcode-pa.googleapis.com` and
//! `oauth2.googleapis.com`, never `www.googleapis.com` or `play.googleapis.com`), resolves
//! once and connects only to public addresses, and forwards bytes without TLS inspection
//! or payload logging.

use crate::agy_box::TUNNEL_HOSTS;
use crate::egress::{http_head, Host, MAX_HEAD};
use crate::host_addr::{classify, Class};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Port `HTTPS_PROXY` tunnels for.
pub const TUNNEL_PORT: u16 = 443;

/// Generate a fresh random CSRF token (32 hex chars) for `ANTIGRAVITY_SERVER_CSRF_TOKEN` (§C).
pub fn fresh_csrf_token() -> Result<String, String> {
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).map_err(|e| format!("random token failed: {e}"))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

/// Knock on `127.0.0.1:<port>` without a CSRF token on each path prefix; if any responds
/// with anything other than `401`, refuse to open the seat (§C).
pub async fn knock_requires_401(port: u16, paths: &[&str]) -> Result<(), String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    for path in paths {
        let s = TcpStream::connect(addr)
            .await
            .map_err(|e| format!("knock connect {port}{path}: {e}"))?;
        let req =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        write_all_stream(&s, req.as_bytes())
            .await
            .map_err(|e| format!("knock write {port}{path}: {e}"))?;
        let mut buf = [0u8; 64];
        let n = read_chunk(&s, &mut buf)
            .await
            .map_err(|e| format!("knock read {port}{path}: {e}"))?;
        let line = std::str::from_utf8(&buf[..n]).unwrap_or("");
        if !line.starts_with("HTTP/1.1 401 ") && !line.starts_with("HTTP/1.0 401 ") {
            return Err(format!("knock {port}{path} did not return 401: {line:?}"));
        }
    }
    Ok(())
}

/// Judge an HTTP proxy request head for the agy brain tunnel.
///
/// Only `CONNECT <host>:443` for an exact host in [`TUNNEL_HOSTS`] passes.
pub fn judge_connect(head: &str) -> Result<String, &'static str> {
    let want = http_head(head)?;
    if !want.tunnel {
        return Err("tunnel_only");
    }
    if want.port != TUNNEL_PORT {
        return Err("port_not_443");
    }
    match want.host {
        Host::Name(name) if TUNNEL_HOSTS.contains(&name.as_str()) => Ok(name),
        Host::Name(_) => Err("host_not_allowed"),
        Host::Ip(_) => Err("ip_not_allowed"),
    }
}

/// Running loopback CONNECT tunnel for one agy work seat.
pub struct TunnelHandle {
    pub port: u16,
    stop_tx: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

impl TunnelHandle {
    /// Stop accepting new connections and signal active relays to exit.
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

/// Bind `127.0.0.1:0` and serve the agy CONNECT tunnel until [`TunnelHandle::stop`] or drop.
pub async fn start_tunnel() -> std::io::Result<TunnelHandle> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _peer)) = accepted else {
                        break;
                    };
                    let conn_stop = stop_rx.clone();
                    tokio::spawn(async move {
                        let _ = handle_conn(stream, conn_stop).await;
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

pub(crate) async fn read_chunk(stream: &TcpStream, buf: &mut [u8]) -> std::io::Result<usize> {
    loop {
        stream.readable().await?;
        match stream.try_read(buf) {
            Ok(n) => return Ok(n),
            Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e),
        }
    }
}

pub(crate) async fn write_all_stream(stream: &TcpStream, mut data: &[u8]) -> std::io::Result<()> {
    while !data.is_empty() {
        stream.writable().await?;
        match stream.try_write(data) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

async fn relay_one_way(src: &TcpStream, dst: &TcpStream) {
    let mut buf = [0u8; 16 * 1024];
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

    let addrs = match tokio::net::lookup_host((host.as_str(), TUNNEL_PORT)).await {
        Ok(it) => it.collect::<Vec<SocketAddr>>(),
        Err(_) => {
            let _ = write_all_stream(
                &client,
                b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n",
            )
            .await;
            return Ok(());
        }
    };

    let own: [IpAddr; 0] = [];
    if addrs.is_empty()
        || addrs
            .iter()
            .any(|a| classify(a.ip(), &own) != Class::Public)
    {
        let _ = write_all_stream(
            &client,
            b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n",
        )
        .await;
        return Ok(());
    }

    let upstream = match TcpStream::connect(addrs.as_slice()).await {
        Ok(s) => s,
        Err(_) => {
            let _ = write_all_stream(
                &client,
                b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n",
            )
            .await;
            return Ok(());
        }
    };

    write_all_stream(&client, b"HTTP/1.1 200 Connection Established\r\n\r\n").await?;
    let extra = &buf[head_end + 4..];
    if !extra.is_empty() {
        write_all_stream(&upstream, extra).await?;
    }

    tokio::select! {
        _ = stop_rx.changed() => {}
        _ = relay_one_way(&client, &upstream) => {}
        _ = relay_one_way(&upstream, &client) => {}
    }
    Ok(())
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn judge_allows_exact_tunnel_hosts_on_443() {
        for host in TUNNEL_HOSTS {
            let req = format!("CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443");
            assert_eq!(judge_connect(&req).as_deref(), Ok(*host), "{host}");
        }
    }

    #[test]
    fn judge_refuses_other_hosts_ports_methods_and_ips() {
        let bad = [
            "CONNECT www.googleapis.com:443 HTTP/1.1\r\nHost: www.googleapis.com:443",
            "CONNECT play.googleapis.com:443 HTTP/1.1\r\nHost: play.googleapis.com:443",
            "CONNECT evil-oauth2.googleapis.com:443 HTTP/1.1\r\nHost: evil-oauth2.googleapis.com:443",
            "CONNECT oauth2.googleapis.com.evil.com:443 HTTP/1.1\r\nHost: oauth2.googleapis.com.evil.com:443",
            "CONNECT oauth2.googleapis.com:80 HTTP/1.1\r\nHost: oauth2.googleapis.com:80",
            "CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443",
            "CONNECT [::1]:443 HTTP/1.1\r\nHost: [::1]:443",
            "GET http://oauth2.googleapis.com:443/ HTTP/1.1\r\nHost: oauth2.googleapis.com:443",
            "CONNECT oauth2.googleapis.com:443 HTTP/1.1\r\nHost: oauth2.googleapis.com:443\r\nOrigin: http://localhost",
        ];
        for req in bad {
            assert!(judge_connect(req).is_err(), "must refuse: {req}");
        }
    }

    #[tokio::test]
    async fn live_tunnel_refuses_disallowed_connect_and_non_connect() {
        let tunnel = start_tunnel().await.expect("start_tunnel");
        let addr = SocketAddr::from(([127, 0, 0, 1], tunnel.port));
        for req in [
            "CONNECT www.googleapis.com:443 HTTP/1.1\r\nHost: www.googleapis.com:443\r\n\r\n",
            "CONNECT 127.0.0.1:443 HTTP/1.1\r\nHost: 127.0.0.1:443\r\n\r\n",
            "GET http://oauth2.googleapis.com:443/ HTTP/1.1\r\nHost: oauth2.googleapis.com:443\r\n\r\n",
        ] {
            let s = TcpStream::connect(addr).await.expect("connect");
            write_all_stream(&s, req.as_bytes()).await.expect("write");
            let mut out = [0u8; 64];
            let n = read_chunk(&s, &mut out).await.expect("read");
            let resp = std::str::from_utf8(&out[..n]).unwrap_or("");
            assert!(
                resp.starts_with("HTTP/1.1 403 "),
                "expected 403 for {req:?}, got {resp:?}"
            );
        }
        tunnel.stop().await;
    }

    #[tokio::test]
    async fn knock_accepts_401_and_refuses_200() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = tokio::spawn(async move {
            for resp in [
                "HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n",
            ] {
                let (s, _) = listener.accept().await.unwrap();
                let mut tmp = [0u8; 256];
                let _ = read_chunk(&s, &mut tmp).await;
                let _ = write_all_stream(&s, resp.as_bytes()).await;
            }
        });
        assert!(knock_requires_401(port, &["/mcp"]).await.is_ok());
        assert!(knock_requires_401(port, &["/mcp"]).await.is_err());
        let _ = srv.await;
        assert_eq!(fresh_csrf_token().unwrap().len(), 32);
    }
}
