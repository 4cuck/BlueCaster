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
//! too. It is a link of its own, without pairing, set up by the LE core
//! that LE Audio and hearing aids use, which serialises it with their
//! connections (one LE connection is set up at a time). It is not opened
//! while LE Audio holds a link to the same device, while an LE Audio device
//! is connected, or while a broadcast runs; and it is closed when the
//! session ends: the stream ended, the app exits or another app takes the
//! earbuds over. While the link is ours, the IPC GATT passthrough does not
//! offer the device ([`holds`]).
//!
//! Some earbuds answer their maker's app at an LE address of their own,
//! which their advertisement ties to the classic one ([`Advertised`]): the
//! maker's module finds that address, and the link goes there instead.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bt_host::{BtHost, LeAddr, LeDeviceId, LeGattService, RfcommCloseReason, RfcommError, RfcommEvent, RfcommSink};

/// A maker's GATT control service: its 16-bit UUID and those of its command
/// and answer characteristics. A device whose firmware gives them in a
/// 128-bit form of its own is matched by the 16-bit part.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GattPlace {
    pub service: u16,
    pub command: u16,
    pub answers: u16,
}

impl std::fmt::Debug for GattPlace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LE service {:04X}", self.service)
    }
}

/// A maker's GATT control service at the LE address the earbuds advertise
/// it from ([`super::Place::GattAdvertised`]). `find` looks for the
/// advertisement that names the classic address and returns the address it
/// came from; None: not seen, nothing is opened. The command
/// characteristic may also take writes with response: those are used when
/// it does not take writes without.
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
    /// The classic address the link went to
    addr: [u8; 6],
    /// The LE address it went to: the classic one, or the advertised one
    le: [u8; 6],
    command: u16,
    /// Commands go as writes with response
    with_response: bool,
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
    links().iter().any(|l| l.addr == addr || l.le == addr) || opening().contains(&addr)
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

/// The value handles of the command and answer characteristics: in the
/// maker's service, or else in a service that has both
#[cfg(test)]
fn find(services: &[LeGattService], place: &GattPlace) -> Option<(u16, u16)> {
    find_with(services, place, false).map(|(command, answers, _)| (command, answers))
}

/// As [`find`]; with `writes`, the command characteristic is written with
/// response when it takes that, as the maker's app does, else without. The
/// last value: whether commands go with response.
fn find_with(services: &[LeGattService], place: &GattPlace, writes: bool) -> Option<(u16, u16, bool)> {
    const WRITE_WITHOUT_RESPONSE: u16 = 0x04;
    const WRITE: u16 = 0x08;
    const NOTIFY: u16 = 0x10;
    let in_service = |s: &LeGattService| {
        let chr = |uuid, property| {
            s.chars.iter().find(|c| short(c.uuid16, &c.uuid128) == uuid && c.properties & property != 0)
        };
        let answers = chr(place.answers, NOTIFY)?.value_handle;
        if writes && let Some(c) = chr(place.command, WRITE) {
            return Some((c.value_handle, answers, true));
        }
        Some((chr(place.command, WRITE_WITHOUT_RESPONSE)?.value_handle, answers, false))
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
    } else if devices.iter().any(|d| d.connected && d.has_ascs) {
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
    if let Some(why) = busy(host, addr) {
        tracing::info!("earbuds control: no LE link to the earbuds now ({why})");
        return Some(Err(RfcommError::Busy));
    }
    open_at(host, addr, LeAddr { addr, addr_type: LeAddr::PUBLIC }, place, false, sink)
}

/// As [`open`], at the LE address the earbuds advertise `place` from: not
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
    if let Some(why) = busy(host, at.addr) {
        tracing::info!("earbuds control: no LE link to the earbuds now ({why})");
        return Some(Err(RfcommError::Busy));
    }
    open_at(host, addr, at, &place.place, true, sink)
}

