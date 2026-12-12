//! QCY earbuds offer LDAC only while their LDAC setting is on: QCY's app
//! turns it on and off. A profile that asks for LDAC turns it on the same way
//! ([`super::CodecSwitch`]), and turns it off again when LDAC still did not
//! come of it.
//!
//! Unlike the other makers here, QCY's app does not use the audio link: it
//! speaks to the earbuds over Bluetooth LE, through a GATT service of QCY's
//! own (0xA001), at the LE address the earbuds advertise. That address is not
//! the classic one. The earbuds' advertisement carries manufacturer data
//! under the id 0x521C: its first two bytes are QCY's model id (high byte
//! first), and two 6-byte blocks hold each earbud's classic address with the
//! bytes in a shuffled order (data bytes 12, 11, 13, 16, 15, 14 for one
//! earbud, 19, 18, 20, 23, 22, 21 for the other). The earbuds are found by
//! the classic address of the connected device in one of those blocks; which
//! end of the address comes first is not known, so both orders match.
//!
//! In the service, characteristic 0x1001 takes commands and 0x1002 notifies
//! the answers. A frame is `FF | n | item, length, value | ...`, where `n`
//! counts the bytes after it; there is no checksum. A read is item 0xFE with
//! the wanted item as its value (`FF 03 FE 01 23`); the answer carries the
//! item and its value (`FF 03 23 01 01`). A write is the item with its new
//! value. Item 0x23 is the LDAC setting: 01 on, 02 off (00 off on some
//! models). Item 0x24 is dual device connection, read for the log only.
//!
//! Nothing is written unless the LDAC setting was read first and reads off;
//! the value it had is written back by [`set_back`]. On some models LDAC and
//! dual device connection exclude each other: turning LDAC on turns dual
//! device connection off and restarts the earbuds. BlueCaster never writes
//! dual device connection, so it stays off after LDAC is set back. No other
//! item is ever written. The earbuds' LE link is a connection of its own,
//! without pairing; it is closed before the stream goes on.
//!
//! This needs the LE core with LE Audio or hearing aids on: without it the
//! earbuds cannot be reached and nothing is done. Earbuds whose service is
//! the other variant (0xA002, another chip's framing) are left alone.
//!
//! QCY has no known id in a Device ID record and no service of its own on
//! the classic side: only developer mode's "Always" uses this, and the
//! advertisement decides whether the earbuds are QCY's. Not tried with real
//! earbuds yet: used only in developer mode ([`super::Vendor::untested`]).

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use bt_host::{BtHost, LeAddr, LeDeviceId, LeGattService, LeScanResult};
use codec::CodecKind;

use super::{Asked, CodecSwitch};

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

/// The manufacturer id of QCY's advertisement data
const COMPANY: u16 = 0x521C;
/// QCY's GATT service and its characteristics
const SERVICE: u16 = 0xA001;
const COMMAND: u16 = 0x1001;
const SETTINGS: u16 = 0x1002;
/// The other chip's service: another framing, not supported
const OTHER_SERVICE: u16 = 0xA002;

const START: u8 = 0xFF;
const READ: u8 = 0xFE;
const LDAC: u8 = 0x23;
const DUAL_DEVICE: u8 = 0x24;

const ON: u8 = 0x01;
const OFF: u8 = 0x02;
/// Off on the models that write it as zero
const OFF_ZERO: u8 = 0x00;

/// Data bytes of the advertisement that hold each earbud's classic address
const ADDRESS_BLOCKS: [[usize; 6]; 2] = [[12, 11, 13, 16, 15, 14], [19, 18, 20, 23, 22, 21]];

/// How long the earbuds' advertisement is looked for
const SCAN_TIMEOUT: Duration = Duration::from_secs(10);
const SCAN_POLL: Duration = Duration::from_millis(250);
/// How long the LE link and its service discovery may take
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
/// How long an answer to a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2000);
/// How long the earbuds are given after a write before it is read back
/// (they may restart for it)
const WRITE_WAIT: Duration = Duration::from_secs(3);

