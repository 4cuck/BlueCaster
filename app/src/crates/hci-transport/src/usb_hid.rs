//! A virtual USB Magic Keyboard for Windows, fed by BlueCaster's HID host
//! (developer mode, its own switch).
//!
//! Orchard and its globe key driver bind only to a real Apple HID device
//! (`USB\VID_05AC&PID_0322&MI_01` or the matching Bluetooth HID id).
//! `SendInput` never creates that device. This module serves a composite
//! USB keyboard over USB/IP (usbip-win2) with Apple's USB IDs and that
//! keyboard's USB report descriptors, then forwards interrupt reports both
//! ways.
//!
//! The descriptors and the report layout are those of one model, so the
//! bridge serves only a keyboard whose Device ID record names that model
//! ([`serves`]); every other keyboard and mouse stays on `SendInput`.

use std::collections::{HashMap, VecDeque};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::shared::{IMPORTERS, attach_bus, client_owner, may_import, usbip_exe};

const BUSID: &str = "1-2";
const VERSION: u16 = 0x0111;
const OP_REQ_DEVLIST: u16 = 0x8005;
const OP_REQ_IMPORT: u16 = 0x8003;
const CMD_SUBMIT: u32 = 1;
const CMD_UNLINK: u32 = 2;
const RET_SUBMIT: u32 = 3;
const RET_UNLINK: u32 = 4;
const STALL: i32 = -32;
const UNLINKED: i32 = -104;
const QUEUE_MAX: usize = 64;
const VID: u16 = 0x05AC;
const PID: u16 = 0x0322;
/// Apple's Bluetooth SIG company id (a Device ID record's source 1)
const APPLE_BLUETOOTH: u16 = 0x004C;
/// USB/IP connections served at once: usbip-win2 needs one; more come
/// only from other programs
const CONNECTIONS_MAX: usize = 2;

/// Whether the bridge serves a keyboard with this Device ID record (source
/// 1: Bluetooth SIG company id, 2: USB vendor id): only the model whose
/// descriptors and report layout it has (Magic Keyboard with Touch ID and
/// Numeric Keypad). Never decided by the device's name.
pub fn serves(source: u16, vendor: u16, product: u16) -> bool {
    let apple = matches!((source, vendor), (1, APPLE_BLUETOOTH) | (2, VID));
    apple && product == PID
}

const STRINGS: [&str; 5] = ["", "Apple Inc.", "Magic Keyboard", "BlueCasterHID2", "Keyboard"];

/// USB report descriptors from a Magic Keyboard with Touch ID and Numeric Keypad
/// (same generation as PID 0322). Windows and Orchard parse these.
const MI00_REPORT: &[u8] = &[
    0x06, 0x00, 0xFF, 0x09, 0x0B, 0xA1, 0x01, 0x06, 0x00, 0xFF, 0x09, 0x0B, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
    0x96, 0x04, 0x00, 0x85, 0xE0, 0x81, 0x22, 0x09, 0x0B, 0x96, 0x01, 0x00, 0x85, 0x9A, 0x81, 0x22, 0xC0, 0x06, 0x00,
    0xFF, 0x09, 0x14, 0xA1, 0x01, 0x85, 0x90, 0x05, 0x84, 0x75, 0x01, 0x95, 0x03, 0x15, 0x00, 0x25, 0x01, 0x09, 0x61,
    0x05, 0x85, 0x09, 0x44, 0x09, 0x46, 0x81, 0x02, 0x95, 0x05, 0x81, 0x01, 0x75, 0x08, 0x95, 0x01, 0x15, 0x00, 0x26,
    0xFF, 0x00, 0x09, 0x65, 0x81, 0x02, 0xC0,
];
const MI01_REPORT: &[u8] = &[
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75,
    0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08, 0x81, 0x01, 0x95, 0x05, 0x75, 0x01, 0x05, 0x08, 0x19, 0x01,
    0x29, 0x05, 0x91, 0x02, 0x95, 0x01, 0x75, 0x03, 0x91, 0x01, 0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xFF, 0x00,
    0x05, 0x07, 0x19, 0x00, 0x29, 0xFF, 0x81, 0x00, 0x05, 0x0C, 0x75, 0x01, 0x95, 0x01, 0x09, 0xB8, 0x15, 0x00, 0x25,
    0x01, 0x81, 0x02, 0x05, 0xFF, 0x09, 0x03, 0x75, 0x01, 0x95, 0x01, 0x81, 0x02, 0x05, 0x0C, 0x09, 0x40, 0x75, 0x01,
    0x95, 0x01, 0x81, 0x02, 0x0A, 0x9E, 0x01, 0x75, 0x01, 0x95, 0x01, 0x81, 0x02, 0x75, 0x04, 0x95, 0x01, 0x81, 0x03,
    0xC0, 0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x52, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x01, 0x09, 0xCD,
    0x81, 0x02, 0x09, 0xB3, 0x81, 0x02, 0x09, 0xB4, 0x81, 0x02, 0x09, 0xB5, 0x81, 0x02, 0x09, 0xB6, 0x81, 0x02, 0x81,
    0x01, 0x81, 0x01, 0x81, 0x01, 0x85, 0x09, 0x15, 0x00, 0x25, 0x01, 0x75, 0x08, 0x95, 0x01, 0x06, 0x01, 0xFF, 0x09,
    0x0B, 0xB1, 0x02, 0x75, 0x08, 0x95, 0x02, 0xB1, 0x01, 0xC0, 0x06, 0x00, 0xFF, 0x09, 0x06, 0xA1, 0x01, 0x06, 0x00,
    0xFF, 0x09, 0x06, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x85, 0x3F, 0x81, 0x22, 0xC0,
];
const MI02_REPORT: &[u8] = &[
    0x06, 0x00, 0xFF, 0x09, 0x4B, 0xA1, 0x01, 0x06, 0x00, 0xFF, 0x09, 0x4B, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x85, 0x20,
    0x95, 0x6B, 0x75, 0x08, 0x81, 0x02, 0x09, 0x4B, 0x85, 0x21, 0x96, 0x89, 0x02, 0x75, 0x08, 0x81, 0x02, 0x09, 0x4B,
    0x85, 0x22, 0x95, 0x3E, 0x75, 0x08, 0x81, 0x02, 0xC0,
];