/// Opens the LE link at `at` for the device whose classic address is `addr`
/// ([`open`]); `writes`: commands may go with response ([`find_with`])
fn open_at(
    host: &Arc<BtHost>,
    addr: [u8; 6],
    at: LeAddr,
    place: &GattPlace,
    writes: bool,
    sink: RfcommSink,
) -> Option<Result<u32, RfcommError>> {
    // Out of the IPC GATT passthrough from the start (holds)
    let _opening = Opening::new(addr);
    let _opening_le = (at.addr != addr).then(|| Opening::new(at.addr));
    let device = match host.le_connect_unsecured(at, "", CONNECT_TIMEOUT) {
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
    let Some((command, answers, with_response)) = find_with(&host.le_services(device), place, writes) else {
        tracing::info!("earbuds control: no {place:?} over LE");
        host.le_disconnect(device);
        return Some(Err(RfcommError::ServiceNotFound));
    };
    let notifications = match host.le_watch(device, answers) {
        Ok(rx) => rx,
        Err(e) => {
            tracing::info!("earbuds control: the LE answers cannot be subscribed to (error {e:#04X})");
            host.le_disconnect(device);
            return Some(Err(RfcommError::NoAnswer));
        }
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).max(FIRST_ID);
    let closed = Arc::new(AtomicBool::new(false));
    links().push(Link { id, device, addr, le: at.addr, command, with_response, closed: closed.clone() });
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
    let Some((device, command, with_response)) =
        links().iter().find(|l| l.id == id).map(|l| (l.device, l.command, l.with_response))
    else {
        return false;
    };
    let len = frame.len();
    let mut tries = 0;
    loop {
        let sent = if with_response {
            host.le_write(device, command, frame.clone())
        } else {
            host.le_write_command(device, command, frame.clone())
        };
        match sent {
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

#[cfg(test)]
mod tests {
    use bt_host::LeGattChar;

    use super::*;

    const TOZO: GattPlace = GattPlace { service: 0xB610, command: 0xB611, answers: 0xB612 };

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
        assert_eq!(find(&s, &TOZO), Some((12, 9)));
        // In 128-bit form, on the Bluetooth base and on a base of the maker's
        let sig: [u8; 16] = [0, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0x80, 0x5F, 0x9B, 0x34, 0xFB];
        let own: [u8; 16] = [0x41, 0x57, 0, 0, 0xD1, 0x29, 0xAE, 0xB5, 0x85, 0x9B, 0xD5, 0x47, 0xE3, 0x0F, 0xFC, 0xB1];
        for base in [sig, own] {
            let s = [service(
                0,
                long(0xB610, base),
                vec![chr(0, long(0xB611, base), 3, 0x0C), chr(0, long(0xB612, base), 5, 0x12)],
            )];
            assert_eq!(find(&s, &TOZO), Some((3, 5)));
        }
        // The maker's service first; another service with both too
        let s = [
            service(0x1800, [0; 16], vec![chr(0xB611, [0; 16], 3, 0x04), chr(0xB612, [0; 16], 5, 0x10)]),
            service(0xB610, [0; 16], vec![chr(0xB611, [0; 16], 7, 0x04), chr(0xB612, [0; 16], 9, 0x10)]),
        ];
        assert_eq!(find(&s, &TOZO), Some((7, 9)));
        assert_eq!(find(&s[..1], &TOZO), Some((3, 5)));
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
            le: addr,
            command: 3,
            with_response: false,
            closed: Arc::default(),
        });
        drop(opening);
        assert!(holds(addr) && !holds(other));
        links().retain(|l| l.id != id);
        assert!(!holds(addr));
        // A link at an advertised LE address: held by either address
        let classic = [0x94, 0x4B, 0xF8, 0xEE, 0xEE, 0x03];
        let le = [0x94, 0x4B, 0xF8, 0xEE, 0xEE, 0x04];
        let id = u32::MAX - 8;
        links().push(Link {
            id,
            device: LeDeviceId(0xEE02),
            addr: classic,
            le,
            command: 3,
            with_response: true,
            closed: Arc::default(),
        });
        assert!(holds(classic) && holds(le) && !holds(other));
        links().retain(|l| l.id != id);
        assert!(!holds(classic) && !holds(le));
    }

    #[test]
    fn an_advertised_place_may_take_writes_with_response() {
        const QCY: GattPlace = GattPlace { service: 0xA001, command: 0x1001, answers: 0x1002 };
        // Write with response where the command takes it, as the maker's
        // app does; without, where it takes only that
        let s = [service(0xA001, [0; 16], vec![chr(0x1001, [0; 16], 3, 0x0C), chr(0x1002, [0; 16], 5, 0x12)])];
        assert_eq!(find_with(&s, &QCY, true), Some((3, 5, true)));
        assert_eq!(find_with(&s, &QCY, false), Some((3, 5, false)));
        let s = [service(0xA001, [0; 16], vec![chr(0x1001, [0; 16], 3, 0x04), chr(0x1002, [0; 16], 5, 0x12)])];
        assert_eq!(find_with(&s, &QCY, true), Some((3, 5, false)));
        // Write with response only: not for a place that does not ask for it
        let s = [service(0xA001, [0; 16], vec![chr(0x1001, [0; 16], 3, 0x08), chr(0x1002, [0; 16], 5, 0x12)])];
        assert_eq!(find_with(&s, &QCY, true), Some((3, 5, true)));
        assert_eq!(find(&s, &QCY), None);
        // Not writable at all, answers that do not notify
        let s = [service(0xA001, [0; 16], vec![chr(0x1001, [0; 16], 3, 0x02), chr(0x1002, [0; 16], 5, 0x12)])];
        assert_eq!(find_with(&s, &QCY, true), None);
        let s = [service(0xA001, [0; 16], vec![chr(0x1001, [0; 16], 3, 0x08), chr(0x1002, [0; 16], 5, 0x02)])];
        assert_eq!(find_with(&s, &QCY, true), None);
    }

    #[test]
    fn ids_apart_from_rfcomm_channels() {
        assert!(!is_gatt(1) && !is_gatt(0x7FFF_FFFF));
        assert!(is_gatt(FIRST_ID) && is_gatt(u32::MAX));
        assert_eq!(format!("{:?}", super::super::Place::Gatt(TOZO)), "Gatt(LE service B610)");
    }
}
