//! A control link over Bluetooth LE: earbuds whose maker's app speaks to
//! them through a GATT service of the maker's own, with one characteristic
//! that takes commands (written without response) and one that notifies the
//! answers. To the noise control session ([`super::control`]) such a link is
//! one more kind of place ([`super::Place::Gatt`]): it opens with an id like
//! an RFCOMM channel's, its notifications come in as the channel's data
//! (each a whole notification, where RFCOMM may split or merge), and it ends
//! with a closed event when the LE link goes.
//!
//! The LE link goes to the classic address of the device streamed to, as a
//! public address: the earbud that answers its maker's app uses it over LE
//! too. A maker whose headphones advertise their control service at an LE
//! address of their own finds that address first ([`GattPlace::at`]); its
//! protocol then checks that the headphones it reached are the ones streamed
//! to ([`GattPlace::classic`]) before it sends anything else. It is a link of
//! its own, without pairing, set up by the LE core
//! that LE Audio and hearing aids use, which serialises it with their
//! connections (one LE connection is set up at a time). It is not opened
//! while LE Audio holds a link to the same device, while an LE Audio device
//! is connected, or while a broadcast runs; and it is closed when the
//! session ends: the stream ended, the app exits or another app takes the
//! earbuds over. While the link is ours, the IPC GATT passthrough does not
//! offer the device ([`holds`]).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bt_host::{BtHost, LeAddr, LeDeviceId, LeGattService, RfcommCloseReason, RfcommError, RfcommEvent, RfcommSink};

/// A maker's GATT control service: its 16-bit UUID and those of its command
/// and answer characteristics. A device whose firmware gives them in a
/// 128-bit form of its own is matched by the 16-bit part, unless
/// [`GattPlace::uuids`] gives the whole UUIDs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GattPlace {
    pub service: u16,
    pub command: u16,
    pub answers: u16,
    /// The whole 128-bit UUIDs, for a service whose 16-bit parts tell
    /// nothing (they repeat, or are those of other services); None: matched
    /// by the 16-bit parts
    pub uuids: Option<&'static GattUuids>,
    /// How commands are written
    pub write: GattWrite,
    /// The LE address the headphones advertise the service at; None: the
    /// classic address, as a public address
    pub at: Option<LeAddr>,
    /// The classic address of the device streamed to, for a protocol that
    /// checks the LE link reaches it (with [`GattPlace::at`]); never logged
    pub classic: [u8; 6],
    /// A value of the maker's own (the model an advert names), for its
    /// protocol
    pub tag: u16,
}

/// A GATT control service's whole UUIDs (big endian)
#[derive(Debug, PartialEq, Eq)]
pub struct GattUuids {
    pub service: [u8; 16],
    pub command: [u8; 16],
    pub answers: [u8; 16],
    /// A second characteristic that notifies, whose values go to the
    /// protocol as the answers' do; subscribed to when the device has it
    pub events: Option<[u8; 16]>,
}

/// How commands are written to the command characteristic
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GattWrite {
    /// Without response; the characteristic must allow it
    Command,
    /// With response; the characteristic must allow it
    Request,
    /// With response when the characteristic allows it, else without
    Either,
}

impl GattPlace {
    /// A place by 16-bit UUIDs, at the classic address, written without
    /// response: the fields not given in a place of that kind
    pub const BASE: GattPlace = GattPlace {
        service: 0,
        command: 0,
        answers: 0,
        uuids: None,
        write: GattWrite::Command,
        at: None,
        classic: [0; 6],
        tag: 0,
    };
}

impl std::fmt::Debug for GattPlace {
    /// The service only: never the addresses
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.uuids {
            Some(u) => write!(f, "LE service {}", uuid_text(&u.service))?,
            None => write!(f, "LE service {:04X}", self.service)?,
        }
        if self.at.is_some() {
            write!(f, " at its advertised address")?;
        }
        Ok(())
    }
}