/// A read request
fn read_request(item: u8) -> [u8; 5] {
    [START, 3, READ, 1, item]
}

/// A write of a one-byte value
fn write_request(item: u8, value: u8) -> [u8; 5] {
    [START, 3, item, 1, value]
}

/// The items of a notification: one or more frames back to back. None when
/// it is not in QCY's format.
fn items(mut data: &[u8]) -> Option<Vec<(u8, Vec<u8>)>> {
    if data.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    while !data.is_empty() {
        let [START, n, rest @ ..] = data else { return None };
        let n = usize::from(*n);
        let mut body = rest.get(..n)?;
        data = &rest[n..];
        while !body.is_empty() {
            let [item, len, value @ ..] = body else { return None };
            let len = usize::from(*len);
            out.push((*item, value.get(..len)?.to_vec()));
            body = &value[len..];
        }
    }
    Some(out)
}

/// The one-byte value of `item` in a notification
fn value_of(data: &[u8], item: u8) -> Option<u8> {
    items(data)?.into_iter().find_map(|(i, v)| match v[..] {
        [value] if i == item => Some(value),
        _ => None,
    })
}

/// The LDAC setting's values
fn ldac_name(value: u8) -> Option<&'static str> {
    match value {
        ON => Some("on"),
        OFF | OFF_ZERO => Some("off"),
        _ => None,
    }
}

/// The manufacturer data under `company` in advertising data, after the id
fn manufacturer_data(ad: &[u8], company: u16) -> Option<&[u8]> {
    let mut rest = ad;
    while let [len, tail @ ..] = rest {
        let len = usize::from(*len);
        if len == 0 {
            break;
        }
        let field = tail.get(..len)?;
        rest = &tail[len..];
        if let [0xFF, lo, hi, data @ ..] = field
            && u16::from_le_bytes([*lo, *hi]) == company
        {
            return Some(data);
        }
    }
    None
}

/// QCY's manufacturer data in an advertiser's report or scan response
fn qcy_data(r: &LeScanResult) -> Option<&[u8]> {
    manufacturer_data(&r.adv, COMPANY).or_else(|| manufacturer_data(&r.scan_rsp, COMPANY))
}

/// QCY's model id in the manufacturer data
fn model_id(data: &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes([*data.first()?, *data.get(1)?]))
}

/// Whether the manufacturer data holds `addr` as one earbud's classic
/// address, in either byte order
fn names_classic(data: &[u8], addr: [u8; 6]) -> bool {
    let mut reversed = addr;
    reversed.reverse();
    ADDRESS_BLOCKS.iter().any(|block| {
        let mut got = [0u8; 6];
        for (g, &i) in got.iter_mut().zip(block) {
            match data.get(i) {
                Some(&b) => *g = b,
                None => return false,
            }
        }
        got == addr || got == reversed
    })
}

/// Whether an advertiser is the earbuds with this classic address: QCY's
/// data naming it, or QCY's data from that very address
fn is_theirs(r: &LeScanResult, addr: [u8; 6]) -> bool {
    qcy_data(r)
        .is_some_and(|d| names_classic(d, addr) || r.addr.addr == addr || r.identity.is_some_and(|i| i.addr == addr))
}

/// A 16-bit UUID, also when given in its 128-bit form on the Bluetooth base
fn short_uuid(uuid16: u16, uuid128: &[u8; 16]) -> Option<u16> {
    const BASE_TAIL: [u8; 12] = [0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB];
    if uuid16 != 0 {
        return Some(uuid16);
    }
    (uuid128[..2] == [0, 0] && uuid128[4..] == BASE_TAIL).then(|| u16::from_be_bytes([uuid128[2], uuid128[3]]))
}