/// Windows-facing virtual keyboard. Dropping it ends the USB/IP connection,
/// which Windows sees as the keyboard unplugged; dropping never blocks.
pub struct UsbHidBridge {
    state: Arc<Mutex<BridgeState>>,
    stop: Arc<AtomicBool>,
    tx: Sender<ToBridge>,
    threads: Vec<JoinHandle<()>>,
    port: u16,
    exe: PathBuf,
    attached: Arc<AtomicBool>,
}

struct BridgeState {
    last: HashMap<u8, Vec<u8>>,
    pending_in: [VecDeque<(u32, usize)>; 3],
    reports: VecDeque<Vec<u8>>,
    reports_mi00: VecDeque<Vec<u8>>,
    outputs: VecDeque<Vec<u8>>,
    out: Option<TcpStream>,
    configured: bool,
    protocol: u8,
}

enum ToBridge {
    Attached(TcpStream),
    Detached,
    Urb(Urb),
    Stop,
}

struct Urb {
    command: u32,
    seq: u32,
    direction: u32,
    ep: u32,
    length: usize,
    setup: [u8; 8],
    unlink: u32,
    payload: Vec<u8>,
}

impl UsbHidBridge {
    /// Starts the USB/IP server; [`Self::attach`] then has usbip-win2
    /// attach the keyboard. `None` when usbip-win2 is not installed: the
    /// HID host keeps using SendInput.
    pub fn start() -> Option<Self> {
        let exe = match usbip_exe() {
            Ok(exe) => exe,
            Err(e) => {
                tracing::warn!("hid: {e}; the virtual USB keyboard needs usbip-win2");
                return None;
            }
        };
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        listener.set_nonblocking(true).ok()?;
        let state = Arc::new(Mutex::new(BridgeState::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let mut threads = Vec::new();
        {
            let stop = stop.clone();
            let tx = tx.clone();
            threads.push(thread::spawn(move || serve(listener, tx, stop)));
        }
        {
            let state = state.clone();
            threads.push(thread::spawn(move || run(rx, state)));
        }
        tracing::info!("hid: USB/IP Magic Keyboard server on 127.0.0.1:{port}");
        Some(Self { state, stop, tx, threads, port, exe, attached: Arc::new(AtomicBool::new(false)) })
    }

    /// Has usbip-win2 attach the keyboard for Windows (once)
    pub fn attach(&mut self) {
        if self.attached.swap(true, Ordering::AcqRel) {
            return;
        }
        let exe = self.exe.clone();
        let port = self.port;
        let stop = self.stop.clone();
        self.threads.push(thread::spawn(move || {
            if let Err(e) = attach_bus(exe, port, BUSID, || true, &stop) {
                tracing::warn!("hid: USB keyboard attach failed: {e}");
            } else {
                tracing::info!("hid: virtual USB Magic Keyboard attached for Windows");
            }
        }));
    }

    /// True once Windows is reading keyboard reports. If the virtual device
    /// fails to start, HidUsb never queues those reads and the HID host
    /// keeps using SendInput.
    pub fn live(&self) -> bool {
        let s = lock(&self.state);
        s.out.is_some() && s.configured && !s.pending_in[1].is_empty()
    }

    /// One input report, report ID first, as the Bluetooth keyboard sent it
    pub fn push_report(&self, report: &[u8]) {
        if report.is_empty() {
            return;
        }
        let mut s = lock(&self.state);
        let usb = bluetooth_to_usb(report);
        s.last.insert(usb[0], usb.clone());
        let queue = if usb[0] == 0x90 { &mut s.reports_mi00 } else { &mut s.reports };
        if queue.len() >= QUEUE_MAX {
            queue.pop_front();
        }
        queue.push_back(usb);
        let _ = flush_in(&mut s);
    }

    /// Output or feature reports Windows sent (keyboard lights, Apple vendor)
    pub fn take_output(&self) -> Option<Vec<u8>> {
        lock(&self.state).outputs.pop_front()
    }
}

impl Drop for UsbHidBridge {
    /// Runs on the BTstack thread: the connection closes at once (Windows
    /// unplugs the keyboard); the threads are joined in the background
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.tx.send(ToBridge::Stop);
        lock(&self.state).close();
        let threads = std::mem::take(&mut self.threads);
        thread::spawn(move || {
            for t in threads {
                let _ = t.join();
            }
        });
    }
}

impl BridgeState {
    fn new() -> Self {
        Self {
            last: HashMap::new(),
            pending_in: Default::default(),
            reports: VecDeque::new(),
            reports_mi00: VecDeque::new(),
            outputs: VecDeque::new(),
            out: None,
            configured: false,
            protocol: 1,
        }
    }

