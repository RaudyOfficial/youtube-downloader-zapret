//! Локальный HTTP-прокси (CONNECT + обычный HTTP), который резолвит имена
//! через DoH. yt-dlp запускается с `--proxy http://127.0.0.1:<port>`.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use crate::doh;

static PORT: OnceLock<u16> = OnceLock::new();

/// Запускает прокси один раз за время жизни процесса и возвращает его порт.
pub fn ensure_started() -> Option<u16> {
    if let Some(p) = PORT.get() {
        return Some(*p);
    }
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    thread::spawn(move || {
        for conn in listener.incoming() {
            if let Ok(stream) = conn {
                thread::spawn(move || {
                    let _ = handle_client(stream);
                });
            }
        }
    });
    let _ = PORT.set(port);
    Some(port)
}

fn handle_client(mut client: TcpStream) -> io::Result<()> {
    let _ = client.set_nodelay(true);
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    loop {
        let n = client.read(&mut tmp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if find_subsequence(&buf, b"\r\n\r\n").is_some() || buf.len() > 65536 {
            break;
        }
    }

    let head_end = match find_subsequence(&buf, b"\r\n\r\n") {
        Some(p) => p,
        None => return Ok(()),
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let rest = buf[head_end + 4..].to_vec();

    let mut lines = head.split("\r\n");
    let request = lines.next().unwrap_or("");
    let mut parts = request.split(' ');
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    let target_stream = match connect_target(method, target) {
        Ok(s) => s,
        Err(_) => {
            let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n");
            return Ok(());
        }
    };

    if method.eq_ignore_ascii_case("CONNECT") {
        let (mut upstream, _) = target_stream;
        client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?;
        if !rest.is_empty() {
            upstream.write_all(&rest)?;
        }
        client.flush()?;
        pipe(client, upstream);
        return Ok(());
    }

    // Обычный HTTP: переписываем абсолютный URL в путь.
    let (mut upstream, path) = target_stream;
    let rest_headers: Vec<&str> = lines.collect();
    let mut out = format!("{method} {path} HTTP/1.1\r\n");
    for h in rest_headers {
        out.push_str(h);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    upstream.write_all(out.as_bytes())?;
    if !rest.is_empty() {
        upstream.write_all(&rest)?;
    }
    upstream.flush()?;
    pipe(client, upstream);
    Ok(())
}

fn connect_target(method: &str, target: &str) -> io::Result<(TcpStream, String)> {
    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port(target, 443);
        let stream = connect_any(&host, port)?;
        Ok((stream, String::new()))
    } else {
        let rest = target.strip_prefix("http://").unwrap_or(target);
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = split_host_port(hostport, 80);
        let stream = connect_any(&host, port)?;
        Ok((stream, path.to_string()))
    }
}

fn split_host_port(s: &str, default: u16) -> (String, u16) {
    if let Some((h, p)) = s.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return (h.trim_matches(|c| c == '[' || c == ']').to_string(), port);
        }
    }
    (s.trim_matches(|c| c == '[' || c == ']').to_string(), default)
}

fn connect_any(host: &str, port: u16) -> io::Result<TcpStream> {
    let ips = doh::resolve(host)?;
    let mut last = io::Error::new(io::ErrorKind::NotFound, "нет адресов");
    for ip in ips {
        let addr = SocketAddr::new(ip, port);
        match TcpStream::connect_timeout(&addr, Duration::from_secs(12)) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn pipe(client: TcpStream, upstream: TcpStream) {
    let (c2, u2) = match (client.try_clone(), upstream.try_clone()) {
        (Ok(c), Ok(u)) => (c, u),
        _ => {
            let mut c = client;
            let mut u = upstream;
            let _ = io::copy(&mut c, &mut u);
            return;
        }
    };
    let mut src = client;
    let mut dst = upstream;
    let t = thread::spawn(move || {
        let mut u = u2;
        let mut c = c2;
        let _ = io::copy(&mut u, &mut c);
        let _ = c.shutdown(Shutdown::Both);
    });
    let _ = io::copy(&mut src, &mut dst);
    let _ = dst.shutdown(Shutdown::Both);
    let _ = t.join();
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn connect_passthrough() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 5];
                let _ = s.read_exact(&mut buf);
                let _ = s.write_all(&buf);
            }
        });

        let port = ensure_started().expect("proxy");
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client
            .write_all(
                format!("CONNECT 127.0.0.1:{origin} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();

        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            client.read_exact(&mut b).unwrap();
            head.push(b[0]);
        }
        assert!(String::from_utf8_lossy(&head).contains("200"));

        client.write_all(b"hello").unwrap();
        let mut buf = [0u8; 5];
        client.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"hello");
        drop(client);
        server.join().unwrap();
    }
}