/// The value handles of the command and settings characteristics, and
/// whether the command takes a write with response
fn find_characteristics(services: &[LeGattService]) -> Option<(u16, u16, bool)> {
    const WRITE_WITHOUT_RESPONSE: u16 = 0x04;
    const WRITE: u16 = 0x08;
    let service = services.iter().find(|s| short_uuid(s.uuid16, &s.uuid128) == Some(SERVICE))?;
    let chr = |uuid| service.chars.iter().find(|c| short_uuid(c.uuid16, &c.uuid128) == Some(uuid));
    let (command, settings) = (chr(COMMAND)?, chr(SETTINGS)?);
    let with_response = command.properties & WRITE != 0;
    if !with_response && command.properties & WRITE_WITHOUT_RESPONSE == 0 {
        return None;
    }
    Some((command.value_handle, settings.value_handle, with_response))
}

/// What came of waiting for a notification
#[derive(Debug, Clone, PartialEq, Eq)]
enum Next {
    Data(Vec<u8>),
    Timeout,
    /// The LE link went: the earbuds went away, or restart
    Gone,
}

/// The earbuds' control, as [`ask`] and [`set_back`] use it
trait Control {
    /// Sends a frame to the command characteristic: false when the link
    /// went
    fn send(&mut self, frame: &[u8]) -> bool;
    /// The next notification of the settings characteristic until
    /// `deadline`
    fn next(&mut self, deadline: Instant) -> Next;
}

/// What came of a read
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Value(u8),
    NoAnswer,
    Gone,
}

/// Reads one item; notifications of other items are passed over
fn read(c: &mut dyn Control, item: u8) -> Read {
    if !c.send(&read_request(item)) {
        return Read::Gone;
    }
    let deadline = Instant::now() + ANSWER_TIMEOUT;
    loop {
        match c.next(deadline) {
            Next::Data(d) => {
                if let Some(v) = value_of(&d, item) {
                    return Read::Value(v);
                }
                tracing::debug!("QCY: notification passed over ({} bytes)", d.len());
            }
            Next::Timeout => return Read::NoAnswer,
            Next::Gone => return Read::Gone,
        }
    }
}

/// Writes the LDAC setting and reads it back. True unless the earbuds kept
/// another value: they may restart for it (the link goes), and a new
/// connection tells what they offer.
fn write_ldac(c: &mut dyn Control, value: u8) -> bool {
    let name = ldac_name(value).unwrap_or("not known");
    if !c.send(&write_request(LDAC, value)) {
        tracing::info!("QCY: the LE link went at the write of LDAC {name}");
        return true;
    }
    let deadline = Instant::now() + WRITE_WAIT;
    loop {
        match c.next(deadline) {
            Next::Data(_) => {}
            Next::Timeout => break,
            Next::Gone => {
                tracing::info!("QCY: LDAC {name} written, the earbuds restart");
                return true;
            }
        }
    }
    match read(c, LDAC) {
        Read::Value(v) if v == value => {
            tracing::info!("QCY: LDAC {name} written");
            true
        }
        Read::Value(v) => {
            tracing::warn!("QCY: the earbuds did not take LDAC {name} (they report {v:#04X})");
            false
        }
        Read::Gone => {
            tracing::info!("QCY: LDAC {name} written, the earbuds restart");
            true
        }
        Read::NoAnswer => {
            tracing::info!("QCY: LDAC {name} written, not read back");
            true
        }
    }
}

/// Reads the LDAC setting and turns it on when it reads off
fn switch_on(c: &mut dyn Control) -> Asked {
    let before = match read(c, LDAC) {
        Read::Value(v) => v,
        Read::NoAnswer => {
            tracing::info!("QCY: no answer to the LDAC read");
            return Asked::Nothing;
        }
        Read::Gone => return Asked::Nothing,
    };
    match before {
        ON => {
            tracing::info!("QCY: LDAC is on");
            return Asked::AlreadySet;
        }
        OFF | OFF_ZERO => tracing::info!("QCY: LDAC is off ({before:#04X})"),
        _ => {
            tracing::info!("QCY: LDAC setting {before:#04X} is not one known, left as it is");
            return Asked::Nothing;
        }
    }
    if let Read::Value(ON) = read(c, DUAL_DEVICE) {
        tracing::info!("QCY: dual device connection is on; some models turn it off for LDAC and restart");
    }
    if write_ldac(c, ON) { Asked::Written(u32::from(before)) } else { Asked::Nothing }
}

