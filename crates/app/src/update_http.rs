//! VER-22: the one internet request ORION can make, an HTTP GET of the update source the user
//! chose. The request holds the address the user typed and nothing else: no version, no
//! user agent, no project or personal data. Only `http://` is supported (ORION ships no TLS
//! stack); what arrives is trusted only after its Ed25519 signature verifies.

use crate::network_policy::Policy;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(20);

/// An `http://` address split for a request.
#[derive(Debug, PartialEq, Eq)]
struct Address {
    host: String,
    port: u16,
    path: String,
}

fn parse(url: &str) -> Result<Address, String> {
    let fix = "Change Settings > All settings > Update location, then check again.";
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Err(format!(
            "ORION cannot read https:// addresses. Use an http:// address (updates are checked against their signature) or a local folder. {fix}"
        ));
    }
    let bad = || format!("The update URL is not an http:// address ORION can read. {fix}");
    if !lower.starts_with("http://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(bad());
    }
    let rest = &url[7..];
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| bad())?),
        None => (authority, 80),
    };
    if host.is_empty() || host.contains('@') {
        return Err(bad());
    }
    Ok(Address {
        host: host.to_string(),
        port,
        path: path.to_string(),
    })
}

/// The exact bytes of a request.
fn request(a: &Address) -> String {
    format!(
        "GET {} HTTP/1.0\r\nHost: {}:{}\r\n\r\n",
        a.path, a.host, a.port
    )
}

/// The body of a response.
fn body(response: &[u8]) -> Result<Vec<u8>, String> {
    let fix = "Check Settings > All settings > Update location, then check again.";
    let bad = || format!("The update server's answer could not be read. {fix}");
    let end = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(bad)?;
    let head = String::from_utf8_lossy(&response[..end]);
    let status = head.split_whitespace().nth(1).ok_or_else(bad)?;
    if status != "200" {
        return Err(format!(
            "The update server answered with status {status}. {fix}"
        ));
    }
    let body = &response[end + 4..];
    let length = head.lines().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    });
    if length.is_some_and(|n| n != body.len()) {
        return Err(format!(
            "The download from the update server was cut short. {fix}"
        ));
    }
    Ok(body.to_vec())
}

/// Fetches over HTTP, obeying Settings > All settings > Network access (INT-24).
pub struct HttpFetcher {
    /// The app-data folder, for the network policy and the access log.
    pub app_dir: Option<PathBuf>,
}

impl release_update::source::Fetcher for HttpFetcher {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        let address = parse(url)?;
        let policy = self
            .app_dir
            .as_deref()
            .map_or_else(Policy::open, Policy::load);
        let allowed = policy.check_host(&address.host);
        if let Some(dir) = &self.app_dir {
            let outcome = if allowed.is_ok() {
                "allowed"
            } else {
                "refused"
            };
            crate::access_log::record(dir, outcome, "update", &format!("host={}", address.host));
        }
        allowed?;
        let unreachable = |e: std::io::Error| {
            format!(
                "The update server could not be reached ({e}). Check the network connection and Settings > All settings > Update location, then check again."
            )
        };
        let socket = (address.host.as_str(), address.port)
            .to_socket_addrs()
            .map_err(unreachable)?
            .next()
            .ok_or_else(|| unreachable(std::io::ErrorKind::NotFound.into()))?;
        let mut stream = TcpStream::connect_timeout(&socket, TIMEOUT).map_err(unreachable)?;
        stream
            .set_read_timeout(Some(TIMEOUT))
            .map_err(unreachable)?;
        stream
            .set_write_timeout(Some(TIMEOUT))
            .map_err(unreachable)?;
        stream
            .write_all(request(&address).as_bytes())
            .map_err(unreachable)?;
        let mut response = Vec::new();
        stream
            .take(max_bytes + 64 * 1024)
            .read_to_end(&mut response)
            .map_err(unreachable)?;
        body(&response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use release_update::source::{check, Channel, Source};
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn test_ver_22_each_url_check_is_one_request_with_no_data() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut got = Vec::new();
                let mut buf = [0u8; 1024];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = stream.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                }
                let feed = r#"{"releases":[]}"#;
                let _ = write!(
                    stream,
                    "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{feed}",
                    feed.len()
                );
                // Anything sent after the headers (a body) is recorded too.
                let _ = stream.shutdown(std::net::Shutdown::Write);
                let _ = stream.read_to_end(&mut got);
                tx.send(String::from_utf8(got).unwrap()).unwrap();
            }
        });
        let fetcher = HttpFetcher { app_dir: None };
        let source = Source::Url(format!("http://127.0.0.1:{port}/orion/feed.json"));
        for _ in 0..10 {
            check(&source, Channel::Stable, "0.1.0", "00", &fetcher).unwrap();
            assert_eq!(
                rx.recv_timeout(TIMEOUT).unwrap(),
                format!("GET /orion/feed.json HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\r\n")
            );
        }
        assert!(rx.try_recv().is_err(), "one request per check");
    }

    #[test]
    fn test_ver_22_addresses_and_bad_answers_are_refused_with_the_fix() {
        assert!(parse("https://x/feed").unwrap_err().contains("http://"));
        for bad in ["ftp://x", "http://", "http://u@h/f", "http://h/a b", "x"] {
            assert!(parse(bad).unwrap_err().contains("Update location"), "{bad}");
        }
        assert_eq!(parse("http://h:8080").unwrap().path, "/");
        assert!(body(b"HTTP/1.0 302 Found\r\n\r\n")
            .unwrap_err()
            .contains("302"));
        assert!(body(b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nab")
            .unwrap_err()
            .contains("cut short"));
    }
}
