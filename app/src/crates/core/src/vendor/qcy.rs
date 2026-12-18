//! QCY earbuds: the LDAC setting ([`super::CodecSwitch`]), and noise
//! control, the batteries and the custom equalizer ([`super::control`]).
//!
//! QCY's earbuds offer LDAC only while their LDAC setting is on: QCY's app
//! turns it on and off. A profile that asks for LDAC turns it on the same way,
//! and turns it off again when LDAC still did not come of it.
//!
//! Unlike most makers here, QCY's app does not use the audio link: it speaks
//! to the earbuds over Bluetooth LE, through a GATT service of QCY's own
//! (0xA001), at the LE address the earbuds advertise. That address is not
//! the classic one. The earbuds' advertisement carries manufacturer data
//! under the id 0x521C: its first two bytes are QCY's model id (high byte
//! first), and two 6-byte blocks hold each earbud's classic address with the
//! bytes in a shuffled order (data bytes 12, 11, 13, 16, 15, 14 for one
//! earbud, 19, 18, 20, 23, 22, 21 for the other, each giving the address as
//! it is written, first byte first). The earbuds are the advertiser whose
//! data names the classic address of the device streamed to; nothing else
//! (no name) is matched. The model id then says which chip the earbuds use:
//! models on JieLi chips speak another framing in another service (0xA002)
//! and are left alone.
//!
//! In the service, characteristic 0x1001 takes commands and 0x1002 notifies
//! the answers. A frame is `FF | n | item, length, value | ...`, where `n`
//! counts the bytes after it; there is no checksum. A read is item 0xFE with
//! the wanted item as its value (`FF 03 FE 01 23`); the answer carries the
//! item and its value (`FF 03 23 01 01`). A write is the item with its new
//! value; the earbuds answer it with the item and the value now in force.
//! The earbuds also report a setting changed on them (a touch) as its item.
//!
//! Items read: 0x23 LDAC (01 on, 02 off, 00 off on some models), 0x24 dual
//! device connection (for the log only), 0x17 noise control, 0x2F the
//! batteries and 0x22 the equalizer. Items written: 0x23 by the LDAC switch,
//! 0x17 and 0x22 when the user changes them; nothing else, and nothing when
//! the link opens ([`request`] refuses every other item).
//!
//! **LDAC.** Nothing is written unless the LDAC setting was read first and
//! reads off; [`set_back`] writes back off as the model writes it (02 on
//! every model of this service that has LDAC; the value read on a model not
//! known). On some models LDAC and dual device connection exclude each other:
//! turning LDAC on turns dual device connection off and restarts the
//! earbuds. BlueCaster never writes dual device connection, so it stays off
//! after LDAC is set back. The switch's LE link is a connection of its own,
//! without pairing; it is closed before the stream goes on.
//!
//! **Noise control** (item 0x17, three bytes: mode, scene, value): 02 00 00
//! off; 01 05 00 adaptive; 01 with scene 1 to 4 noise cancellation (scene 2
//! the same on every model, the value its strength, 2 the strongest);
//! 03 01 with a level from 1 to 6, or 03 02 00, transparency. Scenes 1 and 3
//! mean different places on different models: no scene is offered, only
//! noise cancellation. It is written with the scene and strength last read
//! from the earbuds, else as 01 02 02; transparency with the level last
//! read, else 4. Which modes a model has comes from QCY's model list
//! ([`noise_modes`]); a model not on it gets none. One write at a time, at
//! least 1.5 s apart (closer writes are lost); a later request replaces one
//! still waiting. The mode shows once the earbuds report it: for 2.5 s
//! after a write, a report of another mode is passed over (they may first
//! repeat the mode before), then the mode is read back, and what the
//! earbuds report from then on is shown.
//!
//! **Batteries** (item 0x2F: left, right, case; bit 7 charging, the rest a
//! percentage, 0 or above 100 not known): read when the link opens and
//! every minute; over-ear models give one value.
//!
//! **Equalizer** (item 0x22: index, master gain, then 7 bytes per slot:
//! frequency in Hz, gain in hundredths of a dB (signed), Q in hundredths,
//! filter type; 16-bit values low byte first). The slots the earbuds list
//! are the custom bands, at their own frequencies; empty slots (frequency 0)
//! are written back as read. A custom curve is written with index FF, each
//! slot's Q and type as read, and a master gain of minus the highest gain.
//! Gains are offered within +-6 dB, the range of every model. No preset can
//! be chosen: their curves are not on the earbuds. Not offered on models
//! with ZR chips (another equalizer). Confirmed like noise control.
//!
//! The control's LE link is opened by the noise control session
//! ([`super::gatt::Advertised`]) once the stream runs, and closed when it
//! ends. Both need the LE core with LE Audio or hearing aids on: without it
//! the earbuds cannot be reached and nothing is done.
//!
//! QCY has no known id in a Device ID record and no service of its own on
//! the classic side: the advertisement alone decides whether the earbuds
//! are QCY's. In Auto, noise control tries QCY last, for earbuds no other
//! maker claims or answered a probe of ([`super::probe::advertised`]): one
//! quiet scan of a few seconds per stream, beside the stream, and no link
//! without a match. The LDAC switch runs only with developer mode's
//! "Always". Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use bt_host::{BtHost, LeAddr, LeDeviceId, LeGattService, LeScanResult};
use codec::CodecKind;
use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Out, Protocol};
use super::gatt::{Advertised, GattPlace, GattWrite};
use super::{Asked, CodecSwitch};

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

/// What the generic noise control uses ([`super::Vendor::control`])
pub const CONTROL: super::control::Control = super::control::Control { places, protocol: |_| Box::new(Qcy::new()) };

const NAME: &str = "QCY";

/// The manufacturer id of QCY's advertisement data
const COMPANY: u16 = 0x521C;
/// QCY's GATT service and its characteristics
const SERVICE: u16 = 0xA001;
const COMMAND: u16 = 0x1001;
const SETTINGS: u16 = 0x1002;
/// The other chip's service: another framing, not supported
const OTHER_SERVICE: u16 = 0xA002;

/// The noise control session's place: QCY's service at the address the
/// earbuds advertise
const PLACE: Advertised = Advertised {
    place: GattPlace {
        service: SERVICE,
        command: COMMAND,
        answers: SETTINGS,
        // As QCY's app writes them, where the characteristic takes it
        write: GattWrite::Either,
        ..GattPlace::BASE
    },
    find: find_control,
};

const START: u8 = 0xFF;
const READ: u8 = 0xFE;
const LDAC: u8 = 0x23;
const DUAL_DEVICE: u8 = 0x24;
const NOISE: u8 = 0x17;
const BATTERY: u8 = 0x2F;
const EQ: u8 = 0x22;

/// The items ever read, and the items ever written: [`request`] builds no
/// frame for any other
const READS: [u8; 5] = [LDAC, DUAL_DEVICE, NOISE, BATTERY, EQ];
const WRITES: [u8; 3] = [LDAC, NOISE, EQ];

const ON: u8 = 0x01;
const OFF: u8 = 0x02;
/// Off on the models that write it as zero
const OFF_ZERO: u8 = 0x00;

/// Data bytes of the advertisement that hold each earbud's classic address,
/// first byte of the address first
const ADDRESS_BLOCKS: [[usize; 6]; 2] = [[12, 11, 13, 16, 15, 14], [19, 18, 20, 23, 22, 21]];