    fn close(&mut self) {
        if let Some(out) = self.out.take() {
            let _ = out.shutdown(Shutdown::Both);
        }
        self.pending_in = Default::default();
        self.reports.clear();
        self.reports_mi00.clear();
        self.configured = false;
    }
}

fn lock(state: &Mutex<BridgeState>) -> std::sync::MutexGuard<'_, BridgeState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

fn serve(listener: TcpListener, tx: Sender<ToBridge>, stop: Arc<AtomicBool>) {
    let attached = Arc::new(AtomicBool::new(false));
    let open = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                if open.load(Ordering::Acquire) >= CONNECTIONS_MAX {
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                open.fetch_add(1, Ordering::AcqRel);
                let (tx, attached, open) = (tx.clone(), attached.clone(), open.clone());
                thread::spawn(move || {
                    let owner = client_owner(&stream);
                    if let Err(e) = connection(stream, &tx, &attached, owner) {
                        tracing::debug!("hid: USB/IP keyboard connection: {e}");
                    }
                    open.fetch_sub(1, Ordering::AcqRel);
                });
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(50)),
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// One USB/IP connection; `owner` is the process at its client end (only
/// usbip-win2's driver may import the keyboard: see [`may_import`])
fn connection(mut s: TcpStream, tx: &Sender<ToBridge>, attached: &AtomicBool, owner: Option<u32>) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_nodelay(true)?;
    let mut h = [0u8; 8];
    s.read_exact(&mut h)?;
    let (version, op, status) = (u16::from_be_bytes([h[0], h[1]]), u16::from_be_bytes([h[2], h[3]]), be32(&h, 4));
    if version != VERSION || status != 0 {
        return Ok(());
    }
    match op {
        OP_REQ_DEVLIST => {
            let mut r = Vec::new();
            r.extend_from_slice(&VERSION.to_be_bytes());
            r.extend_from_slice(&5u16.to_be_bytes());
            r.extend_from_slice(&0u32.to_be_bytes());
            r.extend_from_slice(&1u32.to_be_bytes());
            r.extend_from_slice(&device_record());
            r.extend_from_slice(&interface_records());
            s.write_all(&r)
        }
        OP_REQ_IMPORT => {
            let mut bus = [0u8; 32];
            s.read_exact(&mut bus)?;
            let end = bus.iter().position(|&b| b == 0).unwrap_or(32);
            let mut r = Vec::new();
            r.extend_from_slice(&VERSION.to_be_bytes());
            r.extend_from_slice(&3u16.to_be_bytes());
            if &bus[..end] != BUSID.as_bytes() {
                r.extend_from_slice(&1u32.to_be_bytes());
                return s.write_all(&r);
            }
            // Another program would receive every keystroke
            if !may_import(owner, IMPORTERS) {
                tracing::warn!("hid: refused an import of the virtual USB keyboard by another program");
                r.extend_from_slice(&1u32.to_be_bytes());
                return s.write_all(&r);
            }
            if attached.swap(true, Ordering::AcqRel) {
                r.extend_from_slice(&1u32.to_be_bytes());
                return s.write_all(&r);
            }
            r.extend_from_slice(&0u32.to_be_bytes());
            r.extend_from_slice(&device_record());
            let result = s.write_all(&r).and_then(|()| {
                let _ = tx.send(ToBridge::Attached(s.try_clone()?));
                loop {
                    let urb = read_urb(&mut s)?;
                    if tx.send(ToBridge::Urb(urb)).is_err() {
                        return Ok(());
                    }
                }
            });
            let _ = tx.send(ToBridge::Detached);
            attached.store(false, Ordering::Release);
            result
        }
        _ => Ok(()),
    }
}

fn run(rx: Receiver<ToBridge>, state: Arc<Mutex<BridgeState>>) {
    while let Ok(msg) = rx.recv() {
        match msg {
            ToBridge::Attached(out) => {
                let mut s = lock(&state);
                s.close();
                s.out = Some(out);
            }
            ToBridge::Detached => lock(&state).close(),
            ToBridge::Urb(urb) => {
                let mut s = lock(&state);
                if let Err(e) = handle_urb(&mut s, urb) {
                    tracing::debug!("hid: USB keyboard URB: {e}");
                    s.close();
                }
            }
            ToBridge::Stop => break,
        }
    }
}

fn handle_urb(s: &mut BridgeState, u: Urb) -> io::Result<()> {
    if u.command == CMD_UNLINK {
        let mut cancelled = false;
        for q in &mut s.pending_in {
            let before = q.len();
            q.retain(|&(seq, _)| seq != u.unlink);
            cancelled |= q.len() != before;
        }
        let mut r = Vec::with_capacity(48);
        for v in [RET_UNLINK, u.seq, 0, 0, 0] {
            r.extend_from_slice(&v.to_be_bytes());
        }
        r.extend_from_slice(&(if cancelled { UNLINKED } else { 0 }).to_be_bytes());
        r.extend_from_slice(&[0; 24]);
        return write_out(s, &r);
    }
    if u.ep == 0 {
        return control(s, &u);
    }
    match (u.direction, u.ep) {
        (1, 1..=3) if u.length > 0 => {
            let slot = (u.ep - 1) as usize;
            if s.pending_in[slot].len() >= QUEUE_MAX {
                return Err(io::Error::other("excess queued keyboard reads"));
            }
            s.pending_in[slot].push_back((u.seq, u.length));
            flush_in(s)
        }
        _ => reply(s, u.seq, &[], STALL, 0),
    }
}

fn control(s: &mut BridgeState, u: &Urb) -> io::Result<()> {
    let setup = u.setup;
    let (typ, req) = (setup[0], setup[1]);
    let value = u16::from_le_bytes([setup[2], setup[3]]);
    let index = u16::from_le_bytes([setup[4], setup[5]]);
    let size = u16::from_le_bytes([setup[6], setup[7]]) as usize;
    let cut = |d: &[u8]| d[..d.len().min(size)].to_vec();
    match (typ, req) {
        (0x80, 6) => {
            let (kind, n) = ((value >> 8) as u8, (value & 0xFF) as usize);
            let d = match kind {
                1 => Some(device_descriptor()),
                2 => Some(config_descriptor()),
                3 => string_descriptor(n),
                _ => None,
            };
            if let Some(d) = d {
                return reply(s, u.seq, &cut(&d), 0, 0);
            }
        }
        (0x00, 9) => {
            s.configured = value != 0;
            return reply(s, u.seq, &[], 0, 0);
        }
        (0x01, 11) | (0x02, 1) | (0x00, 5) | (0x00, 1) | (0x00, 3) => return reply(s, u.seq, &[], 0, 0),
        (0x80, 0) | (0x81, 0) | (0x82, 0) => return reply(s, u.seq, &cut(&[0, 0]), 0, 0),
        (0x80, 8) => return reply(s, u.seq, &cut(&[u8::from(s.configured)]), 0, 0),
        (0x81, 10) => return reply(s, u.seq, &cut(&[0]), 0, 0),
        (0x81, 6) => {
            let kind = (value >> 8) as u8;
            let iface = index as usize;
            let d = match kind {
                0x21 => Some(hid_descriptor(iface_report(iface).len() as u16)),
                0x22 => Some(iface_report(iface).to_vec()),
                _ => None,
            };
            if let Some(d) = d {
                return reply(s, u.seq, &cut(&d), 0, 0);
            }
        }
        (0xA1, 1) => {
            let id = (value & 0xFF) as u8;
            let mut report = s.last.get(&id).cloned().unwrap_or_else(|| vec![id]);
            if id == 0x34 && report.len() < 77 {
                report.resize(77, 0);
                report[0] = 0x34;
            }
            return reply(s, u.seq, &cut(&report), 0, 0);
        }
        (0x21, 9) => {
            if !u.payload.is_empty() {
                s.outputs.push_back(u.payload.clone());
            }
            return reply(s, u.seq, &[], 0, u.payload.len());
        }
        (0xA1, 2) => return reply(s, u.seq, &cut(&[0]), 0, 0),
        (0x21, 10) => return reply(s, u.seq, &[], 0, 0),
        (0xA1, 3) => return reply(s, u.seq, &cut(&[s.protocol]), 0, 0),
        (0x21, 11) => {
            s.protocol = (value & 0xFF) as u8;
            return reply(s, u.seq, &[], 0, 0);
        }
        _ => {}
    }
    reply(s, u.seq, &[], STALL, 0)
}

fn flush_in(s: &mut BridgeState) -> io::Result<()> {
    while !s.pending_in[1].is_empty() && !s.reports.is_empty() {
        let (seq, size) = s.pending_in[1].pop_front().unwrap_or_default();
        let mut data = s.reports.pop_front().unwrap_or_default();
        if data.len() > size {
            data.truncate(size);
        }
        reply(s, seq, &data, 0, 0)?;
    }
    while !s.pending_in[0].is_empty() && !s.reports_mi00.is_empty() {
        let (seq, size) = s.pending_in[0].pop_front().unwrap_or_default();
        let mut data = s.reports_mi00.pop_front().unwrap_or_default();
        if data.len() > size {
            data.truncate(size);
        }
        reply(s, seq, &data, 0, 0)?;
    }
    Ok(())
}

fn iface_report(iface: usize) -> &'static [u8] {
    match iface {
        0 => MI00_REPORT,
        2 => MI02_REPORT,
        _ => MI01_REPORT,
    }
}

