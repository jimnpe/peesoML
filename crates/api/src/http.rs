//! As much of HTTP/1.1 as the API needs: one request per connection, with limits on size and
//! time, and nothing kept of it.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

const MAX_HEAD: usize = 16 * 1024;
const MAX_HEADERS: usize = 64;
/// Clients send the whole conversation with every message.
pub const MAX_BODY: usize = 4 * 1024 * 1024;
/// A whole request must have come in by then.
const PATIENCE: Duration = Duration::from_secs(20);

/// What is wrong with a request: status and reason.
#[derive(Debug, PartialEq, Eq)]
pub struct Bad(pub u16, pub &'static str);

pub struct Head {
    pub method: String,
    /// Without the query.
    pub path: String,
    pub bearer: Option<String>,
    length: usize,
    go_on: bool,
    /// What came in with the head.
    body: Vec<u8>,
}

pub struct Conn {
    stream: TcpStream,
    until: Instant,
}

impl Conn {
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(PATIENCE))?;
        Ok(Self { stream, until: Instant::now() + PATIENCE })
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Bad> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() || self.stream.set_read_timeout(Some(left)).is_err() {
            return Err(Bad(408, "the request took too long"));
        }
        self.stream.read(buf).map_err(|_| Bad(408, "the request took too long"))
    }

    pub fn head(&mut self) -> Result<Head, Bad> {
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        let end = loop {
            if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            if got.len() > MAX_HEAD {
                return Err(Bad(431, "the request's headers are too long"));
            }
            match self.read(&mut buf)? {
                0 => return Err(Bad(400, "the request is not complete")),
                n => got.extend_from_slice(&buf[..n]),
            }
        };
        let body = got.split_off(end);
        parse_head(&got, body)
    }

    pub fn body(&mut self, head: &mut Head) -> Result<Vec<u8>, Bad> {
        let mut body = std::mem::take(&mut head.body);
        if head.go_on && body.len() < head.length {
            self.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|_| Bad(400, "the request is not complete"))?;
        }
        let mut buf = [0u8; 16 * 1024];
        while body.len() < head.length {
            match self.read(&mut buf)? {
                0 => return Err(Bad(400, "the request is not complete")),
                n => body.extend_from_slice(&buf[..n]),
            }
        }
        body.truncate(head.length);
        Ok(body)
    }

    pub fn json(&mut self, status: u16, body: &str) -> io::Result<()> {
        let auth = if status == 401 { "WWW-Authenticate: Bearer\r\n" } else { "" };
        let head = format!("HTTP/1.1 {status} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{auth}Connection: close\r\n\r\n", reason(status), body.len());
        self.stream.write_all(format!("{head}{body}").as_bytes())
    }

    /// Starts a stream of events, which ends with the connection.
    pub fn events(&mut self) -> io::Result<()> {
        self.stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")
    }

    pub fn event(&mut self, data: &str) -> io::Result<()> {
        self.stream.write_all(format!("data: {data}\n\n").as_bytes())
    }

    /// Reads what the client is still sending, so that it gets to see the reply: closing with
    /// unread input would cut the reply off.
    pub fn close(mut self) {
        let _ = self.stream.shutdown(Shutdown::Write);
        let _ = self.stream.set_read_timeout(Some(Duration::from_secs(1)));
        let (mut buf, mut left) = ([0u8; 16 * 1024], MAX_BODY);
        while let Ok(n @ 1..) = self.stream.read(&mut buf) {
            left = left.saturating_sub(n);
            if left == 0 || Instant::now() > self.until {
                break;
            }
        }
    }
}

fn parse_head(head: &[u8], body: Vec<u8>) -> Result<Head, Bad> {
    const NOT_HTTP: Bad = Bad(400, "that is not an HTTP request");
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut r = httparse::Request::new(&mut headers);
    match r.parse(head) {
        Ok(httparse::Status::Complete(_)) => {}
        Err(httparse::Error::TooManyHeaders) => return Err(Bad(431, "the request has too many headers")),
        _ => return Err(NOT_HTTP),
    }
    let (Some(method), Some(path)) = (r.method, r.path) else { return Err(NOT_HTTP) };
    let mut out = Head { method: method.into(), path: path.split('?').next().unwrap_or_default().into(), bearer: None, length: 0, go_on: false, body };
    let mut length = None;
    for h in r.headers.iter() {
        let Ok(v) = std::str::from_utf8(h.value).map(str::trim) else { continue };
        match h.name.to_ascii_lowercase().as_str() {
            "content-length" => {
                let n = v.parse::<usize>().map_err(|_| NOT_HTTP)?;
                if length.replace(n).is_some_and(|m| m != n) {
                    return Err(NOT_HTTP);
                }
            }
            "transfer-encoding" => return Err(Bad(411, "send the request with a Content-Length")),
            "expect" => out.go_on = v.eq_ignore_ascii_case("100-continue"),
            "authorization" => out.bearer = v.split_once(' ').filter(|(kind, _)| kind.eq_ignore_ascii_case("bearer")).map(|(_, key)| key.trim().to_string()),
            _ => {}
        }
    }
    out.length = length.unwrap_or(0);
    if out.length > MAX_BODY {
        return Err(Bad(413, "the request is too long"));
    }
    Ok(out)
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(text: &str) -> Result<Head, Bad> {
        parse_head(text.as_bytes(), Vec::new())
    }

    #[test]
    fn reads_what_it_needs() {
        let h = head("POST /v1/chat/completions?x=1 HTTP/1.1\r\nhost: a\r\nauthorization: bearer  k1 \r\nContent-Length: 12\r\n\r\n").unwrap();
        assert_eq!((h.method.as_str(), h.path.as_str(), h.bearer.as_deref(), h.length), ("POST", "/v1/chat/completions", Some("k1"), 12));
        assert_eq!(head("GET / HTTP/1.1\r\nAuthorization: Basic abc\r\n\r\n").unwrap().bearer, None);
    }

    #[test]
    fn refuses_what_it_does_not_read() {
        let status = |t: &str| head(t).err().map(|b| b.0);
        assert_eq!(status("hello\r\n\r\n"), Some(400));
        assert_eq!(status("POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n"), Some(400));
        assert_eq!(status("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"), Some(411));
        assert_eq!(status("POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n"), Some(413));
        assert_eq!(status(&format!("GET / HTTP/1.1\r\n{}\r\n", "a: b\r\n".repeat(65))), Some(431));
    }
}
