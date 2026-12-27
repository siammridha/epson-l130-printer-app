//! Which request goes where, and the page for people.

use crate::http::{Request, Response};
use crate::network;
use crate::printer::{self, App};
use crate::queue::{Job, Printer, Work};
use crate::usb;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The start and end of a job for the printer itself (its "remote mode"), as
/// Gutenprint's escputil sends them.
const START: &[u8] = b"\0\0\0\x1b\x01@EJL 1284.4\n@EJL     \n\x1b@\x1b@\x1b(R\x08\0\0REMOTE1";
const END: &[u8] = b"\x1b\0\0\0\x1b\0\x0c\x1b\0\x1b\0";
const NOZZLES: &[u8] = b"VI\x02\0\0\0NC\x02\0\0\x10NC\x02\0\0\0";
const CLEAN: &[u8] = b"CH\x02\0\0\0";

/// When the printer is done with the last button. It takes the bytes at once, then works
/// on them, so the end of the job says nothing.
static BUSY: Mutex<Option<Instant>> = Mutex::new(None);

pub fn handle(app: &App, request: &Request, body: &mut dyn Read) -> Response {
    match (request.method.as_str(), request.path.as_str()) {
        ("POST", _) if request.header("content-type") == Some("application/ipp") => {
            app.ipp(request, body)
        }
        // Made from icon.svg.
        ("GET" | "HEAD", "/icon.png") => {
            Response::new(200, "image/png", *include_bytes!("icon.png"))
        }
        ("GET" | "HEAD", "/en.strings") => Response::new(200, "text/strings", printer::strings()),
        ("GET" | "HEAD", "/") => page(app, 200, ""),
        ("GET" | "HEAD", "/sent/nozzles") => page(app, 200, "Nozzle check: sent to the printer."),
        ("GET" | "HEAD", "/sent/clean") => page(app, 200, "Head cleaning: sent to the printer."),
        ("POST", _) if !own_page(request) => Response::error(403),
        ("GET" | "HEAD" | "POST", p) if app.network.is_some() && p.starts_with("/network/") => {
            network::page(app, request, &p["/network".len()..], body)
        }
        ("POST", "/") => button(app, body),
        ("GET" | "HEAD" | "POST", _) => Response::error(404),
        ("OPTIONS", _) => {
            let mut r = Response::new(200, "text/plain", "");
            r.headers.push(("Allow", "GET, HEAD, OPTIONS, POST".into()));
            r
        }
        _ => Response::error(405),
    }
}

/// The browser says which page a button is on ("Origin"). Only our own page may use these,
/// or any web site could print here.
fn own_page(request: &Request) -> bool {
    let own = request.header("host").map(|h| format!("http://{h}"));
    request.header("origin").is_none_or(|o| Some(o) == own.as_deref())
}

fn button(app: &App, body: &mut dyn Read) -> Response {
    let mut form = Vec::new();
    if body.take(4096).read_to_end(&mut form).is_err() {
        return Response::error(400);
    }
    let (name, command, seconds, sent_page) = match field(&form, "do").as_slice() {
        b"nozzles" => ("Nozzle check", NOZZLES, 30, "/sent/nozzles"),
        b"clean" => ("Head cleaning", CLEAN, 120, "/sent/clean"),
        _ => return Response::error(400),
    };
    if app.queue.printer().0 != Printer::Fine {
        return page(app, 200, "Not sent: the printer is not ready.");
    }
    // Held until the job is in the queue: two clicks at once give one job.
    let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let waiting = |j: &Job| matches!(j.work, Work::Raw) && !j.state.finished();
    if busy.is_some_and(|t| Instant::now() < t) || app.queue.jobs().iter().any(waiting) {
        return page(app, 200, "Already sent. Wait until the printer is done, then try again.");
    }
    let bytes = [START, command, END].concat();
    let sent = app
        .queue
        .create(name, "", Work::Raw)
        .and_then(|job| app.queue.receive(job.id, &mut bytes.as_slice()));
    match sent {
        // Another page, so that a reload does not press the button again.
        Ok(()) => {
            *busy = Some(Instant::now() + Duration::from_secs(seconds));
            crate::log!("web page: {name}");
            let mut r = Response::new(303, "text/plain", "");
            r.headers.push(("Location", sent_page.into()));
            r
        }
        Err(_) => page(app, 200, &format!("{name}: could not be sent.")),
    }
}