/// How long the earbuds' advertisement is looked for
const SCAN_TIMEOUT: Duration = Duration::from_secs(10);
const SCAN_POLL: Duration = Duration::from_millis(250);
/// How long the noise control session looks for the advertisement while
/// the stream runs, with a quiet scan, once per stream
const CONTROL_SCAN: Duration = Duration::from_secs(6);
/// How long the LE link and its service discovery may take
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
/// How long an answer to a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2500);
/// How long the earbuds are given after an LDAC write before it is read
/// back (they may restart for it)
const WRITE_WAIT: Duration = Duration::from_secs(3);
/// The least time between two noise control writes: one closer to the last
/// is lost
const NOISE_GAP: Duration = Duration::from_millis(1500);
/// After a write: reports of another value are passed over this long, then
/// the setting is read back
const CONFIRM_WAIT: Duration = Duration::from_millis(2500);
/// Between battery reads
const BATTERY_EVERY: Duration = Duration::from_secs(60);

/// Noise control values written and read
const NOISE_OFF: [u8; 3] = [0x02, 0x00, 0x00];
const NOISE_ADAPTIVE: [u8; 3] = [0x01, 0x05, 0x00];
/// Noise cancellation in scene 2, the strongest: the same on every model
const NOISE_CANCELLING: [u8; 3] = [0x01, 0x02, 0x02];
/// Transparency at the maker's default level
const NOISE_TRANSPARENCY: [u8; 3] = [0x03, 0x01, 0x04];

/// The equalizer's gain range offered and step, tenths of a dB
const EQ_MIN: i16 = -60;
const EQ_MAX: i16 = 60;
const EQ_STEP: i16 = 10;
/// The index of a custom curve
const EQ_CUSTOM: u8 = 0xFF;
/// Bytes per slot, and the most slots a model has
const EQ_SLOT: usize = 7;
const EQ_MAX_SLOTS: usize = 20;

/// A frame of one item; None for an item this module never sends (a reset,
/// power-off, pairing or update item, or any other not in [`WRITES`])
fn request(item: u8, value: &[u8]) -> Option<Vec<u8>> {
    if !WRITES.contains(&item) {
        return None;
    }
    let len = u8::try_from(value.len()).ok()?;
    let n = len.checked_add(2)?;
    let mut f = vec![START, n, item, len];
    f.extend_from_slice(value);
    Some(f)
}

/// A read request; None for an item never read (not in [`READS`])
fn read_request(item: u8) -> Option<[u8; 5]> {
    READS.contains(&item).then_some([START, 3, READ, 1, item])
}

/// A write of a one-byte value
fn write_request(item: u8, value: u8) -> Option<Vec<u8>> {
    request(item, &[value])
}

/// The items of a notification: one or more frames back to back. None when
/// it is not in QCY's format, or a length does not match.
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

/// Whether a model id is of a JieLi chip: those speak another framing in
/// another service, not supported
fn jieli(model: u16) -> bool {
    model & 0x80F0 == 0x8070 || model & 0x00F0 == 0x0070 || model == 0x0200
}

/// Whether a model id is of a ZR chip: its equalizer is another one
fn zr(model: u16) -> bool {
    model & 0x00F0 == 0x0090
}

/// Whether a model is a headset with one battery, not earbuds
fn one_battery(model: u16) -> bool {
    matches!(model & 0x0F00, 0x0100 | 0x0300)
}

/// The models of this service with LDAC: each writes LDAC off as 02
const LDAC_MODELS: [u16; 19] = [
    0x4D49, 0x4D4A, 0x4D4B, 0x4D4D, 0x4D4E, 0x4D4F, 0x4D54, 0x4D5B, 0x4D5C, 0x5D40, 0x5D41, 0x5D42, 0x5D45, 0x5D46,
    0x5D47, 0x5D48, 0x5D49, 0x5D4B, 0x5D4C,
];

/// The value LDAC off is written as: the model's, or the one read before
/// when the model is not known
fn ldac_off(model: Option<u16>, read: u8) -> u8 {
    if model.is_some_and(|m| LDAC_MODELS.contains(&m)) { OFF } else { read }
}

/// The listening modes of a model of this service, as QCY's model list
/// gives them; none for a model not on it
fn noise_modes(model: u16) -> &'static [NoiseMode] {
    use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
    match model {
        // Scenes, adaptive and transparency levels
        0x4D49 | 0x4D4A | 0x4D4E | 0x5D40 | 0x5D42 | 0x5D45 | 0x5D47 | 0x5D48 | 0x5D49 | 0x5D4B | 0x5D4C => {
            &[Off, Anc, Transparency, Adaptive]
        }
        // Adaptive cancelling only, with transparency
        0x5D41 | 0x5D46 => &[Off, Transparency, Adaptive],
        // Adaptive cancelling only
        0x4D48 | 0x4D4B | 0x4D4C | 0x4D4D => &[Off, Adaptive],
        // Scenes without adaptive; their transparency is written otherwise
        0x41D1 | 0x41D2 => &[Off, Anc],
        // Transparency only
        0x11E7 => &[Off, Transparency],
        _ => &[],
    }
}

/// The listening mode of a noise control value; None: not one known
fn noise_mode(value: [u8; 3]) -> Option<NoiseMode> {
    match value {
        [0x02, ..] => Some(NoiseMode::Off),
        [0x01, 0x05, _] => Some(NoiseMode::Adaptive),
        [0x01, 0x00..=0x04, _] => Some(NoiseMode::NoiseCancellation),
        [0x03, 0x01 | 0x02, _] => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// A noise cancellation value fit to write back: a scene and its strength
fn cancelling_value(value: [u8; 3]) -> bool {
    matches!(value, [0x01, 0x01..=0x03, 0x00..=0x02] | [0x01, 0x00 | 0x04, 0x00])
}

/// A transparency value fit to write back: a level from 1 to 6, or the
/// level 0 form (never 03 01 00)
fn transparency_value(value: [u8; 3]) -> bool {
    matches!(value, [0x03, 0x01, 0x01..=0x06] | [0x03, 0x02, 0x00])
}

/// One battery byte: bit 7 charging, the rest a percentage; 0 or above 100
/// not known
fn battery(b: u8) -> Option<BudBattery> {
    let percent = b & 0x7F;
    (1..=100).contains(&percent).then_some(BudBattery { percent, charging: b & 0x80 != 0 })
}

/// One slot of the equalizer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    hz: u16,
    /// Hundredths of a dB
    gain: i16,
    q: u16,
    kind: u8,
}

/// The equalizer as read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Curve {
    index: u8,
    slots: Vec<Slot>,
}

impl Curve {
    fn parse(value: &[u8]) -> Option<Curve> {
        let [index, _, _, slots @ ..] = value else { return None };
        if slots.is_empty() || !slots.len().is_multiple_of(EQ_SLOT) || slots.len() / EQ_SLOT > EQ_MAX_SLOTS {
            return None;
        }
        let slots: Vec<Slot> = slots
            .as_chunks::<EQ_SLOT>()
            .0
            .iter()
            .map(|&[h0, h1, g0, g1, q0, q1, kind]| Slot {
                hz: u16::from_le_bytes([h0, h1]),
                gain: i16::from_le_bytes([g0, g1]),
                q: u16::from_le_bytes([q0, q1]),
                kind,
            })
            .collect();
        let eq = Curve { index: *index, slots };
        (!eq.bands().is_empty()).then_some(eq)
    }

