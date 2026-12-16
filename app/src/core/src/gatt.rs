//! GATT passthrough for IPC clients (gatt.devices / open / read / write /
//! subscribe / close): sessions one connection opened on the vendor
//! services of the LE devices the core is connected to (a vendor control
//! app's service: GAIA, a maker's own). What RFCOMM passthrough
//! (rfcomm.rs) is for a Classic device. A session's notifications and its
//! end go to that connection only.
//!
//! The requests of one connection run in order on one worker thread (the
//! LE calls wait for the device's answer); their answers and the
//! notifications take the same queue to the connection's writer.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use bt_host::{BtHost, LeDeviceId, LeGattChar, LeGattService};
use ipc::{
    ErrorInfo, Event, GattCharacteristic, GattClosed, GattDevice, GattNotification, GattOpened, GattServiceInfo,
    GattValue, Method, Msg, ServerMessage,
};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::state::{CoreState, bad_request, err};

/// Notifications waiting for the connection's writer: past this (a client
/// that stopped reading the pipe) the session that receives more ends with
/// reason "overflow"
const MAX_PENDING_BYTES: usize = 1 << 20;

/// The largest value gatt.write takes (ATT's limit for an attribute value)
const MAX_WRITE_BYTES: usize = 512;

/// How often a session looks whether its device is still connected
const LINK_CHECK: Duration = Duration::from_millis(500);

/// Link checks in a row that find no link before the session ends: one
/// check can miss while the LE core is busy (le_connected is false when the
/// core does not answer in time)
const LINK_MISSES: u32 = 3;

/// ATT_PROPERTY_* of a characteristic declaration
const PROPERTIES: [(u16, &str); 5] =
    [(0x02, "read"), (0x04, "write_without_response"), (0x08, "write"), (0x10, "notify"), (0x20, "indicate")];

/// The Bluetooth base UUID after its 32-bit part
const BASE_UUID_TAIL: [u8; 12] = [0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB];

/// The first 16-bit UUID of the member services (the vendors' own, as
/// Fast Pair's 0xFE2C); those below are the Bluetooth SIG's
const FIRST_MEMBER_UUID: u16 = 0xFD00;

/// Member services BlueCaster uses itself: not passed through either
const OWN_MEMBER_SERVICES: [u16; 1] = [bt_host::ASHA_SERVICE];

/// How often a notification thread looks whether its session ended
const NOTIFY_CHECK: Duration = Duration::from_millis(500);

static NEXT_SESSION: AtomicU32 = AtomicU32::new(1);

/// Who has which vendor service of which device: the core's own users
/// ([`claim`]) and the IPC sessions, so the two never share one
#[derive(Default)]
struct Registry {
    claimed: Vec<(LeDeviceId, [u8; 16])>,
    opened: HashMap<u32, (LeDeviceId, [u8; 16])>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);

fn registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let mut g = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Registry::default))
}

/// The core uses a vendor service of a device (Developer > Tools > GAIA)
/// while this lives: gatt.open refuses the service meanwhile
pub struct Claim {
    device: LeDeviceId,
    service: [u8; 16],
}

impl Drop for Claim {
    fn drop(&mut self) {
        let key = (self.device, self.service);
        registry(|r| {
            if let Some(i) = r.claimed.iter().position(|c| *c == key) {
                r.claimed.remove(i);
            }
        });
    }
}

/// Claims `service` of `device` for the core; None while an IPC session
/// has it open
pub fn claim(device: LeDeviceId, service: [u8; 16]) -> Option<Claim> {
    registry(|r| {
        if r.opened.values().any(|o| *o == (device, service)) {
            return None;
        }
        r.claimed.push((device, service));
        Some(Claim { device, service })
    })
}

/// A message for the connection's writer; [`Sessions::written`] once out
pub struct Queued {
    pub msg: ServerMessage,
    /// Notification bytes it counts against [`MAX_PENDING_BYTES`]
    bytes: usize,
}

type Job = Box<dyn FnOnce() + Send>;

/// The gatt part of one connection
pub struct Sessions {
    shared: Arc<Shared>,
    /// To the worker thread; dropping it ends the thread
    jobs: std::sync::mpsc::Sender<Job>,
}