/// A 128-bit UUID as text, lowercase with dashes
fn uuid_text(u: &[u8; 16]) -> String {
    let hex: String = u.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// A maker's GATT control service at the LE address the earbuds advertise it
/// from ([`super::Place::GattAdvertised`]), looked for only when the place is
/// opened: a scan beside the stream that must not run again for every retry.
/// `find` looks for the advertisement that names the classic address and
/// returns the address it came from; None: not seen, nothing is opened.
#[derive(Clone, Copy)]
pub struct Advertised {
    pub place: GattPlace,
    pub find: fn(&BtHost, [u8; 6]) -> Option<LeAddr>,
}

impl std::fmt::Debug for Advertised {
    // No address: it goes to the log
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} at its advertised address", self.place)
    }
}

/// How long the LE link and its service discovery may take before the place
/// is given up
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// How often the link is looked at while no notification comes
const LINK_POLL: Duration = Duration::from_millis(500);
/// GATT links' ids: apart from RFCOMM channels' (counted from 1)
const FIRST_ID: u32 = 0x8000_0000;
/// BTstack's error when the LE core sets up another connection now
const ANOTHER_CONNECT: &str = "another LE connection is being set up";
/// BTstack's status for a write the ATT bearer cannot send yet, and how
/// often and how far apart it is tried again
const GATT_CLIENT_BUSY: u8 = 0x94;
const BUSY_TRIES: u32 = 10;
const BUSY_WAIT: Duration = Duration::from_millis(20);
/// Link checks in a row that find no link before it counts as gone: one
/// check can miss while the LE core is busy (`le_connected` is false when
/// the core does not answer in time), as for the IPC GATT passthrough
const LINK_MISSES: u32 = 3;

static NEXT_ID: AtomicU32 = AtomicU32::new(FIRST_ID);
static LINKS: Mutex<Vec<Link>> = Mutex::new(Vec::new());
/// Addresses whose LE link is being set up now, before it is in [`LINKS`]
static OPENING: Mutex<Vec<[u8; 6]>> = Mutex::new(Vec::new());

struct Link {
    id: u32,
    device: LeDeviceId,
    /// The classic address of the device streamed to
    addr: [u8; 6],
    /// The LE address the link went to (the classic one, or the one the
    /// headphones advertise)
    le_addr: [u8; 6],
    command: u16,
    /// Commands are written with response
    request: bool,
    /// Set when the link is closed by us: its thread then ends quietly
    closed: Arc<AtomicBool>,
}

fn links() -> std::sync::MutexGuard<'static, Vec<Link>> {
    LINKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn opening() -> std::sync::MutexGuard<'static, Vec<[u8; 6]>> {
    OPENING.lock().unwrap_or_else(|e| e.into_inner())
}

/// An address in [`OPENING`] while this lives
struct Opening([u8; 6]);

impl Opening {
    fn new(addr: [u8; 6]) -> Opening {
        opening().push(addr);
        Opening(addr)
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        let mut o = opening();
        if let Some(i) = o.iter().position(|a| *a == self.0) {
            o.remove(i);
        }
    }
}

/// Whether noise control holds an LE link to the device at `addr`, or sets
/// one up now. The IPC GATT passthrough leaves such a device out: the
/// earbuds' control service takes one client, and the link closes when
/// noise control ends.
pub fn holds(addr: [u8; 6]) -> bool {
    links().iter().any(|l| l.addr == addr || l.le_addr == addr) || opening().contains(&addr)
}

/// One receiver for the values of several: each comes on it as it arrives,
/// and it ends once all of them ended (the link went)
fn merged<const N: usize>(receivers: [Receiver<Vec<u8>>; N]) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    for r in receivers {
        let tx = tx.clone();
        let spawned = std::thread::Builder::new().name("earbuds-gatt-in".into()).spawn(move || {
            while let Ok(data) = r.recv() {
                if tx.send(data).is_err() {
                    break;
                }
            }
        });
        if let Err(e) = spawned {
            tracing::warn!("earbuds control: no thread for an LE notification ({e})");
        }
    }
    rx
}