/// One field of a form (application/x-www-form-urlencoded).
fn field(form: &[u8], name: &str) -> Vec<u8> {
    let value = form
        .split(|c| *c == b'&')
        .find_map(|f| f.strip_prefix(name.as_bytes())?.strip_prefix(b"="))
        .unwrap_or(b"");
    let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16));
    let mut out = Vec::new();
    let mut i = 0;
    while i < value.len() {
        match (value[i], hex(value.get(i + 1)), hex(value.get(i + 2))) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 2;
            }
            (b'+', ..) => out.push(b' '),
            (c, ..) => out.push(c),
        }
        i += 1;
    }
    out
}

/// The same look as the Wi-Fi setup page of the print server's image.
const STYLE: &str = "\
:root{color-scheme:dark}*{box-sizing:border-box}\
body{margin:0;background:#0d1117;color:#e6edf3;font:17px/1.45 system-ui,sans-serif}\
main{max-width:27em;margin:auto;padding:1.6em 1.1em 2.5em}\
h1{font-size:1.5em;line-height:1.25;margin:.2em 0}p{color:#9aa5b1;margin:.4em 0 1.3em;font-size:.88em}\
.card{background:#161c26;border:1px solid #283142;border-radius:16px;overflow:hidden;margin-bottom:1em}\
.row{display:flex;align-items:center;gap:.8em;width:100%;padding:.95em 1em;color:inherit;background:none;border:0;font:inherit;text-align:left}\
.row+.row{border-top:1px solid #283142}button{cursor:pointer}button:hover{background:#1b2330}button:active{background:#222b3a}\
.name{flex:1}small{display:block;color:#9aa5b1}svg{flex:none;fill:#58a6ff}\
.head{text-align:center;margin-bottom:1.6em}img{width:150px;height:150px}\
.pill{display:inline-flex;align-items:center;gap:.5em;margin-top:.5em;padding:.3em .9em;border-radius:99px;background:#161c26;border:1px solid #283142}\
.dot{width:10px;height:10px;border-radius:50%}\
.note{border-radius:12px;padding:.8em 1em;font-size:1em;color:#b6d7ff;background:#14253d;border:1px solid #28507f}\
a.row{text-decoration:none}a.row:hover{background:#1b2330}\
summary{list-style:none;cursor:pointer}summary::-webkit-details-marker{display:none}details+*{border-top:1px solid #283142}\
.more{transition:transform .15s}[open] .more{transform:rotate(90deg)}\
dl{display:grid;grid-template-columns:auto 1fr;gap:.35em 1em;margin:0;padding:.1em 1em 1em 3.3em;font-size:.88em}dt{color:#9aa5b1}dd{margin:0;text-align:right;overflow-wrap:anywhere}";
const MORE: &str = "<svg class=more width=10 height=14><path d=\"M2 1l6 6-6 6\" fill=none stroke=#7d8896 stroke-width=2 /></svg>";

fn page(app: &App, status: u16, message: &str) -> Response {
    let waiting = app.queue.jobs().iter().filter(|j| !j.state.finished()).count();
    respond(status, html(app.queue.printer().0, waiting, message, &details(app), network::summary(app)))
}

