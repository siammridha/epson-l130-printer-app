//! Sends bytes to the L130 through Linux's /dev/bus/usb. CUPS's
//! backend/usb-libusb.c does the same through libusb; the calls are those of
//! libusb's linux_usbfs.c. The printer is only held during a job.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

const VENDOR: &str = "04b8";
const PRODUCT: &str = "007c";
const INTERFACE: u32 = 0;
const OUT: u8 = 4;
const IN: u8 = 0x83;

/// struct usbdevfs_urb
#[repr(C)]
struct Urb {
    kind: u8,
    endpoint: u8,
    status: i32,
    flags: u32,
    buffer: *const u8,
    length: i32,
    actual: i32,
    start_frame: i32,
    packets: i32,
    errors: i32,
    signal: u32,
    context: *const u8,
}

/// struct usbdevfs_ctrltransfer
#[repr(C)]
struct Control {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    timeout: u32,
    data: *mut u8,
}

/// struct usbdevfs_bulktransfer
#[repr(C)]
struct Bulk {
    endpoint: u32,
    length: u32,
    timeout: u32,
    data: *mut u8,
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn ioctl(fd: i32, request: i32, ...) -> i32;
    fn poll(fds: *mut PollFd, count: usize, timeout: i32) -> i32;
}

const CONTROL: u32 = 0xC018_5500;
const TRANSFER: u32 = 0xC018_5502;
const SUBMIT: u32 = 0x8038_550A;
const DISCARD: u32 = 0x0000_550B;
const REAP: u32 = 0x4008_550C;
const REAP_NOW: u32 = 0x4008_550D;
const CLAIM: u32 = 0x8004_550F;
const RELEASE: u32 = 0x8004_5510;
const CLEAR_HALT: u32 = 0x8004_5515;
const BULK: u8 = 3;
const POLLOUT: i16 = 4;
const EPIPE: i32 = 32;

/// What the printer says when it takes no data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Fine,
    NoPaper,
    Error,
}

pub struct Usb {
    file: File,
    /// Asked now and then while the printer takes no data. True stops.
    waiting: Box<dyn FnMut(State, Duration) -> bool + Send>,
}

/// The L130's folder in /sys, or None when it isn't on USB (or is off).
fn device() -> Option<PathBuf> {
    fs::read_dir("/sys/bus/usb/devices").ok()?.flatten().map(|d| d.path()).find(|d| {
        let is = |name, value| read(d, name).is_some_and(|v| v == value);
        is("idVendor", VENDOR) && is("idProduct", PRODUCT)
    })
}

fn read(device: &Path, name: &str) -> Option<String> {
    Some(fs::read_to_string(device.join(name)).ok()?.trim().to_string())
}

/// The L130's /dev file.
pub fn find() -> Option<PathBuf> {
    let d = device()?;
    let number = |name| read(&d, name)?.parse::<u32>().ok();
    Some(format!("/dev/bus/usb/{:03}/{:03}", number("busnum")?, number("devnum")?).into())
}

/// The serial number and the USB speed in Mbit/s.
pub fn details() -> Option<(String, String)> {
    let d = device()?;
    Some((serial(&read(&d, "serial")?), read(&d, "speed")?))
}

/// The L130 gives the first 8 characters of its serial number in hex, then the last 2 as
/// they are. (Its status answer, "@BDC ST2" field 0x40, has the same number as text.)
fn serial(usb: &str) -> String {
    let decode = || {
        let (hex, end) = usb.split_at_checked(16).filter(|(_, end)| end.len() == 2)?;
        let mut text = String::new();
        for i in (0..16).step_by(2) {
            let c = u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()?;
            text.push(c.is_ascii_alphanumeric().then_some(c as char)?);
        }
        Some(text + end)
    };
    decode().unwrap_or_else(|| usb.to_string())
}