/// Writes the LDAC setting back to the off value read before, if it reads on
fn restore(c: &mut dyn Control, before: u8) -> bool {
    match read(c, LDAC) {
        Read::Value(ON) => {}
        Read::Value(v) => {
            tracing::info!("QCY: LDAC reads {v:#04X}, nothing to set back");
            return false;
        }
        Read::NoAnswer => {
            tracing::info!("QCY: no answer to the LDAC read, nothing set back");
            return false;
        }
        Read::Gone => return false,
    }
    let written = write_ldac(c, before);
    if written {
        tracing::info!("QCY: dual device connection is left as the earbuds have it now");
    }
    written
}

/// An LE link of ours; closed when dropped
struct LeDevice<'a> {
    host: &'a BtHost,
    id: LeDeviceId,
}

impl Drop for LeDevice<'_> {
    fn drop(&mut self) {
        self.host.le_disconnect(self.id);
    }
}

/// The LE link to the earbuds' control
struct LeLink<'a> {
    device: LeDevice<'a>,
    command: u16,
    with_response: bool,
    notifications: Receiver<Vec<u8>>,
}

impl<'a> LeLink<'a> {
    /// Finds the earbuds with this classic address over LE, connects and
    /// subscribes to the answers
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<LeLink<'a>> {
        if !host.le_ready() && !host.asha_ready() {
            tracing::info!(
                "QCY: Bluetooth LE is not running (LE Audio or hearing aids off), the setting is not reached"
            );
            return None;
        }
        let at = find(host, addr)?;
        let device = match host.le_connect_unsecured(at, "", CONNECT_TIMEOUT) {
            Ok(id) => LeDevice { host, id },
            Err(e) => {
                tracing::info!("QCY: no LE link to the earbuds ({e})");
                return None;
            }
        };
        let services = host.le_services(device.id);
        let Some((command, settings, with_response)) = find_characteristics(&services) else {
            let short: Vec<u16> = services.iter().filter_map(|s| short_uuid(s.uuid16, &s.uuid128)).collect();
            if short.contains(&OTHER_SERVICE) {
                tracing::info!("QCY: these earbuds use the other control service, not supported");
            } else {
                tracing::info!("QCY: no QCY control service (services {short:04X?})");
            }
            return None;
        };
        let notifications = match host.le_watch(device.id, settings) {
            Ok(rx) => rx,
            Err(e) => {
                tracing::info!("QCY: the answers cannot be subscribed to (error {e:#04X})");
                return None;
            }
        };
        Some(LeLink { device, command, with_response, notifications })
    }
}