struct Shared {
    state: Arc<CoreState>,
    client: String,
    out: mpsc::UnboundedSender<Queued>,
    inner: Mutex<Inner>,
    /// Bytes of gatt_notification queued, not written yet
    pending: AtomicUsize,
}

#[derive(Default)]
struct Inner {
    sessions: HashMap<u32, Session>,
    /// The connection has ended: nothing goes out any more
    ended: bool,
}

struct Session {
    id: u32,
    device: LeDeviceId,
    host: Weak<BtHost>,
    /// The service's characteristics with their UUIDs as the client sees
    /// them
    chars: Vec<(String, LeGattChar)>,
    /// Characteristics whose notifications are on
    subscribed: HashSet<u16>,
    /// Cleared when the session ends: its threads stop
    alive: Arc<AtomicBool>,
    service: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        let id = self.id;
        registry(|r| r.opened.remove(&id));
    }
}

impl Sessions {
    pub fn new(state: Arc<CoreState>, client: String, out: mpsc::UnboundedSender<Queued>) -> Sessions {
        let shared = Arc::new(Shared { state, client, out, inner: Mutex::default(), pending: AtomicUsize::new(0) });
        let (jobs, rx) = std::sync::mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("ipc-gatt".into())
            .spawn(move || {
                for job in rx {
                    job();
                }
            })
            .ok();
        Sessions { shared, jobs }
    }

    /// The writer sent `q`
    pub fn written(&self, q: &Queued) {
        self.shared.pending.fetch_sub(q.bytes, Ordering::AcqRel);
    }

    /// Takes a gatt request (false: not one); its answer follows on the
    /// queue, after those of the requests before it
    pub fn request(&self, id: u64, call: &Method) -> bool {
        let started = Instant::now();
        let shared = self.shared.clone();
        let job: Job = match call.clone() {
            Method::GattDevices => Box::new(move || {
                let r = shared.devices().and_then(|d| to_value(&d));
                shared.answer(id, "gatt.devices", started, r);
            }),
            Method::GattOpen { address, service } => Box::new(move || {
                let r = Shared::open(&shared, &address, &service).and_then(|o| to_value(&o));
                shared.answer(id, "gatt.open", started, r);
            }),
            Method::GattRead { session_id, characteristic } => Box::new(move || {
                let r = shared
                    .target(session_id, &characteristic)
                    .and_then(|(host, device, chr)| host.le_read(device, chr.value_handle).map_err(att_error))
                    .and_then(|v| to_value(&GattValue { data: BASE64.encode(v) }));
                shared.answer(id, "gatt.read", started, r);
            }),
            Method::GattWrite { session_id, characteristic, data, without_response } => Box::new(move || {
                const METHOD: &str = "gatt.write";
                let r = match BASE64.decode(&data) {
                    Err(e) => Err(bad_request("gatt.bad_request", METHOD, format!("data: {e}"))),
                    Ok(v) if v.len() > MAX_WRITE_BYTES => Err(bad_request(
                        "gatt.bad_request",
                        METHOD,
                        format!("{} bytes, over {MAX_WRITE_BYTES}", v.len()),
                    )),
                    Ok(v) => shared.target(session_id, &characteristic).and_then(|(host, device, chr)| {
                        let r = if without_response {
                            host.le_write_command(device, chr.value_handle, v)
                        } else {
                            host.le_write(device, chr.value_handle, v)
                        };
                        r.map(|()| Value::Null).map_err(att_error)
                    }),
                };
                shared.answer(id, METHOD, started, r);
            }),
            Method::GattSubscribe { session_id, characteristic } => Box::new(move || {
                let r = Shared::subscribe(&shared, session_id, &characteristic).map(|()| Value::Null);
                shared.answer(id, "gatt.subscribe", started, r);
            }),
            Method::GattClose { session_id } => Box::new(move || {
                let r = match shared.end(session_id) {
                    Some(s) => {
                        tracing::info!(
                            "IPC: {} gatt.close of {}: session #{session_id} closed",
                            shared.client,
                            s.service
                        );
                        Ok(Value::Null)
                    }
                    None => Err(no_session()),
                };
                shared.answer(id, "gatt.close", started, r);
            }),
            _ => return false,
        };
        if self.jobs.send(job).is_err() {
            self.shared.answer(id, "gatt", started, Err(err("gatt.timeout", "ipc.error.gatt_timeout")));
        }
        true
    }
}

