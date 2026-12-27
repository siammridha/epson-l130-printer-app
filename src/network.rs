//! The "Network" page: the system makes it (this program knows nothing about
//! the network settings). Requests go to its Unix socket and its answers to
//! the browser.

use crate::http::{Request, Response};
use crate::printer::App;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// `path`: the part after /network.
pub fn page(app: &App, request: &Request, path: &str, body: &mut dyn Read) -> Response {
    let mut form = Vec::new();
    if body.take(8 * 1024).read_to_end(&mut form).is_err() {
        return Response::error(400);
    }
    let method = if request.method == "POST" { "POST" } else { "GET" };
    ask(app, method, path, &form).unwrap_or_else(|e| {
        crate::log!("network page: {e}");
        Response::new(503, "text/plain", "The network page does not work now. Try again.\n")
    })
}

/// What the device is connected to, in HTML. None: there is no such page.
pub fn summary(app: &App) -> Option<String> {
    app.network.as_ref()?;
    let r = ask(app, "GET", "/summary", b"").ok()?;
    String::from_utf8(r.body).ok()
}

fn ask(app: &App, method: &str, path: &str, form: &[u8]) -> io::Result<Response> {
    let mut s = UnixStream::connect(app.network.as_deref().unwrap_or_default())?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    s.write_all(format!("{method} {path} HTTP/1.1\r\nContent-Length: {}\r\n\r\n", form.len()).as_bytes())?;
    s.write_all(form)?;
    let mut reply = Vec::new();
    s.read_to_end(&mut reply)?;
    parse(&reply).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "wrong answer"))
}

fn parse(reply: &[u8]) -> Option<Response> {
    let end = reply.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&reply[..end]).ok()?;
    let status = head.split(' ').nth(1)?.parse().ok()?;
    let mut r = Response::new(status, "text/html; charset=utf-8", &reply[end + 4..]);
    if let Some(to) = head.lines().find_map(|l| l.strip_prefix("Location: ")) {
        r.headers.push(("Location", to.into()));
    }
    r.headers.push(("Cache-Control", "no-store".into()));
    r.headers.push(("X-Frame-Options", "DENY".into()));
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_answers() {
        let r = parse(b"HTTP/1.1 303 See Other\r\nLocation: result\r\nConnection: close\r\n\r\n").unwrap();
        assert_eq!((r.status, &r.headers[0], r.body.len()), (303, &("Location", "result".to_string()), 0));
        assert_eq!(parse(b"HTTP/1.1 200 OK\r\nA: b\r\n\r\nx\r\n\r\ny").unwrap().body, b"x\r\n\r\ny");
        assert!(parse(b"").is_none());
    }
}