impl Usb {
    pub fn open(
        path: &Path,
        waiting: Box<dyn FnMut(State, Duration) -> bool + Send>,
    ) -> io::Result<Usb> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let usb = Usb { file, waiting };
        let mut interface = INTERFACE;
        usb.call(CLAIM, &mut interface)?;
        Ok(usb)
    }

    fn call<T>(&self, request: u32, data: *mut T) -> io::Result<i32> {
        // SAFETY: each request is called with the struct the kernel expects.
        match unsafe { ioctl(self.file.as_raw_fd(), request as i32, data) } {
            n if n < 0 => Err(io::Error::last_os_error()),
            n => Ok(n),
        }
    }

    fn control(&self, request_type: u8, request: u8, data: &mut [u8]) -> io::Result<i32> {
        let mut c = Control {
            request_type,
            request,
            value: 0,
            index: INTERFACE as u16,
            length: data.len() as u16,
            timeout: 5000,
            data: data.as_mut_ptr(),
        };
        self.call(CONTROL, &mut c)
    }

    /// Short messages (firmware.rs). Returns the number of bytes.
    pub fn bulk_out(&self, data: &mut [u8]) -> io::Result<usize> {
        self.bulk(OUT, data, 3000)
    }
    pub fn bulk_in(&self, data: &mut [u8], milliseconds: u32) -> io::Result<usize> {
        self.bulk(IN, data, milliseconds)
    }
    fn bulk(&self, endpoint: u8, data: &mut [u8], timeout: u32) -> io::Result<usize> {
        let mut b = Bulk {
            endpoint: endpoint.into(),
            length: data.len() as u32,
            timeout,
            data: data.as_mut_ptr(),
        };
        Ok(self.call(TRANSFER, &mut b)? as usize)
    }

    /// The printer class's "get port status", as the kernel's usblp.c uses it.
    fn state(&self) -> State {
        let mut b = [0x18];
        match self.control(0xa1, 1, &mut b) {
            Ok(1) if b[0] & 0x20 != 0 => State::NoPaper,
            Ok(1) if b[0] & 0x08 == 0 => State::Error,
            _ => State::Fine,
        }
    }

    /// Sends one piece. Returns the number of bytes the printer took.
    fn send(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut urb = Urb {
            kind: BULK,
            endpoint: OUT,
            status: 0,
            flags: 0,
            buffer: data.as_ptr(),
            length: data.len() as i32,
            actual: 0,
            start_frame: 0,
            packets: 0,
            errors: 0,
            signal: 0,
            context: ptr::null(),
        };
        let urb: *mut Urb = &mut urb;
        self.call(SUBMIT, urb)?;
        // From here the kernel uses `urb` and `data` until it gives them back.
        let start = Instant::now();
        let mut stopped = false;
        let mut trouble = false;
        let mut done: *mut Urb = ptr::null_mut();
        loop {
            let mut p = PollFd { fd: self.file.as_raw_fd(), events: POLLOUT, revents: 0 };
            unsafe { poll(&mut p, 1, 1000) };
            match self.call(REAP_NOW, &mut done) {
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // Unplugged or turned off: the kernel has already let go.
                Err(e) => return Err(e),
            }
            let state = if start.elapsed() > Duration::from_secs(5) { self.state() } else { State::Fine };
            trouble |= state != State::Fine;
            if (self.waiting)(state, start.elapsed()) {
                stopped = true;
                let _ = self.call(DISCARD, urb);
                while let Err(e) = self.call(REAP, &mut done) {
                    if e.kind() != io::ErrorKind::Interrupted {
                        return Err(e);
                    }
                }
                break;
            }
        }
        // SAFETY: the kernel gave it back.
        let (status, actual) = unsafe { (ptr::read_volatile(&(*urb).status), (*urb).actual) };
        if stopped {
            // The printer may be in the middle of a command: start it afresh.
            if self.control(0x23, 2, &mut []).is_err() {
                let _ = self.control(0x21, 2, &mut []);
            }
            return Err(io::Error::new(io::ErrorKind::TimedOut, "stopped: the printer took no data"));
        }
        if trouble {
            (self.waiting)(State::Fine, Duration::ZERO);
        }
        match -status {
            0 => {}
            EPIPE => {
                let mut endpoint = OUT as u32;
                self.call(CLEAR_HALT, &mut endpoint)?;
            }
            e => return Err(io::Error::from_raw_os_error(e)),
        }
        Ok(actual.max(0) as usize)
    }
}

impl Write for Usb {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let data = &data[..data.len().min(16 * 1024)];
        // A stall can give 0 bytes: try again, but not for ever.
        for _ in 0..5 {
            match self.send(data)? {
                0 => {}
                n => return Ok(n),
            }
        }
        Err(io::Error::other("the printer refuses the data"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Usb {
    fn drop(&mut self) {
        let mut interface = INTERFACE;
        let _ = self.call(RELEASE, &mut interface);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_number() {
        assert_eq!(serial("4142434431323334567"), "4142434431323334567");
        assert_eq!(serial("414243443132333456"), "ABCD123456");
        assert_eq!(serial("0042434431323334ab"), "0042434431323334ab");
    }
}