impl Drop for Sessions {
    /// The connection ended: its sessions end (their notifications stay on
    /// in the device; nothing is passed on any more)
    fn drop(&mut self) {
        let ended: Vec<Session> = {
            let mut g = self.shared.lock();
            g.ended = true;
            g.sessions.drain().map(|(_, s)| s).collect()
        };
        if !ended.is_empty() {
            tracing::info!("IPC: {} disconnected, closing its GATT sessions", self.shared.client);
        }
        for s in ended {
            s.alive.store(false, Ordering::Release);
        }
    }
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn host(&self) -> Result<Arc<BtHost>, ErrorInfo> {
        self.state.service.host().ok_or_else(not_connected)
    }

    fn devices(&self) -> Result<Vec<GattDevice>, ErrorInfo> {
        let Some(host) = self.state.service.host() else { return Ok(Vec::new()) };
        Ok(host
            .le_devices()
            .into_iter()
            .filter(|d| offered(d.connected, d.addr.addr, held_by_noise_control))
            .map(|d| GattDevice {
                address: bt_host::addr_str(&d.addr.addr),
                name: d.name.clone(),
                services: host
                    .le_services(d.id)
                    .iter()
                    .filter(|s| s.primary && !reserved(&service_uuid(s)))
                    .map(|s| GattServiceInfo { uuid: uuid_text(&service_uuid(s)), characteristics: characteristics(s) })
                    .collect(),
            })
            .collect())
    }

    fn open(shared: &Arc<Shared>, address: &str, service: &str) -> Result<GattOpened, ErrorInfo> {
        const METHOD: &str = "gatt.open";
        let addr = bt_host::parse_addr(address)
            .ok_or_else(|| bad_request("gatt.bad_request", METHOD, format!("address \"{address}\"")))?;
        let uuid = bt_host::parse_uuid(service)
            .ok_or_else(|| bad_request("gatt.bad_request", METHOD, format!("service \"{service}\"")))?;
        let service = uuid_text(&uuid);
        let refused = |e: ErrorInfo| {
            tracing::info!("IPC: {} gatt.open of {service}: refused: {}", shared.client, e.code);
            e
        };
        if reserved(&uuid) {
            return Err(refused(err("gatt.service_reserved", "ipc.error.gatt_service_reserved")));
        }
        let host = shared.host().map_err(refused)?;
        let device = host
            .le_devices()
            .into_iter()
            .find(|d| d.addr.addr == addr && offered(d.connected, d.addr.addr, held_by_noise_control))
            .map(|d| d.id)
            .ok_or_else(|| refused(not_connected()))?;
        let services = host.le_services(device);
        let found = services
            .iter()
            .find(|s| service_uuid(s) == uuid)
            .ok_or_else(|| refused(err("gatt.service_not_found", "ipc.error.gatt_service_not_found")))?;
        let chars: Vec<(String, LeGattChar)> =
            found.chars.iter().map(|c| (uuid_text(&char_uuid(c)), c.clone())).collect();
        let session_id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        let alive = Arc::new(AtomicBool::new(true));
        let opened = GattOpened { session_id, characteristics: characteristics(found) };
        let free = registry(|r| {
            if r.claimed.contains(&(device, uuid)) {
                return false;
            }
            r.opened.insert(session_id, (device, uuid));
            true
        });
        if !free {
            // BlueCaster's own tool talks to the service now
            return Err(refused(err("gatt.service_reserved", "ipc.error.gatt_service_reserved")));
        }
        {
            let mut g = shared.lock();
            if g.ended {
                registry(|r| r.opened.remove(&session_id));
                return Err(no_session());
            }
            g.sessions.insert(
                session_id,
                Session {
                    id: session_id,
                    device,
                    host: Arc::downgrade(&host),
                    chars,
                    subscribed: HashSet::new(),
                    alive: alive.clone(),
                    service: service.clone(),
                },
            );
        }
        tracing::info!("IPC: {} gatt.open of {service}: session #{session_id}", shared.client);
        Shared::watch_link(shared, session_id, Arc::downgrade(&host), device, alive);
        Ok(opened)
    }