impl Control for LeLink<'_> {
    fn send(&mut self, frame: &[u8]) -> bool {
        let (host, id) = (self.device.host, self.device.id);
        let r = if self.with_response {
            host.le_write(id, self.command, frame.to_vec())
        } else {
            host.le_write_command(id, self.command, frame.to_vec())
        };
        match r {
            Ok(()) => true,
            Err(e) => {
                tracing::info!("QCY: write failed (error {e:#04X})");
                false
            }
        }
    }

    fn next(&mut self, deadline: Instant) -> Next {
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Next::Timeout;
            }
            // Looked at now and then: the link may go while the receiver
            // stays open
            match self.notifications.recv_timeout(left.min(Duration::from_millis(500))) {
                Ok(d) => return Next::Data(d),
                Err(RecvTimeoutError::Disconnected) => return Next::Gone,
                Err(RecvTimeoutError::Timeout) if !self.device.host.le_connected(self.device.id) => return Next::Gone,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

/// The LE address the earbuds advertise QCY's data from. A connectable
/// advertiser is waited for; the address of one that is not is tried when
/// no other shows.
fn find(host: &BtHost, addr: [u8; 6]) -> Option<LeAddr> {
    if !host.le_scan_start() {
        return None;
    }
    let deadline = Instant::now() + SCAN_TIMEOUT;
    let mut seen: Option<LeScanResult> = None;
    while Instant::now() < deadline {
        std::thread::sleep(SCAN_POLL);
        let (connectable, other): (Vec<_>, Vec<_>) =
            host.le_scan_results().into_iter().filter(|r| is_theirs(r, addr)).partition(|r| r.connectable);
        if let Some(r) = connectable.into_iter().next() {
            seen = Some(r);
            break;
        }
        if seen.is_none() {
            seen = other.into_iter().next();
        }
    }
    host.le_scan_stop();
    let Some(r) = seen else {
        tracing::info!("QCY: the earbuds were not seen over LE in {} s", SCAN_TIMEOUT.as_secs());
        return None;
    };
    let model = qcy_data(&r).and_then(model_id);
    tracing::info!(
        "QCY: earbuds seen over LE (model id {}{})",
        model.map_or("not given".into(), |m| format!("{m:#06X}")),
        if r.connectable { "" } else { ", not connectable" }
    );
    Some(r.addr)
}

/// Asks for the LDAC setting on ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = LeLink::open(host, addr) else { return Asked::Nothing };
    switch_on(&mut link)
}