/// This Magic Keyboard's Bluetooth report 1 is already the 10-byte layout
/// the USB descriptor uses: modifiers, reserved, six key codes, then the
/// eject / Fn / menu bits. Pass it through so Orchard and Windows see the
/// same keys the keyboard sent.
fn bluetooth_to_usb(report: &[u8]) -> Vec<u8> {
    report.to_vec()
}

fn reply(s: &mut BridgeState, seq: u32, data: &[u8], status: i32, out_length: usize) -> io::Result<()> {
    let mut r = Vec::with_capacity(48 + data.len());
    for v in [RET_SUBMIT, seq, 0, 0, 0] {
        r.extend_from_slice(&v.to_be_bytes());
    }
    let actual = if data.is_empty() { out_length } else { data.len() } as i32;
    for v in [status, actual, 0, 0, 0] {
        r.extend_from_slice(&v.to_be_bytes());
    }
    r.extend_from_slice(&[0; 8]);
    r.extend_from_slice(data);
    write_out(s, &r)
}

fn write_out(s: &mut BridgeState, bytes: &[u8]) -> io::Result<()> {
    match &mut s.out {
        Some(out) => out.write_all(bytes),
        None => Ok(()),
    }
}

fn device_descriptor() -> Vec<u8> {
    let mut d = vec![18, 1, 0x00, 0x02, 0x00, 0, 0, 64];
    d.extend_from_slice(&VID.to_le_bytes());
    d.extend_from_slice(&PID.to_le_bytes());
    d.extend_from_slice(&[0x20, 0x04, 1, 2, 3, 1]);
    d
}