/// One look at the link while no notification came: whether it is gone,
/// once [`LINK_MISSES`] looks in a row found it down (`connected` false)
fn link_gone(misses: &mut u32, connected: bool) -> bool {
    if connected {
        *misses = 0;
        return false;
    }
    *misses += 1;
    *misses >= LINK_MISSES
}

/// Whether `id` is a GATT link's (open or closed)
pub(super) fn is_gatt(id: u32) -> bool {
    id >= FIRST_ID
}

/// The 16-bit part of a UUID: the 16-bit form, or bytes 2-3 of the 128-bit
/// one (big endian)
fn short(uuid16: u16, uuid128: &[u8; 16]) -> u16 {
    if uuid16 != 0 { uuid16 } else { u16::from_be_bytes([uuid128[2], uuid128[3]]) }
}

/// The characteristics of a place found in a device's services
#[derive(Debug, PartialEq, Eq)]
struct Found {
    command: u16,
    /// Commands are written with response
    request: bool,
    answers: u16,
    /// [`GattUuids::events`], when the device has it
    events: Option<u16>,
}

const WRITE_WITHOUT_RESPONSE: u16 = 0x04;
const WRITE: u16 = 0x08;
const NOTIFY: u16 = 0x10;

/// The command and answer characteristics (and the events one): in the
/// maker's service, or else (16-bit UUIDs only) in a service that has both
fn find(services: &[LeGattService], place: &GattPlace) -> Option<Found> {
    let writes = |properties: u16| match place.write {
        GattWrite::Command => (properties & WRITE_WITHOUT_RESPONSE != 0).then_some(false),
        GattWrite::Request => (properties & WRITE != 0).then_some(true),
        GattWrite::Either if properties & WRITE != 0 => Some(true),
        GattWrite::Either => (properties & WRITE_WITHOUT_RESPONSE != 0).then_some(false),
    };
    if let Some(u) = place.uuids {
        let s = services.iter().find(|s| s.uuid128 == u.service)?;
        let notifying = |uuid: &[u8; 16]| {
            s.chars.iter().find(|c| c.uuid128 == *uuid && c.properties & NOTIFY != 0).map(|c| c.value_handle)
        };
        let mut chars = s.chars.iter().filter(|c| c.uuid128 == u.command);
        let (command, request) = chars.find_map(|c| Some((c.value_handle, writes(c.properties)?)))?;
        let answers = notifying(&u.answers)?;
        return Some(Found { command, request, answers, events: u.events.and_then(|e| notifying(&e)) });
    }
    let in_service = |s: &LeGattService| {
        let mut chars = s.chars.iter().filter(|c| short(c.uuid16, &c.uuid128) == place.command);
        let (command, request) = chars.find_map(|c| Some((c.value_handle, writes(c.properties)?)))?;
        let answers =
            s.chars.iter().find(|c| short(c.uuid16, &c.uuid128) == place.answers && c.properties & NOTIFY != 0)?;
        Some(Found { command, request, answers: answers.value_handle, events: None })
    };
    let (own, other): (Vec<_>, Vec<_>) = services.iter().partition(|s| short(s.uuid16, &s.uuid128) == place.service);
    own.into_iter().chain(other).find_map(in_service)
}

/// Why the LE link is not opened now, if another LE user has the radio or
/// the device: LE Audio linked to it, an LE Audio device connected, a
/// broadcast running
fn busy(host: &BtHost, addr: [u8; 6]) -> Option<&'static str> {
    let devices = host.le_devices();
    if devices.iter().any(|d| d.connected && d.addr.addr == addr) {
        Some("LE Audio holds an LE link to the earbuds")
    } else {
        busy_elsewhere(host)
    }
}