    /// The stack, device and characteristic of a session of this connection
    fn target(
        &self,
        session_id: u32,
        characteristic: &str,
    ) -> Result<(Arc<BtHost>, LeDeviceId, LeGattChar), ErrorInfo> {
        let g = self.lock();
        let s = g.sessions.get(&session_id).ok_or_else(no_session)?;
        let host = s.host.upgrade().ok_or_else(no_session)?;
        let chr = find_char(&s.chars, characteristic)?;
        Ok((host, s.device, chr))
    }

    fn subscribe(shared: &Arc<Shared>, session_id: u32, characteristic: &str) -> Result<(), ErrorInfo> {
        let (host, device, chr) = shared.target(session_id, characteristic)?;
        let alive = {
            let g = shared.lock();
            let s = g.sessions.get(&session_id).ok_or_else(no_session)?;
            if s.subscribed.contains(&chr.value_handle) {
                return Ok(());
            }
            s.alive.clone()
        };
        let rx = host.le_watch_any(device, chr.value_handle).map_err(att_error)?;
        let uuid = {
            let mut g = shared.lock();
            let s = g.sessions.get_mut(&session_id).ok_or_else(no_session)?;
            s.subscribed.insert(chr.value_handle);
            uuid_text(&char_uuid(&chr))
        };
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("ipc-gatt-notify".into())
            .spawn(move || {
                // Ends when the link goes (the stack drops the sender) or
                // the session ends; dropping the receiver ends the stack's
                // watch
                while alive.load(Ordering::Acquire) {
                    match rx.recv_timeout(NOTIFY_CHECK) {
                        Ok(value) if alive.load(Ordering::Acquire) => shared.notify(session_id, &uuid, &value),
                        Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
            })
            .ok();
        Ok(())
    }

    fn notify(&self, session_id: u32, characteristic: &str, value: &[u8]) {
        let data = BASE64.encode(value);
        let bytes = data.len();
        let g = self.lock();
        if g.ended || !g.sessions.contains_key(&session_id) {
            return;
        }
        if self.pending.load(Ordering::Acquire) + bytes > MAX_PENDING_BYTES {
            drop(g);
            tracing::warn!("IPC: GATT session #{session_id}: its client does not read its notifications, closing it");
            self.close(session_id, "overflow");
            return;
        }
        self.pending.fetch_add(bytes, Ordering::AcqRel);
        let event =
            Event::GattNotification(GattNotification { session_id, characteristic: characteristic.to_owned(), data });
        let _ = self
            .out
            .send(Queued { msg: ServerMessage::Event { rev: self.state.rev(), event: Box::new(event) }, bytes });
    }

    /// Takes a session out and stops its threads
    fn end(&self, session_id: u32) -> Option<Session> {
        let s = self.lock().sessions.remove(&session_id)?;
        s.alive.store(false, Ordering::Release);
        Some(s)
    }

    /// Ends a session and tells its connection (gatt_closed)
    fn close(&self, session_id: u32, reason: &str) {
        let Some(s) = self.end(session_id) else { return };
        tracing::info!("IPC: {}: GATT session #{session_id} of {} closed ({reason})", self.client, s.service);
        if self.lock().ended {
            return;
        }
        let event = Event::GattClosed(GattClosed { session_id, reason: reason.into() });
        let _ = self
            .out
            .send(Queued { msg: ServerMessage::Event { rev: self.state.rev(), event: Box::new(event) }, bytes: 0 });
    }

    /// Ends the session once its device's link goes, or the stack it was
    /// opened on stops
    fn watch_link(
        shared: &Arc<Shared>,
        session_id: u32,
        host: Weak<BtHost>,
        device: LeDeviceId,
        alive: Arc<AtomicBool>,
    ) {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("ipc-gatt-link".into())
            .spawn(move || {
                let mut misses = 0;
                loop {
                    std::thread::sleep(LINK_CHECK);
                    if !alive.load(Ordering::Acquire) {
                        return;
                    }
                    let current = shared.state.service.host();
                    let Some(h) = host.upgrade().filter(|h| current.as_ref().is_some_and(|c| Arc::ptr_eq(c, h))) else {
                        return shared.close(session_id, "stopped");
                    };
                    if h.le_connected(device) {
                        misses = 0;
                        continue;
                    }
                    misses += 1;
                    if misses >= LINK_MISSES {
                        return shared.close(session_id, "disconnected");
                    }
                }
            })
            .ok();
    }

    fn answer(&self, id: u64, method: &str, started: Instant, r: Result<Value, ErrorInfo>) {
        let ms = started.elapsed().as_millis();
        let msg = match r {
            Ok(v) => {
                tracing::debug!("IPC: {} #{id} {method} ok in {ms} ms", self.client);
                ServerMessage::Response { id, result: Some(v), error: None }
            }
            Err(e) => {
                tracing::info!("IPC: {} #{id} {method} failed in {ms} ms: {} ({})", self.client, e.code, e.message.key);
                ServerMessage::Response { id, result: None, error: Some(e) }
            }
        };
        let _ = self.out.send(Queued { msg, bytes: 0 });
    }
}

/// Whether gatt.devices lists, and gatt.open opens, the LE device at `addr`:
/// connected, and not on a link BlueCaster's noise control holds (`held`).
/// That link's control service takes one client, and the link closes when
/// noise control ends: to IPC clients the device is not there meanwhile.
fn offered(connected: bool, addr: [u8; 6], held: impl Fn([u8; 6]) -> bool) -> bool {
    connected && !held(addr)
}

fn held_by_noise_control(addr: [u8; 6]) -> bool {
    bluecaster_core::vendor::gatt::holds(addr)
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, ErrorInfo> {
    Ok(serde_json::to_value(v).unwrap_or(Value::Null))
}

fn find_char(chars: &[(String, LeGattChar)], characteristic: &str) -> Result<LeGattChar, ErrorInfo> {
    let wanted = bt_host::parse_uuid(characteristic).map(|u| uuid_text(&u));
    chars
        .iter()
        .find(|(uuid, _)| Some(uuid) == wanted.as_ref())
        .map(|(_, c)| c.clone())
        .ok_or_else(|| err("gatt.no_characteristic", "ipc.error.gatt_no_characteristic"))
}

/// A 16-bit UUID on the Bluetooth base UUID
fn base_uuid(uuid16: u16) -> [u8; 16] {
    let mut u = [0u8; 16];
    u[2..4].copy_from_slice(&uuid16.to_be_bytes());
    u[4..].copy_from_slice(&BASE_UUID_TAIL);
    u
}

fn service_uuid(s: &LeGattService) -> [u8; 16] {
    if s.uuid16 != 0 { base_uuid(s.uuid16) } else { s.uuid128 }
}

fn char_uuid(c: &LeGattChar) -> [u8; 16] {
    if c.uuid16 != 0 { base_uuid(c.uuid16) } else { c.uuid128 }
}

/// "00001100-d102-11e1-9b23-00025b00a5a5"
fn uuid_text(u: &[u8; 16]) -> String {
    bt_host::uuid_str(u).to_ascii_lowercase()
}

/// A service of the Bluetooth SIG (LE Audio, battery, GAP, ...) or a member
/// service BlueCaster uses (hearing aids): the core's own, not passed
/// through
fn reserved(u: &[u8; 16]) -> bool {
    if u[4..] != BASE_UUID_TAIL || u[0..2] != [0, 0] {
        return false;
    }
    let uuid16 = u16::from_be_bytes([u[2], u[3]]);
    uuid16 < FIRST_MEMBER_UUID || OWN_MEMBER_SERVICES.contains(&uuid16)
}

fn characteristics(s: &LeGattService) -> Vec<GattCharacteristic> {
    s.chars
        .iter()
        .map(|c| GattCharacteristic {
            uuid: uuid_text(&char_uuid(c)),
            properties: PROPERTIES
                .iter()
                .filter(|(bit, _)| c.properties & bit != 0)
                .map(|(_, n)| (*n).into())
                .collect(),
        })
        .collect()
}

fn not_connected() -> ErrorInfo {
    err("gatt.not_connected", "ipc.error.gatt_not_connected")
}

fn no_session() -> ErrorInfo {
    err("gatt.no_session", "ipc.error.gatt_no_session")
}

/// The ATT error of a read, write or subscription, or no answer
fn att_error(status: u8) -> ErrorInfo {
    if status == bt_host::LE_NO_ANSWER {
        return err("gatt.timeout", "ipc.error.gatt_timeout");
    }
    ErrorInfo {
        code: "gatt.failed".into(),
        message: Msg { key: "ipc.error.gatt_failed".into(), args: vec![format!("0x{status:02X}")] },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sig_services_are_reserved_and_vendor_ones_pass() {
        // PACS, ASCS, battery, GAP
        for u in [0x1850, 0x184E, 0x180F, 0x1800] {
            assert!(reserved(&base_uuid(u)), "{u:04X}");
        }
        // Hearing aids (ASHA): a member UUID BlueCaster uses itself
        assert!(reserved(&base_uuid(0xFDF0)));
        // Fast Pair (member UUID) and GAIA (128-bit)
        assert!(!reserved(&base_uuid(0xFE2C)));
        let gaia = bt_host::parse_uuid("00001100-d102-11e1-9b23-00025b00a5a5").unwrap();
        assert!(!reserved(&gaia));
        assert_eq!(uuid_text(&gaia), "00001100-d102-11e1-9b23-00025b00a5a5");
        assert_eq!(uuid_text(&base_uuid(0x180F)), "0000180f-0000-1000-8000-00805f9b34fb");
        // The short form of a SIG service is refused too
        assert!(reserved(&bt_host::parse_uuid("1850").unwrap()));
    }

    #[test]
    fn a_characteristic_is_found_in_either_uuid_form() {
        let chr = |uuid16: u16, uuid128: [u8; 16], value_handle: u16| LeGattChar {
            uuid16,
            uuid128,
            start_handle: value_handle - 1,
            value_handle,
            end_handle: value_handle + 1,
            properties: 0x18,
        };
        let gaia_cmd = bt_host::parse_uuid("00001101-d102-11e1-9b23-00025b00a5a5").unwrap();
        let chars = vec![
            (uuid_text(&gaia_cmd), chr(0, gaia_cmd, 0x21)),
            (uuid_text(&base_uuid(0x2A19)), chr(0x2A19, [0; 16], 0x31)),
        ];
        assert_eq!(find_char(&chars, "00001101-D102-11E1-9B23-00025B00A5A5").unwrap().value_handle, 0x21);
        assert_eq!(find_char(&chars, "2a19").unwrap().value_handle, 0x31);
        assert_eq!(find_char(&chars, "1102").unwrap_err().code, "gatt.no_characteristic");
    }

    #[test]
    fn the_core_and_a_session_never_share_a_service() {
        let (device, service) = (LeDeviceId(7), [9; 16]);
        let claim = claim(device, service).unwrap();
        assert!(registry(|r| r.claimed.contains(&(device, service))));
        drop(claim);
        registry(|r| r.opened.insert(u32::MAX, (device, service)));
        assert!(super::claim(device, service).is_none());
        registry(|r| r.opened.remove(&u32::MAX));
        assert!(super::claim(device, service).is_some());
    }

    #[test]
    fn noise_controls_own_le_link_is_not_offered() {
        let (earbuds, other) = ([0x94, 0x4B, 0xF8, 1, 2, 3], [0x00, 0x11, 0x22, 3, 4, 5]);
        let ours = |a: [u8; 6]| a == earbuds;
        assert!(!offered(true, earbuds, ours));
        // Every other connected device as before
        assert!(offered(true, other, ours));
        assert!(!offered(false, other, ours));
        // Nothing of noise control's: the real registry holds no link here
        assert!(offered(true, earbuds, held_by_noise_control));
    }

    #[test]
    fn properties_are_named() {
        let s = LeGattService {
            uuid16: 0,
            uuid128: [1; 16],
            start_handle: 1,
            end_handle: 9,
            primary: true,
            included_by: 0,
            chars: vec![LeGattChar {
                uuid16: 0,
                uuid128: [2; 16],
                start_handle: 2,
                value_handle: 3,
                end_handle: 4,
                properties: 0x02 | 0x08 | 0x10,
            }],
        };
        assert_eq!(characteristics(&s)[0].properties, ["read", "write", "notify"]);
    }
}