fn hid_descriptor(report_len: u16) -> Vec<u8> {
    let mut d = vec![9, 0x21, 0x11, 0x01, 0, 1, 0x22];
    d.extend_from_slice(&report_len.to_le_bytes());
    d
}

fn config_descriptor() -> Vec<u8> {
    let mut body = Vec::new();
    for (iface, subclass, protocol, ep, report) in [
        (0u8, 0u8, 0u8, 0x81u8, MI00_REPORT.len() as u16),
        (1, 1, 1, 0x82, MI01_REPORT.len() as u16),
        (2, 0, 0, 0x83, MI02_REPORT.len() as u16),
    ] {
        body.extend_from_slice(&[9, 4, iface, 0, 1, 3, subclass, protocol, 4]);
        body.extend_from_slice(&hid_descriptor(report));
        body.extend_from_slice(&[7, 5, ep, 3, 0x10, 0, 8]);
    }
    let total = (9 + body.len()) as u16;
    let mut c = vec![9, 2];
    c.extend_from_slice(&total.to_le_bytes());
    c.extend_from_slice(&[3, 1, 0, 0xA0, 50]);
    c.extend_from_slice(&body);
    c
}

fn string_descriptor(n: usize) -> Option<Vec<u8>> {
    if n == 0xEE {
        let mut d = vec![0x12, 3];
        for c in "MSFT100".encode_utf16() {
            d.extend_from_slice(&c.to_le_bytes());
        }
        d.push(0x20);
        d.push(0);
        return Some(d);
    }
    let body: Vec<u8> =
        if n == 0 { vec![0x09, 0x04] } else { STRINGS.get(n)?.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let mut d = vec![(body.len() + 2) as u8, 3];
    d.extend_from_slice(&body);
    Some(d)
}

fn device_record() -> Vec<u8> {
    let mut r = vec![0u8; 256];
    r[..17].copy_from_slice(b"/local/bluecaster");
    let mut bus = [0u8; 32];
    bus[..BUSID.len()].copy_from_slice(BUSID.as_bytes());
    r.extend_from_slice(&bus);
    for v in [1u32, 1, 3] {
        r.extend_from_slice(&v.to_be_bytes());
    }
    for v in [VID, PID, 0x0100] {
        r.extend_from_slice(&v.to_be_bytes());
    }
    r.extend_from_slice(&[0x00, 0, 0, 1, 1, 3]);
    r
}

fn interface_records() -> Vec<u8> {
    let mut r = Vec::new();
    for (subclass, protocol) in [(0u8, 0u8), (1, 1), (0, 0)] {
        r.extend_from_slice(&[3, subclass, protocol, 0]);
    }
    r
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn read_urb(r: &mut impl Read) -> io::Result<Urb> {
    let mut h = [0u8; 48];
    r.read_exact(&mut h)?;
    let (command, seq, direction, ep) = (be32(&h, 0), be32(&h, 4), be32(&h, 12), be32(&h, 16));
    let bad = |what: &str| io::Error::new(ErrorKind::InvalidData, what.to_owned());
    let mut urb = Urb { command, seq, direction, ep, length: 0, setup: [0; 8], unlink: 0, payload: Vec::new() };
    match command {
        CMD_UNLINK => urb.unlink = be32(&h, 20),
        CMD_SUBMIT => {
            let length = be32(&h, 24) as i32;
            if !(0..=65536).contains(&length) || direction > 1 {
                return Err(bad("invalid USB/IP submit"));
            }
            urb.length = length as usize;
            urb.setup.copy_from_slice(&h[40..48]);
            if direction == 0 {
                urb.payload = vec![0; urb.length];
                r.read_exact(&mut urb.payload)?;
            }
        }
        _ => return Err(bad("unknown USB/IP operation")),
    }
    Ok(urb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the model whose descriptors the bridge has, by its Device ID
    /// record (either vendor id source)
    #[test]
    fn serves_only_the_model_it_has_descriptors_of() {
        assert!(serves(2, 0x05AC, 0x0322));
        assert!(serves(1, 0x004C, 0x0322));
        assert!(!serves(2, 0x05AC, 0x029C));
        assert!(!serves(1, 0x05AC, 0x0322));
        assert!(!serves(2, 0x046D, 0x0322));
    }

    #[test]
    fn composite_keyboard_exposes_mi_01() {
        let c = config_descriptor();
        assert_eq!(c[4], 3);
        assert!(c.windows(9).any(|w| w == [9, 4, 1, 0, 1, 3, 1, 1, 4]));
        let d = device_descriptor();
        assert_eq!(&d[8..12], &[0xAC, 0x05, 0x22, 0x03]);
        assert_eq!(MI01_REPORT.len(), 207);
        assert_eq!(MI00_REPORT.len(), 83);
        let sample = [0x01, 0x02, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02];
        assert_eq!(bluetooth_to_usb(&sample), sample);
    }
}
