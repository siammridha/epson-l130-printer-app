//! Asks the L130 for its firmware version. The steps are those of Gutenprint's
//! escputil (init_packet in escputil.c, and d4lib.c): packets (IEEE 1284.4) to the
//! printer's "EPSON-CTRL" channel. The question, "vi", is the one of Epson's Windows
//! driver. It only reads; the printer does not print or change anything.

use crate::usb::Usb;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const ENTER: &[u8] = b"\0\0\0\x1b\x01@EJL 1284.4\n@EJL\n@EJL\n";
const TIMEOUT: Duration = Duration::from_secs(3);

// Commands of IEEE 1284.4. The answer has 0x80 added.
const INIT: u8 = 0;
const OPEN: u8 = 1;
const CLOSE: u8 = 2;
const CREDIT: u8 = 3;
const CREDIT_REQUEST: u8 = 4;
const EXIT: u8 = 8;
const GET_SOCKET: u8 = 9;

pub fn version(path: &Path) -> io::Result<String> {
    let mut link = Link { usb: Usb::open(path, Box::new(|_, _| false))?, got: Vec::new() };
    // What is left from before.
    link.read(300);
    link.got.clear();
    link.send(ENTER)?;
    link.packet()?;
    let version = link.ask();
    let left = link.command(EXIT, &[]);
    let version = version?;
    left?;
    Ok(version)
}

struct Link {
    usb: Usb,
    got: Vec<u8>,
}

impl Link {
    fn ask(&mut self) -> io::Result<String> {
        self.command(INIT, &[0x10])?;
        let s = byte(&self.command(GET_SOCKET, b"EPSON-CTRL")?, 8)?;
        // Packets of up to 512 bytes both ways.
        self.command(OPEN, &[s, s, 2, 0, 2, 0, 0, 0, 0, 0])?;
        let answer = self.question(s, b"vi\x01\0\0");
        self.command(CLOSE, &[s, s, 0])?;
        parse(&answer?).ok_or_else(|| io::Error::other("the printer does not say its version"))
    }

    fn question(&mut self, s: u8, question: &[u8]) -> io::Result<Vec<u8>> {
        for _ in 0..10 {
            // May we send a packet?
            let r = self.command(CREDIT_REQUEST, &[s, s, 0, 0x80, 0xff, 0xff])?;
            if byte(&r, 10)? != 0 || byte(&r, 11)? != 0 {
                self.send(&[&[s, s, 0, 6 + question.len() as u8, 0, 0], question].concat())?;
                // The printer may send one.
                self.command(CREDIT, &[s, s, 0, 1])?;
                return Ok(self.packet()?.split_off(6));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::other("the printer takes no question"))
    }

    fn command(&mut self, command: u8, data: &[u8]) -> io::Result<Vec<u8>> {
        self.send(&[&[0, 0, 0, 7 + data.len() as u8, 1, 0, command], data].concat())?;
        let answer = self.packet()?;
        if answer[0] != 0 || byte(&answer, 6)? != command | 0x80 || byte(&answer, 7)? != 0 {
            return Err(io::Error::other(format!("command {command} failed: {answer:02x?}")));
        }
        Ok(answer)
    }

    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        let mut data = data.to_vec();
        match self.usb.bulk_out(&mut data)? {
            n if n == data.len() => Ok(()),
            _ => Err(io::Error::other("the printer did not take the question")),
        }
    }

    /// Nothing within the time is no error.
    fn read(&mut self, milliseconds: u32) {
        let mut buf = [0; 1024];
        if let Ok(n) = self.usb.bulk_in(&mut buf, milliseconds) {
            self.got.extend_from_slice(&buf[..n]);
        }
    }

    /// The next packet, with its 6 bytes of header.
    fn packet(&mut self) -> io::Result<Vec<u8>> {
        let start = Instant::now();
        loop {
            if let Some(n) = length(&self.got)? {
                return Ok(self.got.drain(..n).collect());
            }
            if start.elapsed() > TIMEOUT {
                return Err(io::Error::other("the printer does not answer"));
            }
            self.read(500);
        }
    }
}

/// The length of the first packet, when all of it is there.
fn length(got: &[u8]) -> io::Result<Option<usize>> {
    let [_, _, high, low, _, _, ..] = *got else { return Ok(None) };
    match u16::from_be_bytes([high, low]) as usize {
        0..6 => Err(io::Error::other("the printer's answer is no packet")),
        n => Ok((got.len() >= n).then_some(n)),
    }
}

fn byte(answer: &[u8], i: usize) -> io::Result<u8> {
    answer.get(i).copied().ok_or_else(|| io::Error::other("the printer's answer is too short"))
}

/// "vi:00:RT11HA;\x0c". The value is NA or BUSY when the printer can't say it.
fn parse(answer: &[u8]) -> Option<String> {
    let value = std::str::from_utf8(answer).ok()?.strip_prefix("vi:00:")?.split(';').next()?;
    let good = !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric());
    (good && value != "NA" && value != "BUSY").then(|| value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version() {
        assert_eq!(parse(b"vi:00:RT11HA;\x0c").as_deref(), Some("RT11HA"));
        for bad in [&b"vi:00:NA;\x0c"[..], b"vi:00:BUSY;\x0c", b"vi:00:;\x0c", b"di:00:X;", b"", b"\xff"] {
            assert_eq!(parse(bad), None);
        }
    }

    #[test]
    fn finds_packets() {
        assert_eq!(length(&[0, 0, 0, 8, 1]).unwrap(), None);
        assert_eq!(length(&[0, 0, 0, 8, 1, 0, 0xc5]).unwrap(), None);
        assert_eq!(length(&[0, 0, 0, 8, 1, 0, 0xc5, 0, 9]).unwrap(), Some(8));
        assert!(length(&[0, 0, 0, 5, 1, 0]).is_err());
    }
}
