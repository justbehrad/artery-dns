//! Just enough HTTP/1.1 for one page on the loopback interface.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const HEAD_MAX: usize = 16 << 10;
const BODY_MAX: usize = 512 << 10;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// Reads one request; None for anything that is not one this page would send.
pub fn read(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut buf = Vec::new();
    let mut more = |buf: &mut Vec<u8>| {
        let mut chunk = [0u8; 8192];
        let n = stream.read(&mut chunk).ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
        Some(())
    };
    let end = loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if buf.len() > HEAD_MAX {
            return None;
        }
        more(&mut buf)?;
    };
    let head = String::from_utf8(buf[..end].to_vec()).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let name = name.trim().to_ascii_lowercase();
        // Two hosts, or two lengths: somebody is playing games.
        if headers.iter().any(|(k, _)| *k == name) || name == "transfer-encoding" {
            return None;
        }
        headers.push((name, value.trim().to_string()));
    }
    let (path, query) = (path.to_string(), query.to_string());
    let mut request = Request { method, path, query, headers, body: String::new() };
    let length = request.header("content-length").map_or(Some(0), |v| v.parse().ok())?;
    if length > BODY_MAX {
        return None;
    }
    let mut body = buf.split_off(end + 4);
    while body.len() < length {
        more(&mut body)?;
    }
    body.truncate(length);
    request.body = String::from_utf8(body).ok()?;
    Some(request)
}

pub fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn parse(raw: &[u8]) -> Option<Request> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.write_all(raw).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        read(&mut listener.accept().unwrap().0)
    }

    #[test]
    fn requests() {
        let r = parse("POST /api/x?after=3 HTTP/1.1\r\nHost: 127.0.0.1:1\r\nContent-Length: 6\r\n\r\n{\"é\"}extra".as_bytes()).unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.query.as_str(), r.body.as_str()), ("POST", "/api/x", "after=3", "{\"é\"}"));
        assert_eq!(r.header("host"), Some("127.0.0.1:1"));
        for bad in ["GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n", "GET / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "POST / HTTP/1.1\r\nContent-Length: 9999999\r\n\r\n", "POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab", "GET", ""] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }
}