/// Sets the LDAC setting back off ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(before) = u8::try_from(before).ok().filter(|&b| matches!(b, OFF | OFF_ZERO)) else { return false };
    let Some(mut link) = LeLink::open(host, addr) else { return false };
    restore(&mut link, before)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// Earbuds that answer from a script: each frame sent queues its
    /// answers
    struct Fake {
        sent: Vec<Vec<u8>>,
        script: VecDeque<Vec<Next>>,
        pending: VecDeque<Next>,
    }

    impl Fake {
        fn new(script: Vec<Vec<Next>>) -> Fake {
            Fake { sent: Vec::new(), script: script.into(), pending: VecDeque::new() }
        }

        /// The frames sent that were not reads
        fn writes(&self) -> Vec<&Vec<u8>> {
            self.sent.iter().filter(|f| f[2] != READ).collect()
        }
    }

    impl Control for Fake {
        fn send(&mut self, frame: &[u8]) -> bool {
            self.sent.push(frame.to_vec());
            if let Some(answers) = self.script.pop_front() {
                self.pending.extend(answers);
            }
            true
        }

        fn next(&mut self, _deadline: Instant) -> Next {
            self.pending.pop_front().unwrap_or(Next::Timeout)
        }
    }

    fn data(s: &str) -> Next {
        Next::Data(hex(s))
    }

    #[test]
    fn requests_as_the_earbuds_take_them() {
        assert_eq!(read_request(LDAC).to_vec(), hex("FF 03 FE 01 23"));
        assert_eq!(read_request(DUAL_DEVICE).to_vec(), hex("FF 03 FE 01 24"));
        assert_eq!(write_request(LDAC, ON).to_vec(), hex("FF 03 23 01 01"));
        assert_eq!(write_request(LDAC, OFF).to_vec(), hex("FF 03 23 01 02"));
        assert_eq!(write_request(LDAC, OFF_ZERO).to_vec(), hex("FF 03 23 01 00"));
    }

    #[test]
    fn answers_as_the_earbuds_send_them() {
        assert_eq!(value_of(&hex("FF 03 23 01 01"), LDAC), Some(ON));
        assert_eq!(value_of(&hex("FF 03 24 01 01"), DUAL_DEVICE), Some(ON));
        assert_eq!(value_of(&hex("FF 03 09 01 02"), 0x09), Some(OFF));
        assert_eq!(value_of(&hex("FF 03 23 01 00"), LDAC), Some(OFF_ZERO));
        // Several items, several frames
        let both = hex("FF 06 24 01 02 23 01 02 FF 05 2C 03 01 01 01");
        assert_eq!(value_of(&both, LDAC), Some(OFF));
        assert_eq!(items(&both).unwrap().len(), 3);
        // Another item, a longer value, frames not QCY's
        assert_eq!(value_of(&hex("FF 03 09 01 02"), LDAC), None);
        assert_eq!(value_of(&hex("FF 05 23 03 01 01 01"), LDAC), None);
        assert_eq!(items(&hex("FE 03 23 01 01")), None);
        assert_eq!(items(&hex("FF 04 23 01 01")), None);
        assert_eq!(items(&hex("FF 03 23 02 01")), None);
        assert_eq!(items(&[]), None);
    }

    #[test]
    fn writes_only_after_reading_off() {
        // Off as 02: the LDAC read, the dual device read, the write, the
        // read back
        let mut f = Fake::new(vec![
            vec![data("FF 03 23 01 02")],
            vec![data("FF 03 24 01 01")],
            vec![],
            vec![data("FF 03 23 01 01")],
        ]);
        assert_eq!(switch_on(&mut f), Asked::Written(u32::from(OFF)));
        assert_eq!(f.sent[0], hex("FF 03 FE 01 23"));
        assert_eq!(f.writes(), [&hex("FF 03 23 01 01")]);
        // Off as 00 is kept for the way back; the earbuds restart
        let mut f = Fake::new(vec![vec![data("FF 03 23 01 00")], vec![], vec![Next::Gone]]);
        assert_eq!(switch_on(&mut f), Asked::Written(u32::from(OFF_ZERO)));
        // Already on: nothing written
        let mut f = Fake::new(vec![vec![data("FF 03 23 01 01")]]);
        assert_eq!(switch_on(&mut f), Asked::AlreadySet);
        assert!(f.writes().is_empty());
    }

    #[test]
    fn nothing_written_without_a_known_answer() {
        for answer in [
            // No answer, another item only, a value not known, not QCY's
            // format
            vec![],
            vec![data("FF 03 09 01 02")],
            vec![data("FF 03 23 01 05")],
            vec![data("AA BB 23 01 02")],
        ] {
            let mut f = Fake::new(vec![answer]);
            assert_eq!(switch_on(&mut f), Asked::Nothing);
            assert!(f.writes().is_empty());
        }
    }

    #[test]
    fn a_write_the_earbuds_did_not_take() {
        let mut f = Fake::new(vec![
            vec![data("FF 03 23 01 02")],
            vec![data("FF 03 24 01 02")],
            vec![],
            vec![data("FF 03 23 01 02")],
        ]);
        assert_eq!(switch_on(&mut f), Asked::Nothing);
        // Dual device connection is read, never written
        assert!(f.writes().iter().all(|w| w[2] == LDAC));
        assert!(f.sent.contains(&hex("FF 03 FE 01 24")));
    }

    #[test]
    fn set_back_writes_the_value_read_before() {
        let mut f = Fake::new(vec![vec![data("FF 03 23 01 01")], vec![], vec![data("FF 03 23 01 00")]]);
        assert!(restore(&mut f, OFF_ZERO));
        assert_eq!(f.writes(), [&hex("FF 03 23 01 00")]);
        // Off already, or no answer: nothing written
        for answer in [vec![data("FF 03 23 01 02")], vec![]] {
            let mut f = Fake::new(vec![answer]);
            assert!(!restore(&mut f, OFF));
            assert!(f.writes().is_empty());
        }
    }

    /// Manufacturer data with the classic address in a block, in the order
    /// given
    fn advert_data(block: usize, addr: [u8; 6]) -> Vec<u8> {
        let mut d = vec![0u8; 24];
        d[0] = 0x5D;
        d[1] = 0x45;
        for (&i, &b) in ADDRESS_BLOCKS[block].iter().zip(&addr) {
            d[i] = b;
        }
        d
    }

    fn ad_with(company: u16, data: &[u8]) -> Vec<u8> {
        let mut ad = hex("02 01 06");
        ad.push(data.len() as u8 + 3);
        ad.push(0xFF);
        ad.extend(company.to_le_bytes());
        ad.extend(data);
        ad
    }

    #[test]
    fn the_earbuds_by_the_classic_address_in_their_advert() {
        let addr = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        let mut reversed = addr;
        reversed.reverse();
        let r = LeScanResult { adv: ad_with(COMPANY, &advert_data(0, addr)), ..LeScanResult::default() };
        assert!(is_theirs(&r, addr));
        // The model id of the sample (MeloBuds N70)
        assert_eq!(qcy_data(&r).and_then(model_id), Some(23877));
        // The other byte order, in the scan response
        let r = LeScanResult { scan_rsp: ad_with(COMPANY, &advert_data(0, reversed)), ..LeScanResult::default() };
        assert!(is_theirs(&r, addr));
        // The other earbud's block
        assert!(names_classic(&advert_data(1, addr), addr));
        // Another address, another company, data too short
        let other = LeScanResult { adv: ad_with(COMPANY, &advert_data(0, [1, 2, 3, 4, 5, 6])), ..Default::default() };
        assert!(!is_theirs(&other, addr));
        let r = LeScanResult { adv: ad_with(0x004C, &advert_data(0, addr)), ..LeScanResult::default() };
        assert!(!is_theirs(&r, addr));
        assert!(!names_classic(&advert_data(0, addr)[..16], addr));
        // A truncated field is not read past
        assert_eq!(manufacturer_data(&hex("02 01 06 1A FF 1C 52 00"), COMPANY), None);
    }

    #[test]
    fn short_uuids_in_either_form() {
        assert_eq!(short_uuid(0xA001, &[0; 16]), Some(0xA001));
        let base: [u8; 16] = hex("00 00 A0 01 00 00 10 00 80 00 00 80 5F 9B 34 FB").try_into().unwrap();
        assert_eq!(short_uuid(0, &base), Some(0xA001));
        assert_eq!(short_uuid(0, &[0xDF; 16]), None);
    }

    #[test]
    fn characteristics_of_the_service() {
        let chr = |uuid16, value_handle: u16, properties| bt_host::LeGattChar {
            uuid16,
            uuid128: [0; 16],
            start_handle: value_handle - 1,
            value_handle,
            end_handle: value_handle,
            properties,
        };
        let service = |uuid16, chars| LeGattService {
            uuid16,
            uuid128: [0; 16],
            start_handle: 1,
            end_handle: 20,
            primary: true,
            included_by: 0,
            chars,
        };
        let s = [service(SERVICE, vec![chr(COMMAND, 3, 0x0C), chr(SETTINGS, 5, 0x12)])];
        assert_eq!(find_characteristics(&s), Some((3, 5, true)));
        let s = [service(SERVICE, vec![chr(COMMAND, 3, 0x04), chr(SETTINGS, 5, 0x12)])];
        assert_eq!(find_characteristics(&s), Some((3, 5, false)));
        // No way to write, no settings characteristic, the other variant
        let s = [service(SERVICE, vec![chr(COMMAND, 3, 0x02), chr(SETTINGS, 5, 0x12)])];
        assert_eq!(find_characteristics(&s), None);
        let s = [service(SERVICE, vec![chr(COMMAND, 3, 0x08)])];
        assert_eq!(find_characteristics(&s), None);
        let s = [service(OTHER_SERVICE, vec![chr(COMMAND, 3, 0x08), chr(SETTINGS, 5, 0x12)])];
        assert_eq!(find_characteristics(&s), None);
    }
}