    /// The slots with a frequency, low to high (indices into `slots`)
    fn bands(&self) -> Vec<usize> {
        let mut b: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].hz != 0).collect();
        b.sort_by_key(|&i| self.slots[i].hz);
        b
    }

    /// The bands' gains, tenths of a dB
    fn gains(&self) -> Vec<i16> {
        self.bands().iter().map(|&i| (f32::from(self.slots[i].gain) / 10.0).round() as i16).collect()
    }

    fn status(&self) -> EqStatus {
        let bands = self
            .bands()
            .iter()
            .map(|&i| EqBand { hz: u32::from(self.slots[i].hz), min: EQ_MIN, max: EQ_MAX, step: EQ_STEP })
            .collect();
        EqStatus { presets: Vec::new(), preset: None, bands, gains: self.gains() }
    }

    /// The value of a custom curve with `gains` (tenths of a dB, one per
    /// band): the slots as read with new gains, index FF, the master gain
    /// minus the highest
    fn custom(&self, gains: &[i16]) -> Option<Vec<u8>> {
        let bands = self.bands();
        if gains.len() != bands.len() {
            return None;
        }
        let mut slots = self.slots.clone();
        for (&i, &g) in bands.iter().zip(gains) {
            slots[i].gain = g.clamp(EQ_MIN, EQ_MAX) * 10;
        }
        let top = bands.iter().map(|&i| slots[i].gain).max().unwrap_or(0).max(0);
        let mut v = vec![EQ_CUSTOM];
        v.extend((-top).to_le_bytes());
        for s in &slots {
            v.extend(s.hz.to_le_bytes());
            v.extend(s.gain.to_le_bytes());
            v.extend(s.q.to_le_bytes());
            v.push(s.kind);
        }
        Some(v)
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
/// address
fn names_classic(data: &[u8], addr: [u8; 6]) -> bool {
    addr != [0; 6]
        && ADDRESS_BLOCKS.iter().any(|block| {
            let mut got = [0u8; 6];
            for (g, &i) in got.iter_mut().zip(block) {
                match data.get(i) {
                    Some(&b) => *g = b,
                    None => return false,
                }
            }
            got == addr
        })
}

/// Whether an advertiser is the earbuds with this classic address: QCY's
/// data naming it
fn is_theirs(r: &LeScanResult, addr: [u8; 6]) -> bool {
    qcy_data(r).is_some_and(|d| names_classic(d, addr))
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
    let Some(frame) = read_request(item) else { return Read::NoAnswer };
    if !c.send(&frame) {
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
    let Some(frame) = write_request(LDAC, value) else { return false };
    if !c.send(&frame) {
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

/// Reads the LDAC setting and turns it on when it reads off. Written: the
/// value off is written back as on this model.
fn switch_on(c: &mut dyn Control, model: Option<u16>) -> Asked {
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
    if write_ldac(c, ON) { Asked::Written(u32::from(ldac_off(model, before))) } else { Asked::Nothing }
}

/// Writes the LDAC setting back to off (`off`, as the model writes it), if
/// it reads on
fn restore(c: &mut dyn Control, off: u8) -> bool {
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
    let written = write_ldac(c, off);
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
    /// The model id the earbuds advertise
    model: u16,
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
        let (at, model) = find(host, addr, false)?;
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
        Some(LeLink { device, command, with_response, notifications, model })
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

/// The LE address the earbuds advertise QCY's data from, and their model
/// id. `quiet`: while a stream runs, with a scan that leaves the radio to
/// it most of the time, and shorter ([`CONTROL_SCAN`]). None: not seen, or a
/// model on another chip's service.
fn find(host: &BtHost, addr: [u8; 6], quiet: bool) -> Option<(LeAddr, u16)> {
    let started = if quiet { host.le_scan_start_quietly() } else { host.le_scan_start() };
    if !started {
        return None;
    }
    let timeout = if quiet { CONTROL_SCAN } else { SCAN_TIMEOUT };
    let seen = watch(addr, timeout, || host.le_scan_results(), std::thread::sleep);
    host.le_scan_stop();
    let Some(r) = seen else {
        tracing::info!("QCY: the earbuds were not seen over LE in {} s", timeout.as_secs());
        return None;
    };
    // Matched by the address blocks: the data has the model id
    let model = qcy_data(&r).and_then(model_id)?;
    tracing::info!(
        "QCY: earbuds seen over LE (model id {model:#06X}{})",
        if r.connectable { "" } else { ", not connectable" }
    );
    if jieli(model) {
        tracing::info!("QCY: these earbuds use the other control service, not supported");
        return None;
    }
    Some((r.addr, model))
}

/// The earbuds with this classic address among a scan's advertisers, looked
/// at (`look`) after each [`SCAN_POLL`] (`pause`) until `timeout`: a
/// connectable advertiser at once, else the first one not connectable seen
/// meanwhile. Advertisers whose data names another address are passed over.
fn watch(
    addr: [u8; 6],
    timeout: Duration,
    mut look: impl FnMut() -> Vec<LeScanResult>,
    mut pause: impl FnMut(Duration),
) -> Option<LeScanResult> {
    let start = Instant::now();
    let mut waited = Duration::ZERO;
    let mut seen: Option<LeScanResult> = None;
    while waited < timeout && start.elapsed() < timeout {
        pause(SCAN_POLL);
        waited += SCAN_POLL;
        let (connectable, other): (Vec<_>, Vec<_>) =
            look().into_iter().filter(|r| is_theirs(r, addr)).partition(|r| r.connectable);
        if let Some(r) = connectable.into_iter().next() {
            return Some(r);
        }
        if seen.is_none() {
            seen = other.into_iter().next();
        }
    }
    seen
}

thread_local! {
    /// The model id [`find_control`] found last on this thread. The noise
    /// control session finds the address and tells the protocol where the
    /// link opened on the same thread, one after the other.
    static FOUND_MODEL: Cell<Option<u16>> = const { Cell::new(None) };
}

/// [`Advertised::find`] for the noise control session
fn find_control(host: &BtHost, addr: [u8; 6]) -> Option<LeAddr> {
    let (at, model) = find(host, addr, true)?;
    FOUND_MODEL.with(|m| m.set(Some(model)));
    Some(at)
}

/// QCY's place while LE runs; none without LE (asked again later)
fn places(host: &BtHost, _addr: [u8; 6]) -> Vec<Place> {
    if host.le_ready() || host.asha_ready() { vec![Place::GattAdvertised(PLACE)] } else { Vec::new() }
}

/// Asks for the LDAC setting on ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = LeLink::open(host, addr) else { return Asked::Nothing };
    let model = Some(link.model);
    switch_on(&mut link, model)
}

/// Sets the LDAC setting back off ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(before) = u8::try_from(before).ok().filter(|&b| matches!(b, OFF | OFF_ZERO)) else { return false };
    let Some(mut link) = LeLink::open(host, addr) else { return false };
    restore(&mut link, before)
}

/// A setting written and not yet seen in force
#[derive(Debug, Clone, PartialEq, Eq)]
struct Written<T> {
    value: T,
    /// Until when a report of another value is passed over; then the
    /// setting is read back
    until: Instant,
    /// The read-back went out
    read_back: bool,
}

impl<T> Written<T> {
    fn new(value: T, now: Instant) -> Written<T> {
        Written { value, until: now + CONFIRM_WAIT, read_back: false }
    }
}

/// QCY's side of [`super::control`]
struct Qcy {
    /// The model id the earbuds advertise
    model: Option<u16>,
    /// Reads still to send, one at a time
    queue: VecDeque<u8>,
    /// The read sent, and until when its answer is waited for
    waiting: Option<(u8, Instant)>,
    /// One of the reads answered: the place is QCY's
    answered: bool,
    /// Nothing answered the reads
    gave_up: bool,
    /// The battery read answered once: read again every minute
    battery: bool,
    next_battery: Option<Instant>,
    /// The values noise cancellation and transparency are written with
    cancelling: [u8; 3],
    transparency: [u8; 3],
    /// The last noise control write, and a mode asked for meanwhile
    noise_sent: Option<Instant>,
    noise_pending: Option<NoiseMode>,
    noise_asked: Option<Written<[u8; 3]>>,
    eq: Option<Curve>,
    eq_asked: Option<Written<Vec<i16>>>,
}

impl Qcy {
    fn new() -> Qcy {
        Qcy {
            model: None,
            queue: VecDeque::new(),
            waiting: None,
            answered: false,
            gave_up: false,
            battery: false,
            next_battery: None,
            cancelling: NOISE_CANCELLING,
            transparency: NOISE_TRANSPARENCY,
            noise_sent: None,
            noise_pending: None,
            noise_asked: None,
            eq: None,
            eq_asked: None,
        }
    }

    fn modes(&self) -> &'static [NoiseMode] {
        self.model.map_or(&[], noise_modes)
    }

    /// Queues a read unless it is queued or waited for already
    fn queue_read(&mut self, item: u8, first: bool) {
        if self.queue.contains(&item) || self.waiting.is_some_and(|w| w.0 == item) {
            return;
        }
        if first { self.queue.push_front(item) } else { self.queue.push_back(item) }
    }

    /// Sends the next read unless one is waiting
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        while let Some(item) = self.queue.pop_front() {
            if let Some(frame) = read_request(item) {
                self.waiting = Some((item, now + ANSWER_TIMEOUT));
                out.send(frame.to_vec());
                return;
            }
        }
    }

    fn start_at(&mut self, now: Instant, out: &mut Out) {
        if let Some(m) = self.model {
            tracing::info!("{NAME}: model id {m:#06X}, {} listening modes", self.modes().len());
        }
        if !self.modes().is_empty() {
            self.queue_read(NOISE, false);
        }
        self.queue_read(BATTERY, false);
        if !self.model.is_some_and(zr) {
            self.queue_read(EQ, false);
        }
        self.pump(now, out);
    }

    /// The value a mode is written as
    fn noise_value(&self, mode: NoiseMode) -> [u8; 3] {
        match mode {
            NoiseMode::Off => NOISE_OFF,
            NoiseMode::NoiseCancellation => self.cancelling,
            NoiseMode::Transparency => self.transparency,
            NoiseMode::Adaptive => NOISE_ADAPTIVE,
        }
    }

    fn set_noise_at(&mut self, mode: NoiseMode, now: Instant, out: &mut Out) {
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        if self.noise_sent.is_some_and(|t| now < t + NOISE_GAP) {
            // The latest request goes once the gap is over
            self.noise_pending = Some(mode);
            return;
        }
        self.noise_pending = None;
        let value = self.noise_value(mode);
        let Some(frame) = request(NOISE, &value) else { return };
        out.send(frame);
        self.noise_sent = Some(now);
        self.noise_asked = Some(Written::new(value, now));
    }

    /// A noise control value the earbuds report
    fn noise(&mut self, value: [u8; 3], now: Instant, out: &mut Out) {
        if self.modes().is_empty() {
            return;
        }
        let mode = noise_mode(value);
        if let Some(a) = &self.noise_asked {
            if noise_mode(a.value) == mode {
                self.noise_asked = None;
            } else if now < a.until {
                // The mode before the write, or a step on the way
                tracing::debug!("{NAME}: noise control report passed over, a write is on its way");
                return;
            } else {
                tracing::info!("{NAME}: {:?} not taken, the earbuds report {mode:?}", noise_mode(a.value));
                self.noise_asked = None;
            }
        }
        if cancelling_value(value) {
            self.cancelling = value;
        }
        if transparency_value(value) {
            self.transparency = value;
        }
        if mode.is_none() {
            tracing::info!("{NAME}: noise control {value:02X?} not known");
        }
        out.status.noise = mode.filter(|m| self.modes().contains(m));
        self.offer(out);
    }

    /// The modes offered, once the earbuds read their mode
    fn offer(&self, out: &mut Out) {
        out.status.noise_modes = self.modes().to_vec();
    }

    fn batteries(&mut self, value: &[u8], now: Instant, out: &mut Out) {
        let [l, r, c] = value[..] else { return };
        if !self.battery {
            tracing::info!("{NAME}: batteries read");
        }
        self.battery = true;
        self.next_battery = Some(now + BATTERY_EVERY);
        if self.model.is_some_and(one_battery) {
            (out.status.left, out.status.right, out.status.case) = (battery(l), None, None);
        } else {
            (out.status.left, out.status.right, out.status.case) = (battery(l), battery(r), battery(c));
        }
    }

    fn equalizer(&mut self, value: &[u8], now: Instant, out: &mut Out) {
        if self.model.is_some_and(zr) {
            return;
        }
        let Some(eq) = Curve::parse(value) else {
            tracing::info!("{NAME}: equalizer answer of {} bytes not known", value.len());
            return;
        };
        let gains = eq.gains();
        if let Some(a) = &self.eq_asked {
            if a.value == gains {
                self.eq_asked = None;
            } else if now < a.until {
                return;
            } else {
                tracing::info!("{NAME}: custom equalizer not taken");
                self.eq_asked = None;
            }
        }
        if self.eq.as_ref().is_none_or(|e| e.slots.len() != eq.slots.len()) {
            tracing::info!("{NAME}: equalizer with {} bands, index {:#04X}", eq.bands().len(), eq.index);
        }
        out.status.eq = Some(eq.status());
        self.eq = Some(eq);
    }

    fn set_eq_at(&mut self, gains: &[i16], now: Instant, out: &mut Out) {
        let Some(value) = self.eq.as_ref().and_then(|e| e.custom(gains)) else { return };
        let Some(frame) = request(EQ, &value) else { return };
        out.send(frame);
        let gains = gains.iter().map(|g| g.clamp(&EQ_MIN, &EQ_MAX)).copied().collect();
        self.eq_asked = Some(Written::new(gains, now));
    }

    fn received_at(&mut self, data: &[u8], now: Instant, out: &mut Out) {
        let Some(items) = items(data) else {
            tracing::debug!("{NAME}: notification of {} bytes not in QCY's format", data.len());
            return;
        };
        for (item, value) in items {
            if self.waiting.is_some_and(|w| w.0 == item) {
                self.waiting = None;
            }
            match (item, &value[..]) {
                (NOISE, &[m, s, v]) => {
                    self.answered = true;
                    self.noise([m, s, v], now, out);
                }
                (BATTERY, v) => {
                    self.answered = true;
                    self.batteries(v, now, out);
                }
                (EQ, v) => {
                    self.answered = true;
                    self.equalizer(v, now, out);
                }
                // Others (the noise control result after a write, settings
                // changed on the earbuds) are not used
                _ => {}
            }
        }
        self.pump(now, out);
    }

    fn timer_at(&mut self, now: Instant, out: &mut Out) {
        if let Some((item, _)) = self.waiting.filter(|w| w.1 <= now) {
            self.waiting = None;
            match item {
                NOISE if self.noise_asked.as_ref().is_some_and(|a| a.read_back) => {
                    tracing::info!("{NAME}: noise control not confirmed");
                    self.noise_asked = None;
                }
                EQ if self.eq_asked.as_ref().is_some_and(|a| a.read_back) => {
                    tracing::info!("{NAME}: custom equalizer not confirmed");
                    self.eq_asked = None;
                }
                BATTERY if !self.battery => tracing::info!("{NAME}: no answer to the battery read"),
                _ => tracing::debug!("{NAME}: no answer to the read of {item:#04X}"),
            }
        }
        if let Some(mode) = self.noise_pending
            && self.noise_sent.is_none_or(|t| now >= t + NOISE_GAP)
        {
            self.set_noise_at(mode, now, out);
        }
        if let Some(a) = self.noise_asked.as_mut()
            && !a.read_back
            && now >= a.until
        {
            a.read_back = true;
            self.queue_read(NOISE, true);
        }
        if let Some(a) = self.eq_asked.as_mut()
            && !a.read_back
            && now >= a.until
        {
            a.read_back = true;
            self.queue_read(EQ, true);
        }
        if self.next_battery.is_some_and(|t| now >= t) {
            // Again a minute later, also when this one is not answered
            self.next_battery = Some(now + BATTERY_EVERY);
            self.queue_read(BATTERY, false);
        }
        self.pump(now, out);
        if !self.answered && self.waiting.is_none() && self.queue.is_empty() && !self.gave_up {
            tracing::info!("{NAME}: no answer to the reads, giving up here");
            self.gave_up = true;
        }
    }
}

impl Protocol for Qcy {
    fn name(&self) -> &'static str {
        NAME
    }

    fn opened(&mut self, place: &Place) {
        if matches!(place, Place::GattAdvertised(_)) {
            self.model = FOUND_MODEL.with(Cell::take);
        }
    }

    fn start(&mut self, out: &mut Out) {
        self.start_at(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.received_at(data, Instant::now(), out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        self.set_noise_at(mode, Instant::now(), out);
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        self.set_eq_at(gains, Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.waiting.map(|w| w.1),
            self.noise_pending.and(self.noise_sent).map(|t| t + NOISE_GAP),
            self.noise_asked.as_ref().filter(|a| !a.read_back).map(|a| a.until),
            self.eq_asked.as_ref().filter(|a| !a.read_back).map(|a| a.until),
            self.next_battery,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        self.timer_at(now, out);
    }

    fn wrong_place(&self) -> bool {
        self.gave_up
    }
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
        assert_eq!(read_request(LDAC).unwrap().to_vec(), hex("FF 03 FE 01 23"));
        assert_eq!(read_request(DUAL_DEVICE).unwrap().to_vec(), hex("FF 03 FE 01 24"));
        assert_eq!(read_request(NOISE).unwrap().to_vec(), hex("FF 03 FE 01 17"));
        assert_eq!(read_request(BATTERY).unwrap().to_vec(), hex("FF 03 FE 01 2F"));
        assert_eq!(read_request(EQ).unwrap().to_vec(), hex("FF 03 FE 01 22"));
        assert_eq!(write_request(LDAC, ON), Some(hex("FF 03 23 01 01")));
        assert_eq!(write_request(LDAC, OFF), Some(hex("FF 03 23 01 02")));
        assert_eq!(write_request(LDAC, OFF_ZERO), Some(hex("FF 03 23 01 00")));
        assert_eq!(request(NOISE, &NOISE_ADAPTIVE), Some(hex("FF 05 17 03 01 05 00")));
        assert_eq!(request(NOISE, &NOISE_OFF), Some(hex("FF 05 17 03 02 00 00")));
        assert_eq!(request(NOISE, &NOISE_TRANSPARENCY), Some(hex("FF 05 17 03 03 01 04")));
        assert_eq!(request(NOISE, &[0x03, 0x02, 0x00]), Some(hex("FF 05 17 03 03 02 00")));
    }

    #[test]
    fn items_that_reset_power_off_unpair_or_update_are_never_built() {
        // Reset, clear pairing, factory reset, test mode, rename, language,
        // photo, standby, restart, key reset, pairing, clock, alarm, the
        // power-off timer, find tone, tone, per-ear volume, music control,
        // fit test, hearing test, per-ear equalizer, phone connections, LED,
        // music files, assistant, old wear detection, dual device connection
        let never = hex("01 02 03 0D 18 19 1E 1F 25 26 34 3E 3F 14 05 3D 08 04 11 45 46 47 4D 4F 36 3A 3B 43 06 24");
        for item in never {
            assert_eq!(request(item, &[0]), None, "{item:#04X}");
            assert_eq!(request(item, &[0, 0, 0, 0]), None, "{item:#04X}");
        }
        // Reads of anything but the settings used: none either (the phone
        // lists hold addresses)
        for item in (0..=0xFF).filter(|i| !READS.contains(i)) {
            assert_eq!(read_request(item), None, "{item:#04X}");
        }
        // Every item outside the three written
        for item in (0..=0xFF).filter(|i| !WRITES.contains(i)) {
            assert_eq!(request(item, &[1]), None, "{item:#04X}");
        }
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
        // Truncated anywhere: nothing
        let full = hex("FF 05 17 03 01 03 02");
        assert_eq!(items(&full), Some(vec![(NOISE, vec![1, 3, 2])]));
        for cut in 1..full.len() {
            assert_eq!(items(&full[..cut]), None, "{cut}");
        }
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
        assert_eq!(switch_on(&mut f, None), Asked::Written(u32::from(OFF)));
        assert_eq!(f.sent[0], hex("FF 03 FE 01 23"));
        assert_eq!(f.writes(), [&hex("FF 03 23 01 01")]);
        // Off as 00 on a model not known is kept for the way back; the
        // earbuds restart
        let mut f = Fake::new(vec![vec![data("FF 03 23 01 00")], vec![], vec![Next::Gone]]);
        assert_eq!(switch_on(&mut f, Some(0x4D99)), Asked::Written(u32::from(OFF_ZERO)));
        // Already on: nothing written
        let mut f = Fake::new(vec![vec![data("FF 03 23 01 01")]]);
        assert_eq!(switch_on(&mut f, None), Asked::AlreadySet);
        assert!(f.writes().is_empty());
    }

    #[test]
    fn ldac_off_as_the_model_writes_it() {
        // Every model of this service with LDAC writes off as 02, whatever
        // was read
        let mut f = Fake::new(vec![vec![data("FF 03 23 01 00")], vec![], vec![Next::Gone]]);
        assert_eq!(switch_on(&mut f, Some(0x5D45)), Asked::Written(u32::from(OFF)));
        for m in LDAC_MODELS {
            assert_eq!(ldac_off(Some(m), OFF_ZERO), OFF, "{m:#06X}");
            assert!(!jieli(m), "{m:#06X}");
        }
        assert_eq!(ldac_off(None, OFF_ZERO), OFF_ZERO);
        assert_eq!(ldac_off(Some(0x4D99), OFF), OFF);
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
            assert_eq!(switch_on(&mut f, None), Asked::Nothing);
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
        assert_eq!(switch_on(&mut f, None), Asked::Nothing);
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

    /// Manufacturer data of a MeloBuds N70 with the classic address in a
    /// block, first byte first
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
        // A known advert: addresses AA:BB:CC:DD:EE:FF and 11:22:33:44:55:66,
        // left 60 % charging, right 96 %, case 43 %
        let known = hex("5D 45 00 05 00 BC 60 2B 00 00 00 BB AA CC FF EE DD 00 22 11 33 66 55 44");
        let a = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let b = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        assert!(names_classic(&known, a) && names_classic(&known, b));
        assert_eq!(model_id(&known), Some(0x5D45));
        assert_eq!(battery(known[5]), Some(BudBattery { percent: 60, charging: true }));
        assert_eq!(battery(known[6]), Some(BudBattery { percent: 96, charging: false }));
        assert_eq!(battery(known[7]), Some(BudBattery { percent: 43, charging: false }));
        // The other byte order is another address: no match
        let mut reversed = a;
        reversed.reverse();
        assert!(!names_classic(&known, reversed));
        let r = LeScanResult { adv: ad_with(COMPANY, &advert_data(0, reversed)), ..LeScanResult::default() };
        assert!(!is_theirs(&r, a));

        let addr = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        let r = LeScanResult { adv: ad_with(COMPANY, &advert_data(0, addr)), ..LeScanResult::default() };
        assert!(is_theirs(&r, addr));
        assert_eq!(qcy_data(&r).and_then(model_id), Some(23877));
        // In the scan response, in the other earbud's block
        let r = LeScanResult { scan_rsp: ad_with(COMPANY, &advert_data(1, addr)), ..LeScanResult::default() };
        assert!(is_theirs(&r, addr));
        // Another address, another company, data too short, an advertiser
        // whose own address is the classic one without data naming it
        let other = LeScanResult { adv: ad_with(COMPANY, &advert_data(0, [1, 2, 3, 4, 5, 6])), ..Default::default() };
        assert!(!is_theirs(&other, addr));
        let r = LeScanResult { adv: ad_with(0x004C, &advert_data(0, addr)), ..LeScanResult::default() };
        assert!(!is_theirs(&r, addr));
        assert!(!names_classic(&advert_data(0, addr)[..16], addr));
        let own = LeScanResult {
            addr: LeAddr { addr, addr_type: LeAddr::PUBLIC },
            adv: ad_with(COMPANY, &advert_data(0, [1, 2, 3, 4, 5, 6])),
            ..Default::default()
        };
        assert!(!is_theirs(&own, addr));
        // An empty second block names no address
        assert!(!names_classic(&advert_data(0, addr), [0; 6]));
        // A truncated field is not read past
        assert_eq!(manufacturer_data(&hex("02 01 06 1A FF 1C 52 00"), COMPANY), None);
    }

    /// A scan's advertiser with QCY's data naming `addr`
    fn advertiser(addr: [u8; 6], connectable: bool, le: u8) -> LeScanResult {
        LeScanResult {
            addr: LeAddr { addr: [0xC0, 0, 0, 0, 0, le], addr_type: LeAddr::RANDOM },
            adv: ad_with(COMPANY, &advert_data(0, addr)),
            connectable,
            ..LeScanResult::default()
        }
    }

    /// `watch` over scripted looks: what it found, how many looks
    fn watched(addr: [u8; 6], timeout: Duration, looks: Vec<Vec<LeScanResult>>) -> (Option<u8>, usize) {
        let mut looks = VecDeque::from(looks);
        let mut n = 0;
        let found = watch(
            addr,
            timeout,
            || {
                n += 1;
                looks.pop_front().unwrap_or_default()
            },
            |_| {},
        );
        (found.map(|r| r.addr.addr[5]), n)
    }

    #[test]
    fn the_scan_finds_only_these_earbuds_and_ends_in_time() {
        let ours = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        let other_qcy = [0x11, 0x22, 0x33, 0x44, 0x55, 0x67];
        // A match: at once once it shows, among other QCY earbuds nearby
        let looks =
            vec![vec![advertiser(other_qcy, true, 1)], vec![advertiser(other_qcy, true, 1), advertiser(ours, true, 2)]];
        assert_eq!(watched(ours, CONTROL_SCAN, looks), (Some(2), 2));
        // Not connectable yet: kept, a connectable one preferred
        let looks = vec![vec![advertiser(ours, false, 3)], vec![advertiser(ours, true, 4)]];
        assert_eq!(watched(ours, CONTROL_SCAN, looks), (Some(4), 2));
        let looks = vec![vec![advertiser(ours, false, 3)]];
        let polls = (CONTROL_SCAN.as_millis() / SCAN_POLL.as_millis()) as usize;
        assert_eq!(watched(ours, CONTROL_SCAN, looks), (Some(3), polls));
        // No match: only other QCY earbuds, and an advertiser at the classic
        // address itself without QCY's data; the scan ends at its time
        let mut plain = advertiser(ours, true, 5);
        plain.adv = hex("02 01 06");
        plain.addr.addr = ours;
        let looks = vec![vec![advertiser(other_qcy, true, 1), plain]; 100];
        assert_eq!(watched(ours, CONTROL_SCAN, looks), (None, polls));
        // A quiet scan of a few seconds while the stream runs
        assert!(CONTROL_SCAN <= Duration::from_secs(6) && polls == 24);
    }

    #[test]
    fn chips_and_models_by_the_model_id() {
        // JieLi, old and new: another service
        for m in [0x477A, 0x8079, 0x807B, 0x4177, 0x9071, 0x0200] {
            assert!(jieli(m), "{m:#06X}");
        }
        for m in [0x5D45, 0x4D4A, 0x41D1, 0x11E7, 0x4D91] {
            assert!(!jieli(m), "{m:#06X}");
        }
        assert!(zr(0x4D91) && !zr(0x5D45));
        assert!(one_battery(0x41D1) && !one_battery(0x5D45) && !one_battery(0x4D4A));
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        assert_eq!(noise_modes(0x5D45), [Off, Anc, Transparency, Adaptive]);
        assert_eq!(noise_modes(0x4D4B), [Off, Adaptive]);
        assert_eq!(noise_modes(0x5D41), [Off, Transparency, Adaptive]);
        assert!(noise_modes(0x4D41).is_empty() && noise_modes(0xFFFF).is_empty());
    }

    #[test]
    fn noise_values_as_the_earbuds_report_them() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        for (v, mode) in [
            ([0x01, 0x03, 0x02], Some(Anc)),
            ([0x01, 0x01, 0x02], Some(Anc)),
            ([0x01, 0x02, 0x02], Some(Anc)),
            ([0x01, 0x04, 0x00], Some(Anc)),
            ([0x01, 0x05, 0x00], Some(Adaptive)),
            ([0x02, 0x00, 0x00], Some(Off)),
            ([0x03, 0x01, 0x04], Some(Transparency)),
            ([0x03, 0x02, 0x00], Some(Transparency)),
            ([0x04, 0x01, 0x00], None),
            ([0x41, 0x00, 0x00], None),
            ([0x01, 0x09, 0x00], None),
        ] {
            assert_eq!(noise_mode(v), mode, "{v:02X?}");
        }
        assert!(cancelling_value([0x01, 0x03, 0x02]) && !cancelling_value([0x01, 0x03, 0x07]));
        assert!(transparency_value([0x03, 0x01, 0x06]) && !transparency_value([0x03, 0x01, 0x00]));
        assert!(transparency_value([0x03, 0x02, 0x00]) && !transparency_value([0x03, 0x01, 0x07]));
    }

    /// A session with a model, started; the frames of its start
    fn started(model: u16, now: Instant) -> (Qcy, Out, Vec<Vec<u8>>) {
        let mut q = Qcy::new();
        q.model = Some(model);
        let mut out = Out::default();
        q.start_at(now, &mut out);
        let sent = out.take_sent();
        (q, out, sent)
    }

    /// The earbuds answer: `received_at` with these bytes, the frames sent
    fn answer(q: &mut Qcy, out: &mut Out, s: &str, now: Instant) -> Vec<Vec<u8>> {
        q.received_at(&hex(s), now, out);
        out.take_sent()
    }

    #[test]
    fn reads_only_when_the_link_opens() {
        let t = Instant::now();
        let (mut q, mut out, sent) = started(0x5D45, t);
        // One read at a time; nothing written
        assert_eq!(sent, [hex("FF 03 FE 01 17")]);
        let sent = answer(&mut q, &mut out, "FF 05 17 03 01 03 02", t);
        assert_eq!(sent, [hex("FF 03 FE 01 2F")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 4);
        let sent = answer(&mut q, &mut out, "FF 05 2F 03 64 E4 00", t);
        assert_eq!(sent, [hex("FF 03 FE 01 22")]);
        assert_eq!(out.status.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(out.status.case, None);
        let sent = answer(&mut q, &mut out, "FF 13 22 11 FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02", t);
        assert!(sent.is_empty());
        assert!(!q.wrong_place());
        // The battery again after a minute, nothing else
        assert_eq!(q.deadline(), Some(t + BATTERY_EVERY));
        q.timer_at(t + BATTERY_EVERY, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 03 FE 01 2F")]);
        // A headset: one battery
        let (mut q, mut out, _) = started(0x41D1, t);
        answer(&mut q, &mut out, "FF 05 17 03 02 00 00", t);
        answer(&mut q, &mut out, "FF 05 2F 03 32 32 32", t);
        assert_eq!((out.status.left.map(|b| b.percent), out.status.right, out.status.case), (Some(50), None, None));
    }

    #[test]
    fn a_model_not_known_gets_no_noise_control() {
        let t = Instant::now();
        let (mut q, mut out, sent) = started(0xFFFF, t);
        assert_eq!(sent, [hex("FF 03 FE 01 2F")]);
        // A report of the earbuds' mode: not shown, nothing offered
        answer(&mut q, &mut out, "FF 05 17 03 01 05 00", t);
        assert_eq!((out.status.noise, out.status.noise_modes.len()), (None, 0));
        // No model at all (the advert not seen by this session)
        let mut q = Qcy::new();
        let mut out = Out::default();
        q.start_at(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 03 FE 01 2F")]);
        // ZR: no equalizer read
        let (_, _, sent) = started(0x4D91, t);
        assert_eq!(sent, [hex("FF 03 FE 01 2F")]);
    }

    #[test]
    fn nothing_answers_the_place_is_given_up() {
        let t = Instant::now();
        let (mut q, mut out, _) = started(0x5D45, t);
        let mut now = t;
        for want in ["FF 03 FE 01 2F", "FF 03 FE 01 22"] {
            now += ANSWER_TIMEOUT;
            q.timer_at(now, &mut out);
            assert_eq!(out.take_sent(), [hex(want)]);
            assert!(!q.wrong_place());
        }
        now += ANSWER_TIMEOUT;
        q.timer_at(now, &mut out);
        assert!(q.wrong_place());
        // Answers not in QCY's format, truncated or malformed, count for
        // nothing
        let (mut q, mut out, _) = started(0x5D45, t);
        for bad in ["FF 05 17 03 01 03", "FF 04 17 03 01 03 02", "17 03 01 03 02", "FF 05 17 02 01 03 02", "FF"] {
            answer(&mut q, &mut out, bad, t);
        }
        assert_eq!(out.status, ipc::BudsStatus::default());
        assert!(!q.answered);
    }

    #[test]
    fn noise_writes_are_spaced_and_the_latest_wins() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let t = Instant::now();
        let (mut q, mut out, _) = started(0x5D45, t);
        // Transparency at level 2, read: written back at that level
        answer(&mut q, &mut out, "FF 05 17 03 03 01 02", t);
        out.take_sent();
        q.set_noise_at(Off, t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 05 17 03 02 00 00")]);
        // Two more within 1.5 s: none sent now, the later one at the end of
        // the gap
        q.set_noise_at(Anc, t + Duration::from_millis(300), &mut out);
        q.set_noise_at(Transparency, t + Duration::from_millis(600), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(q.deadline(), Some(t + NOISE_GAP));
        q.timer_at(t + Duration::from_millis(1400), &mut out);
        assert!(out.take_sent().iter().all(|f| f[2] != NOISE));
        q.timer_at(t + NOISE_GAP, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 05 17 03 03 01 02")]);
        // A mode not offered: nothing
        let (mut q, mut out, _) = started(0x4D4B, t);
        answer(&mut q, &mut out, "FF 05 17 03 02 00 00", t);
        out.take_sent();
        q.set_noise_at(Anc, t, &mut out);
        assert!(out.take_sent().is_empty());
        q.set_noise_at(Adaptive, t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 05 17 03 01 05 00")]);
    }

    #[test]
    fn noise_cancellation_keeps_the_scene_read() {
        let t = Instant::now();
        let (mut q, mut out, _) = started(0x5D45, t);
        // Nothing read: scene 2, the strongest
        answer(&mut q, &mut out, "FF 05 17 03 02 00 00", t);
        out.take_sent();
        q.set_noise_at(NoiseMode::NoiseCancellation, t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 05 17 03 01 02 02")]);
        // The earbuds set to another scene on the earbuds or in the app
        let (mut q, mut out, _) = started(0x5D45, t);
        answer(&mut q, &mut out, "FF 05 17 03 01 01 01", t);
        answer(&mut q, &mut out, "FF 05 17 03 02 00 00", t);
        out.take_sent();
        q.set_noise_at(NoiseMode::NoiseCancellation, t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 05 17 03 01 01 01")]);
        // Transparency level 0 is written as the earbuds report it (once
        // the wait after the write is over: reported meanwhile, it would be
        // passed over)
        answer(&mut q, &mut out, "FF 05 17 03 03 02 00", t + CONFIRM_WAIT);
        out.take_sent();
        q.set_noise_at(NoiseMode::Transparency, t + CONFIRM_WAIT, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 05 17 03 03 02 00")]);
    }

    #[test]
    fn a_noise_write_shows_once_the_earbuds_report_it() {
        let t = Instant::now();
        let (mut q, mut out, _) = started(0x5D45, t);
        answer(&mut q, &mut out, "FF 05 17 03 01 03 02", t);
        answer(&mut q, &mut out, "FF 05 2F 03 50 50 00", t);
        answer(&mut q, &mut out, "FF 13 22 11 FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02", t);
        q.set_noise_at(NoiseMode::Off, t, &mut out);
        out.take_sent();
        // The mode before, then the result item: passed over
        answer(&mut q, &mut out, "FF 05 17 03 01 03 02 FF 03 28 01 00", t + Duration::from_millis(200));
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The echo of the write: shown
        answer(&mut q, &mut out, "FF 05 17 03 02 00 00", t + Duration::from_millis(400));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(q.noise_asked.is_none());
        // No echo: read back after 2.5 s, given up when that stays silent
        let t2 = t + Duration::from_secs(5);
        q.set_noise_at(NoiseMode::Transparency, t2, &mut out);
        out.take_sent();
        assert_eq!(q.deadline(), Some(t2 + CONFIRM_WAIT));
        q.timer_at(t2 + CONFIRM_WAIT, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 03 FE 01 17")]);
        q.timer_at(t2 + CONFIRM_WAIT + ANSWER_TIMEOUT, &mut out);
        assert!(q.noise_asked.is_none());
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // A read-back of another mode after the wait: what the earbuds say
        let t3 = t2 + Duration::from_secs(10);
        q.set_noise_at(NoiseMode::Adaptive, t3, &mut out);
        q.timer_at(t3 + CONFIRM_WAIT, &mut out);
        out.take_sent();
        answer(&mut q, &mut out, "FF 05 17 03 03 01 04", t3 + CONFIRM_WAIT + Duration::from_millis(100));
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(q.noise_asked.is_none());
    }

    #[test]
    fn the_equalizer_as_read_and_written() {
        // Index FF, master -3.00 dB; 31 Hz +3.00 dB Q 1.00 peaking; 1000 Hz
        // -2.50 dB Q 1.41 peaking
        let value = hex("FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02");
        let eq = Curve::parse(&value).unwrap();
        assert_eq!(eq.index, 0xFF);
        assert_eq!(eq.slots[0], Slot { hz: 31, gain: 300, q: 100, kind: 2 });
        assert_eq!(eq.slots[1], Slot { hz: 1000, gain: -250, q: 141, kind: 2 });
        let s = eq.status();
        assert_eq!(s.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [31, 1000]);
        assert_eq!(s.gains, [30, -25]);
        assert!(s.presets.is_empty() && s.preset.is_none());
        // The same curve written back is the example frame
        let frame = request(EQ, &eq.custom(&[30, -25]).unwrap()).unwrap();
        assert_eq!(frame, hex("FF 13 22 11 FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02"));
        // New gains: clamped, master minus the highest, 0 when none is above
        let v = eq.custom(&[90, -10]).unwrap();
        assert_eq!(&v[..3], &[0xFF, 0xA8, 0xFD]);
        assert_eq!(i16::from_le_bytes([v[5], v[6]]), 600);
        let v = eq.custom(&[-10, -20]).unwrap();
        assert_eq!(&v[1..3], &[0, 0]);
        assert_eq!(eq.custom(&[0]), None);
        // Bands out of order and an empty slot: shown low to high, the empty
        // one written back as read
        let value = hex("06 00 00 DC 00 00 00 46 00 04 00 00 00 00 00 00 FF 1E 00 64 00 46 00 04");
        let eq = Curve::parse(&value).unwrap();
        assert_eq!(eq.status().bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [30, 220]);
        assert_eq!(eq.status().gains, [10, 0]);
        let v = eq.custom(&[20, 30]).unwrap();
        assert_eq!(&v[3..10], &hex("DC 00 2C 01 46 00 04")[..]);
        assert_eq!(&v[10..17], &hex("00 00 00 00 00 00 FF")[..]);
        assert_eq!(&v[17..24], &hex("1E 00 C8 00 46 00 04")[..]);
        // Malformed and truncated: none
        for bad in ["", "FF", "FF D4 FE", "FF D4 FE 1F 00 2C 01 64 00", "FF 00 00 00 00 00 00 00 00 FF"] {
            assert_eq!(Curve::parse(&hex(bad)), None, "{bad}");
        }
        assert_eq!(Curve::parse(&[0; 3 + 21 * EQ_SLOT]), None);
    }

    #[test]
    fn an_equalizer_write_shows_once_confirmed() {
        let t = Instant::now();
        let (mut q, mut out, _) = started(0x5D45, t);
        answer(&mut q, &mut out, "FF 05 17 03 02 00 00", t);
        answer(&mut q, &mut out, "FF 05 2F 03 50 50 00", t);
        answer(&mut q, &mut out, "FF 13 22 11 FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02", t);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, -25]);
        q.set_eq_at(&[0, 10], t, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(&sent[0][..4], &[0xFF, 0x13, EQ, 0x11]);
        // Still the old curve until the earbuds report the new one
        answer(&mut q, &mut out, "FF 13 22 11 FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02", t);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, -25]);
        let echo = sent[0][2..].to_vec();
        let mut frame = vec![0xFF, 0x13];
        frame.extend(echo);
        q.received_at(&frame, t + Duration::from_millis(300), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0, 10]);
        assert!(q.eq_asked.is_none());
        // Not echoed: read back, given up when silent
        q.set_eq_at(&[10, 10], t + Duration::from_secs(1), &mut out);
        out.take_sent();
        q.timer_at(t + Duration::from_secs(1) + CONFIRM_WAIT, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 03 FE 01 22")]);
        q.timer_at(t + Duration::from_secs(1) + CONFIRM_WAIT + ANSWER_TIMEOUT, &mut out);
        assert!(q.eq_asked.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0, 10]);
        // No curve read: nothing written
        let (mut q, mut out, _) = started(0x5D45, t);
        q.set_eq_at(&[0, 10], t, &mut out);
        assert!(out.take_sent().iter().all(|f| f[2] == READ));
    }

    #[test]
    fn every_frame_a_session_sends_is_a_read_or_a_setting_asked_for() {
        let t = Instant::now();
        let (mut q, mut out, mut sent) = started(0x5D45, t);
        sent.extend(answer(&mut q, &mut out, "FF 05 17 03 01 03 02", t));
        sent.extend(answer(&mut q, &mut out, "FF 05 2F 03 50 50 00", t));
        sent.extend(answer(&mut q, &mut out, "FF 13 22 11 FF D4 FE 1F 00 2C 01 64 00 02 E8 03 06 FF 8D 00 02", t));
        // Unasked reports of other items change nothing and send nothing
        sent.extend(answer(&mut q, &mut out, "FF 03 24 01 01 FF 05 2C 03 01 01 01 FF 03 23 01 01", t));
        for i in 1..=5 {
            q.timer_at(t + BATTERY_EVERY * i, &mut out);
            sent.extend(out.take_sent());
        }
        assert!(sent.iter().all(|f| f[2] == READ && READS.contains(&f[4])), "{sent:02X?}");
    }

    #[test]
    fn the_model_found_reaches_the_protocol_of_that_thread() {
        let advertised = Place::GattAdvertised(PLACE);
        FOUND_MODEL.with(|m| m.set(Some(0x5D45)));
        let mut q = Qcy::new();
        q.opened(&advertised);
        assert_eq!(q.model, Some(0x5D45));
        // Taken: the next link's protocol does not get it again
        let mut q = Qcy::new();
        q.opened(&advertised);
        assert_eq!(q.model, None);
        // The place's log form has no address
        assert_eq!(format!("{advertised:?}"), "GattAdvertised(LE service A001 at its advertised address)");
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