/// Why no LE link to earbuds is opened now, nor an LE scan run for one: an
/// LE Audio device connected, a broadcast running
pub(super) fn busy_elsewhere(host: &BtHost) -> Option<&'static str> {
    if host.le_devices().iter().any(|d| d.connected && d.has_ascs) {
        Some("an LE Audio device is connected")
    } else if host.le_broadcast_streaming() {
        Some("a broadcast runs")
    } else {
        None
    }
}

/// Opens the LE link to the device at `addr` and subscribes to `place`'s
/// answers; its notifications and its end go to `sink`. The link's id, or
/// why not: the place is given up (`ServiceNotFound`: no LE, no link within
/// [`CONNECT_TIMEOUT`], no such service) or tried again later (`Busy`:
/// another LE user, `NoAnswer`: the subscription failed). Runs on the
/// session's thread: blocks while the link is set up.
pub(super) fn open(
    host: &Arc<BtHost>,
    addr: [u8; 6],
    place: &GattPlace,
    sink: RfcommSink,
) -> Option<Result<u32, RfcommError>> {
    if !host.le_ready() && !host.asha_ready() {
        tracing::info!("earbuds control: Bluetooth LE is not running, the earbuds' LE control is not reached");
        return Some(Err(RfcommError::ServiceNotFound));
    }
    let le_addr = place.at.unwrap_or(LeAddr { addr, addr_type: LeAddr::PUBLIC });
    let why = busy(host, addr).or_else(|| if le_addr.addr == addr { None } else { busy(host, le_addr.addr) });
    if let Some(why) = why {
        tracing::info!("earbuds control: no LE link to the earbuds now ({why})");
        return Some(Err(RfcommError::Busy));
    }
    // Out of the IPC GATT passthrough from the start (holds)
    let _opening = Opening::new(addr);
    let _opening_le = (le_addr.addr != addr).then(|| Opening::new(le_addr.addr));
    let device = match host.le_connect_unsecured(le_addr, "", CONNECT_TIMEOUT) {
        Ok(d) => d,
        Err(e) if e == ANOTHER_CONNECT => {
            tracing::info!("earbuds control: no LE link to the earbuds now ({e})");
            return Some(Err(RfcommError::Busy));
        }
        Err(e) => {
            tracing::info!("earbuds control: no LE link to the earbuds ({e})");
            return Some(Err(RfcommError::ServiceNotFound));
        }
    };
    let Some(found) = find(&host.le_services(device), place) else {
        tracing::info!("earbuds control: no {place:?} over LE");
        host.le_disconnect(device);
        return Some(Err(RfcommError::ServiceNotFound));
    };
    let notifications = match host.le_watch(device, found.answers) {
        Ok(rx) => rx,
        Err(e) => {
            tracing::info!("earbuds control: the LE answers cannot be subscribed to (error {e:#04X})");
            host.le_disconnect(device);
            return Some(Err(RfcommError::NoAnswer));
        }
    };
    // The events characteristic's values come in with the answers
    let notifications = match found.events.map(|h| host.le_watch(device, h)) {
        None => notifications,
        Some(Ok(events)) => merged([notifications, events]),
        Some(Err(e)) => {
            tracing::info!("earbuds control: the LE events cannot be subscribed to (error {e:#04X}), answers only");
            notifications
        }
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).max(FIRST_ID);
    let closed = Arc::new(AtomicBool::new(false));
    links().push(Link {
        id,
        device,
        addr,
        le_addr: le_addr.addr,
        command: found.command,
        request: found.request,
        closed: closed.clone(),
    });
    let thread_host = host.clone();
    let mut sink = sink;
    let spawned = std::thread::Builder::new().name("earbuds-gatt".into()).spawn(move || {
        let host = thread_host;
        let mut misses = 0;
        // Closed by us: nothing more to do
        while !closed.load(Ordering::Acquire) {
            let gone = match notifications.recv_timeout(LINK_POLL) {
                Ok(data) => {
                    misses = 0;
                    // Nobody takes the data any more: the link goes
                    if !sink(id, RfcommEvent::Data(data)) {
                        disconnect(&host, id);
                        break;
                    }
                    false
                }
                Err(RecvTimeoutError::Timeout) => link_gone(&mut misses, host.le_connected(device)),
                // The stack ended the subscription: the link went
                Err(RecvTimeoutError::Disconnected) => true,
            };
            if gone {
                // Taken out here unless closed by us meanwhile
                let ours = {
                    let mut links = links();
                    links.iter().position(|l| l.id == id).map(|i| links.remove(i))
                };
                if ours.is_some() {
                    // The LE core may only have stopped answering while
                    // the link is up: closed, so that it does not outlive
                    // the session (nothing happens if it is down)
                    host.le_disconnect(device);
                    tracing::info!("earbuds control: the LE link to the earbuds went");
                    sink(id, RfcommEvent::Closed(RfcommCloseReason::Remote));
                }
                break;
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("earbuds control: no thread for the LE link ({e})");
        links().retain(|l| l.id != id);
        host.le_disconnect(device);
        return Some(Err(RfcommError::Busy));
    }
    Some(Ok(id))
}

/// Sends a frame to the command characteristic: false when the link is
/// gone. A frame the link cannot take (longer than its MTU allows) is
/// dropped, and the link stays.
pub(super) fn send(host: &BtHost, id: u32, frame: Vec<u8>) -> bool {
    let Some((device, command, request)) =
        links().iter().find(|l| l.id == id).map(|l| (l.device, l.command, l.request))
    else {
        return false;
    };
    let len = frame.len();
    if request {
        return match host.le_write(device, command, frame) {
            Ok(()) => true,
            Err(e) => {
                tracing::info!("earbuds control: a frame of {len} bytes not taken over LE (error {e:#04X})");
                host.le_connected(device)
            }
        };
    }
    let mut tries = 0;
    loop {
        match host.le_write_command(device, command, frame.clone()) {
            Ok(()) => return true,
            Err(bt_host::LE_NO_ANSWER) => return false,
            // The ATT bearer cannot send now: a moment later
            Err(GATT_CLIENT_BUSY) if tries < BUSY_TRIES => {
                tries += 1;
                std::thread::sleep(BUSY_WAIT);
            }
            Err(e) => {
                tracing::info!("earbuds control: a frame of {len} bytes not sent over LE (error {e:#04X})");
                return host.le_connected(device);
            }
        }
    }
}

/// Closes the link: ends its thread and the LE link
pub(super) fn disconnect(host: &BtHost, id: u32) {
    let link = {
        let mut links = links();
        let at = links.iter().position(|l| l.id == id);
        at.map(|i| links.remove(i))
    };
    if let Some(l) = link {
        l.closed.store(true, Ordering::Release);
        host.le_disconnect(l.device);
        tracing::info!("earbuds control: LE link closed");
    }
}

/// As [`open`], at the LE address the earbuds advertise the place from: not
/// opened (`ServiceNotFound`) when their advertisement is not seen
pub(super) fn open_advertised(
    host: &Arc<BtHost>,
    addr: [u8; 6],
    place: &Advertised,
    sink: RfcommSink,
) -> Option<Result<u32, RfcommError>> {
    if !host.le_ready() && !host.asha_ready() {
        tracing::info!("earbuds control: Bluetooth LE is not running, the earbuds' LE control is not reached");
        return Some(Err(RfcommError::ServiceNotFound));
    }
    if let Some(why) = busy(host, addr) {
        tracing::info!("earbuds control: no LE link to the earbuds now ({why})");
        return Some(Err(RfcommError::Busy));
    }
    let Some(at) = (place.find)(host, addr) else { return Some(Err(RfcommError::ServiceNotFound)) };
    open(host, addr, &GattPlace { at: Some(at), ..place.place }, sink)
}

#[cfg(test)]
mod tests {
    use bt_host::LeGattChar;

    use super::*;

    const TOZO: GattPlace = GattPlace { service: 0xB610, command: 0xB611, answers: 0xB612, ..GattPlace::BASE };

    /// Command and answers found, written without response
    fn plain(command: u16, answers: u16) -> Option<Found> {
        Some(Found { command, request: false, answers, events: None })
    }

    fn chr(uuid16: u16, uuid128: [u8; 16], value_handle: u16, properties: u16) -> LeGattChar {
        LeGattChar {
            uuid16,
            uuid128,
            start_handle: value_handle - 1,
            value_handle,
            end_handle: value_handle,
            properties,
        }
    }

    fn service(uuid16: u16, uuid128: [u8; 16], chars: Vec<LeGattChar>) -> LeGattService {
        LeGattService { uuid16, uuid128, start_handle: 1, end_handle: 30, primary: true, included_by: 0, chars }
    }

    /// A 128-bit UUID with this 16-bit part
    fn long(part: u16, base: [u8; 16]) -> [u8; 16] {
        let mut u = base;
        u[2..4].copy_from_slice(&part.to_be_bytes());
        u
    }

    #[test]
    fn the_command_and_answer_characteristics() {
        // As the NC9 Pro lists them: notify at 9, write without response at 12
        let s = [service(0xB610, [0; 16], vec![chr(0xB612, [0; 16], 9, 0x10), chr(0xB611, [0; 16], 12, 0x04)])];
        assert_eq!(find(&s, &TOZO), plain(12, 9));
        // In 128-bit form, on the Bluetooth base and on a base of the maker's
        let sig: [u8; 16] = [0, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0x80, 0x5F, 0x9B, 0x34, 0xFB];
        let own: [u8; 16] = [0x41, 0x57, 0, 0, 0xD1, 0x29, 0xAE, 0xB5, 0x85, 0x9B, 0xD5, 0x47, 0xE3, 0x0F, 0xFC, 0xB1];
        for base in [sig, own] {
            let s = [service(
                0,
                long(0xB610, base),
                vec![chr(0, long(0xB611, base), 3, 0x0C), chr(0, long(0xB612, base), 5, 0x12)],
            )];
            assert_eq!(find(&s, &TOZO), plain(3, 5));
        }
        // The maker's service first; another service with both too
        let s = [
            service(0x1800, [0; 16], vec![chr(0xB611, [0; 16], 3, 0x04), chr(0xB612, [0; 16], 5, 0x10)]),
            service(0xB610, [0; 16], vec![chr(0xB611, [0; 16], 7, 0x04), chr(0xB612, [0; 16], 9, 0x10)]),
        ];
        assert_eq!(find(&s, &TOZO), plain(7, 9));
        assert_eq!(find(&s[..1], &TOZO), plain(3, 5));
        // Not writable without response, not notifying, one missing, the
        // firmware update service's characteristics
        for chars in [
            vec![chr(0xB611, [0; 16], 3, 0x08), chr(0xB612, [0; 16], 5, 0x10)],
            vec![chr(0xB611, [0; 16], 3, 0x04), chr(0xB612, [0; 16], 5, 0x02)],
            vec![chr(0xB611, [0; 16], 3, 0x04)],
            vec![chr(0xB511, [0; 16], 3, 0x04), chr(0xB512, [0; 16], 5, 0x10)],
        ] {
            assert_eq!(find(&[service(0xB610, [0; 16], chars)], &TOZO), None);
        }
    }

    #[test]
    fn whole_uuids_write_kinds_and_events() {
        let u = |last: u8| {
            let mut x = [0x65u8; 16];
            x[15] = last;
            x
        };
        static UUIDS: GattUuids = GattUuids {
            service: [0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0],
            command: [0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 2],
            answers: [0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 1],
            events: Some([0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 0x65, 3]),
        };
        let place = |write| GattPlace { uuids: Some(&UUIDS), write, ..GattPlace::BASE };
        let services = |command_properties, events| {
            let mut chars = vec![chr(0, u(1), 3, 0x10), chr(0, u(2), 5, command_properties)];
            if events {
                chars.push(chr(0, u(3), 7, 0x10));
            }
            // Another service whose 16-bit parts are the same: never taken
            vec![service(0, u(9), vec![chr(0, u(1), 13, 0x10), chr(0, u(2), 15, 0x0C)]), service(0, u(0), chars)]
        };
        let found = |command, request, events| Some(Found { command, request, answers: 3, events });
        assert_eq!(find(&services(0x08, true), &place(GattWrite::Request)), found(5, true, Some(7)));
        assert_eq!(find(&services(0x08, false), &place(GattWrite::Request)), found(5, true, None));
        assert_eq!(find(&services(0x04, false), &place(GattWrite::Request)), None);
        assert_eq!(find(&services(0x04, false), &place(GattWrite::Either)), found(5, false, None));
        assert_eq!(find(&services(0x0C, false), &place(GattWrite::Either)), found(5, true, None));
        assert_eq!(find(&services(0x08, false), &place(GattWrite::Command)), None);
        // Only the other service: not the place
        assert_eq!(find(&services(0x08, true)[..1], &place(GattWrite::Either)), None);
        // The service text, never an address
        let at = GattPlace {
            at: Some(LeAddr { addr: [0x41, 2, 3, 4, 5, 6], addr_type: LeAddr::RANDOM }),
            classic: [0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
            ..place(GattWrite::Either)
        };
        let text = format!("{at:?}");
        assert_eq!(text, "LE service 65656565-6565-6565-6565-656565656500 at its advertised address");
        assert!(!text.contains("41") && !text.contains("11"));
    }

    #[test]
    fn a_link_at_an_advertised_address_holds_both() {
        let classic = [0x94, 0x4B, 0xF8, 0xEE, 0xEE, 0x11];
        let le = [0x41, 0x4B, 0xF8, 0xEE, 0xEE, 0x12];
        let id = u32::MAX - 11;
        links().push(Link {
            id,
            device: LeDeviceId(0xEE02),
            addr: classic,
            le_addr: le,
            command: 3,
            request: true,
            closed: Arc::default(),
        });
        assert!(holds(classic) && holds(le));
        links().retain(|l| l.id != id);
        assert!(!holds(classic) && !holds(le));
    }

    #[test]
    fn the_link_is_gone_only_after_misses_in_a_row() {
        let mut misses = 0;
        // One look the LE core did not answer in time: not gone
        for _ in 1..LINK_MISSES {
            assert!(!link_gone(&mut misses, false));
        }
        // Up again: counted from the start
        assert!(!link_gone(&mut misses, true));
        for _ in 1..LINK_MISSES {
            assert!(!link_gone(&mut misses, false));
        }
        assert!(link_gone(&mut misses, false));
    }

    #[test]
    fn links_being_set_up_and_open_are_held() {
        let addr = [0x94, 0x4B, 0xF8, 0xEE, 0xEE, 0x01];
        let other = [0x94, 0x4B, 0xF8, 0xEE, 0xEE, 0x02];
        assert!(!holds(addr));
        let opening = Opening::new(addr);
        assert!(holds(addr) && !holds(other));
        // Open: held by its link once it is listed
        let id = u32::MAX - 7;
        links().push(Link {
            id,
            device: LeDeviceId(0xEE01),
            addr,
            le_addr: addr,
            command: 3,
            request: false,
            closed: Arc::default(),
        });
        drop(opening);
        assert!(holds(addr) && !holds(other));
        links().retain(|l| l.id != id);
        assert!(!holds(addr));
    }

    #[test]
    fn ids_apart_from_rfcomm_channels() {
        assert!(!is_gatt(1) && !is_gatt(0x7FFF_FFFF));
        assert!(is_gatt(FIRST_ID) && is_gatt(u32::MAX));
        assert_eq!(format!("{:?}", super::super::Place::Gatt(TOZO)), "Gatt(LE service B610)");
    }
}
