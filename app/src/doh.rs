//! Разрешение имён через DNS-over-HTTPS (обходит подмену DNS ТСПУ).
//! Используется JSON API Google/Cloudflare, как в прежнем Python-прокси.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static CACHE: OnceLock<Mutex<HashMap<String, Vec<IpAddr>>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, Vec<IpAddr>>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn resolve(host: &str) -> io::Result<Vec<IpAddr>> {
    let host = host.trim_matches(|c| c == '[' || c == ']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![ip]);
    }
    if let Some(v) = cache().lock().ok().and_then(|c| c.get(host).cloned()) {
        return Ok(v);
    }

    let mut ips = Vec::new();
    let providers = [
        format!("https://dns.google/resolve?name={host}&type=A"),
        format!("https://cloudflare-dns.com/dns-query?name={host}&type=A"),
    ];
    for url in providers {
        match query_json(&url) {
            Ok(v) if !v.is_empty() => {
                ips = v;
                break;
            }
            _ => {}
        }
    }

    if ips.is_empty() {
        // Последний шанс — системный DNS.
        if let Ok(addrs) = (host, 0u16).to_socket_addrs() {
            ips = addrs.map(|a| a.ip()).collect();
        }
    }

    if ips.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("DoH: не удалось разрешить {host}"),
        ));
    }

    ips.sort();
    ips.dedup();
    if let Ok(mut c) = cache().lock() {
        c.insert(host.to_string(), ips.clone());
    }
    Ok(ips)
}

fn query_json(url: &str) -> Result<Vec<IpAddr>, Box<dyn std::error::Error>> {
    let resp = ureq::get(url)
        .set("Accept", "application/dns-json")
        .timeout(Duration::from_secs(8))
        .call()?;
    let v: serde_json::Value = resp.into_json()?;
    let mut out = Vec::new();
    if let Some(answers) = v.get("Answer").and_then(|a| a.as_array()) {
        for a in answers {
            if a.get("type").and_then(|t| t.as_u64()) == Some(1) {
                if let Some(data) = a.get("data").and_then(|d| d.as_str()) {
                    if let Ok(ip) = data.parse::<IpAddr>() {
                        out.push(ip);
                    }
                }
            }
        }
    }
    Ok(out)
}