/// What is known about the printer, for the page.
fn details(app: &App) -> String {
    let (serial, usb) = usb::details().map_or(("Printer is off".into(), "Not connected".into()), |(s, mbit)| {
        (escape(&s), format!("Connected ({} Mbit/s)", escape(&mbit)))
    });
    let firmware = app.queue.firmware().unwrap_or("Not known".into());
    [
        ("Model", "Epson L130"),
        ("Serial number", &serial),
        ("Firmware version", &firmware),
        ("USB", &usb),
        ("Inks", "Black, cyan, magenta, yellow"),
        ("Largest paper", "Legal, A4"),
        ("Jobs received", &app.queue.count().to_string()),
        ("Program version", env!("CARGO_PKG_VERSION")),
    ]
    .iter()
    .map(|(name, value)| format!("<dt>{name}</dt><dd>{value}</dd>"))
    .collect()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

fn respond(status: u16, html: String) -> Response {
    let mut r = Response::new(status, "text/html; charset=utf-8", html);
    r.headers.push(("Cache-Control", "no-store".into()));
    r.headers.push(("X-Frame-Options", "DENY".into()));
    r
}

fn frame(body: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=en><meta charset=utf-8>\
         <meta name=viewport content=\"width=device-width,initial-scale=1\"><meta name=theme-color content=\"#0d1117\">\
         <title>Epson L130</title><style>{STYLE}</style><main>{body}</main></html>\n"
    )
}

fn html(printer: Printer, waiting: usize, message: &str, details: &str, network: Option<String>) -> String {
    let (color, state) = match printer {
        Printer::Fine if waiting > 0 => ("#58a6ff", "Printing"),
        Printer::Fine => ("#3fb950", "Ready"),
        Printer::Offline => ("#f85149", "The printer is off or not connected"),
        Printer::NoPaper => ("#d29922", "The printer has no paper"),
        Printer::Error => ("#f85149", "The printer reports an error"),
    };
    let note = if message.is_empty() {
        String::new()
    } else {
        format!("<p class=note>{message}</p>")
    };
    let serial = usb::details().map_or(String::new(), |(s, _)| format!("<p>Serial number: {}</p>", escape(&s)));
    let network = network.map_or(String::new(), |summary| format!(
        "<a class=row href=/network/><svg width=24 height=24><path d=\"M2 9a14 14 0 0 1 20 0M5.5 13a9 9 0 0 1 13 0\" fill=none stroke=#58a6ff stroke-width=2 /><circle cx=12 cy=18 r=2 /></svg>\
         <span class=name>Network<small>{summary}</small></span>{MORE}</a>"
    ));
    frame(&format!(
        "<div class=head><img src=/icon.png alt=\"\"><h1>Epson L130</h1>{serial}\
         <span class=pill><span class=dot style=\"background:{color}\"></span>{state}</span></div>{note}\
         <div class=card><div class=row><span class=name>Jobs waiting</span><b>{waiting}</b></div></div>\
         <form class=card method=post action=/>\
         <button class=row name=do value=nozzles><svg width=24 height=24><path d=\"M3 5h18v2H3zm0 4h7v2H3zm9 0h9v2h-9zM3 13h18v2H3zm0 4h12v2H3zm14 0h4v2h-4z\"/></svg>\
         <span class=name>Print nozzle check<small>Shows if any color has gaps</small></span></button>\
         <button class=row name=do value=clean><svg width=24 height=24><path d=\"M12 2s7 7.6 7 12.5a7 7 0 0 1-14 0C5 9.6 12 2 12 2z\"/></svg>\
         <span class=name>Clean print head<small>Uses ink. Only when the check has gaps</small></span></button></form>\
         <p>Do not turn the printer off while its power light blinks.</p>\
         <div class=card><details><summary class=row><svg width=24 height=24><path d=\"M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm-1 5h2v2h-2zm0 4h2v6h-2z\"/></svg>\
         <span class=name>Printer details<small>Serial number and more</small></span>{MORE}</summary><dl>{details}</dl></details>{network}</div>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_forms() {
        let form = b"name=a%26b+c%C3%A9%2&do=clean";
        assert_eq!(field(form, "name"), "a&b c\u{e9}%2".as_bytes());
        assert_eq!(field(form, "do"), b"clean");
        assert_eq!(field(form, "word"), b"");
    }
}
