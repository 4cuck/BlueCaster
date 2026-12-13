//! realme earbuds' noise control and each bud's battery, over the control
//! service their app uses. The protocol is the one OPPO's earbuds speak
//! ([`super::oppo`] frames and cuts its packets).
//!
//! realme's earbuds are found by realme's own service or by OPPO's, which
//! OPPO's and OnePlus' earbuds list too. So everything that depends on the
//! model waits for the product id the earbuds report: realme's settings
//! (their noise levels, equalizer presets and multipoint) only on a realme
//! product listed here, and on OPPO's and OnePlus' later models only their
//! own noise modes. Any other product gets the batteries only: the same
//! noise value means another mode on older OPPO and OnePlus models.
//!
//! The earbuds' capabilities say whether they have noise control and a
//! battery read. realme's models have one, three or four levels of noise
//! cancellation, so the modes come from the product id. A known product's
//! modes are offered once the mode reads back. Noise Cancellation is written
//! at the strongest level the product has; a level the earbuds say they
//! lack is followed by the next, and a mode the earbuds lack is dropped.
//! OPPO's and OnePlus' later models read their mode in two bytes and write
//! it in one, with values of their own; Noise Cancellation is written at the
//! level they used last. A write's answer means "taken", not "done", so the
//! mode shown is always the one read back (twice: the earbuds apply a
//! setting about a second after taking it). No notice of a change made on
//! the earbuds is asked for, so the mode and batteries are read again now
//! and then.
//!
//! The channel is opened on OPPO's service first, then on its other one.
//! Many realme models answer on the serial port service only, so when the
//! capabilities read goes unanswered, after a few pauses, the next place is
//! tried. The serial port is a place only on earbuds whose SDP records list
//! one of OPPO's services: on other earbuds it may carry another protocol.
//! The earbuds' time request is answered, as their app does.
//!
//! Multipoint (the earbuds' dual connection) is offered on realme's products
//! when their feature read lists it, and like the noise mode is shown as
//! read back after a write.
//!
//! The equalizer's presets (read with 0x010F, written with 0x0406) are
//! offered when the capabilities list them, on realme's products other than
//! the two models whose presets have other ids. realme's four presets: 0
//! Nature Balance, 1 Bass Boost, 2 Clear Vocals, 3 Clear Bass. A higher id
//! is a preset the user made, shown as none. Such presets are not offered:
//! writing one replaces or renumbers the presets the user kept. A write is
//! read back; the earbuds also report a new preset themselves (0x0504),
//! which is shown at once.
//!
//! While another app controls the earbuds, its noise, battery and feature
//! reads are watched: the earbuds' answers show the mode (by its product's
//! values; a product not listed here whose id is realme's, by realme's;
//! none while the product is not seen), the batteries and multipoint. The
//! preset shows from the answers to its preset reads and from the earbuds'
//! reports, once its capabilities and product reads found realme's presets.
//! A write's answer shows nothing ("taken" only), nor does an answer to a
//! request not seen.
//!
//! Not tried with real earbuds yet.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, BudsStatus, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};
use super::oppo::{
    ANSWER, Answer, CAPABILITIES_READ, DUAL_CONNECTION, FEATURE_WRITE, FEATURES_READ, OWN_SERVICE, PRODUCT_READ,
    Packets, capability, feature, packet,
};

/// realme's company id as a 16-bit service; lists it, the Buds Air8 among
/// them
pub const SERVICE: &str = "000008a4-0000-1000-8000-00805f9b34fb";

/// OPPO's other service, listed by a few models instead of its own
const OTHER_SERVICE: &str = "00001107-d102-11e1-9b23-00025b00a5a5";
/// The serial port service most realme models use
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";

pub const CONTROL: Control = Control { places, protocol: |_| Box::new(Realme::new()) };

/// SDP records asked for while another query runs
const RECORDS_TRIES: usize = 5;
const RECORDS_RETRY: Duration = Duration::from_millis(500);

/// Where the channel is opened ([`places_of`] the device's SDP records)
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    for _ in 0..RECORDS_TRIES {
        match host.device_services(addr) {
            Ok(records) => return places_of(Some(&records)),
            Err(bt_host::ServicesError::Busy) => std::thread::sleep(RECORDS_RETRY),
            Err(e) => {
                tracing::info!("realme: SDP records not known ({e:?}), OPPO's services only");
                return places_of(None);
            }
        }
    }
    tracing::info!("realme: SDP records not known, OPPO's services only");
    places_of(None)
}

/// OPPO's two services, then the serial port, but the serial port only when
/// the records list one of OPPO's services: on other earbuds it may carry
/// another protocol
fn places_of(records: Option<&[bt_host::SdpRecord]>) -> Vec<Place> {
    let listed = |service: &str| {
        records.is_some_and(|r| r.iter().flat_map(|r| &r.classes).any(|c| c.eq_ignore_ascii_case(service)))
    };
    let mut places = vec![Place::Service(OWN_SERVICE), Place::Service(OTHER_SERVICE)];
    if listed(OWN_SERVICE) || listed(OTHER_SERVICE) {
        places.push(Place::Service(SERIAL_PORT));
    }
    places
}

const BATTERY_READ: u16 = 0x0106;
const NOISE_READ: u16 = 0x010C;
const NOISE_WRITE: u16 = 0x0404;
/// What the noise read and write start with
const NOISE_KIND: [u8; 2] = [1, 1];
/// The features read asking for dual connection only: count, id
const MULTIPOINT_READ: [u8; 2] = [1, DUAL_CONNECTION];
/// The earbuds asking for the time. Some models of OPPO's protocol drop the
/// link when it goes unanswered.
const TIME_REQUEST: u16 = 0x0500;
/// The equalizer preset: read, written, and reported by the earbuds when it
/// changes
const EQ_READ: u16 = 0x010F;
const EQ_WRITE: u16 = 0x0406;
const EQ_REPORT: u16 = 0x0504;
/// realme's presets by id, as realme's app names them
const EQ_PRESETS: [&str; 4] = ["Nature Balance", "Bass Boost", "Clear Vocals", "Clear Bass"];
/// Products whose presets have other ids (Buds T110, Buds T01)
const OTHER_PRESETS: [u32; 2] = [0x062812, 0x064412];

// Bits of the capabilities read
const CAN_READ_BATTERY: usize = 1;
const HAS_NOISE_CONTROL: usize = 8;
const HAS_EQ_PRESETS: usize = 10;

// The earbuds' noise modes
const OFF: u8 = 0x01;
const TRANSPARENCY: u8 = 0x02;
const LIGHT: u8 = 0x04;
const DEEP: u8 = 0x08;
const MEDIUM: u8 = 0x10;
const SMART: u8 = 0x20;

// Write answers
const NO_SUCH_MODE: u8 = 0x01;
/// A feature write refused for now
const NOT_NOW: u8 = 0x02;
const NOT_WORN: u8 = 0x0E;

/// From the channel's open to the first request
const OPEN_SETTLE: Duration = Duration::from_millis(300);
/// Between requests
const REQUEST_GAP: Duration = Duration::from_millis(200);
/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(3500);
/// When the capabilities read went unanswered twice: the pauses before it is
/// read again, as the earbuds may take a while to settle once connected.
/// Then nothing of realme's answers at this place.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From a write taken to its read-backs: the earbuds apply a setting about a
/// second after taking it, so the first may still show the old one
const READ_BACKS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// Noise reads in a row gone unanswered, before any answered, that end noise
/// control
const NOISE_MISSES: u8 = 3;
/// The values written for Noise Cancellation, strongest first, each only
/// where the product has it: one the earbuds say they lack is followed by the
/// next
const NC_VALUES: [u8; 3] = [DEEP, MEDIUM, LIGHT];
/// How often the product read is sent when no answer comes
const PRODUCT_TRIES: u8 = 2;
/// Between reads of the mode and batteries
const POLL: Duration = Duration::from_secs(20);
/// Another app's reads kept for their answers (more: the oldest goes)
const MAX_ASKED: usize = 16;

/// The noise values of realme's models, by how many levels of noise
/// cancellation they have
const ALL_LEVELS: &[u8] = &[OFF, TRANSPARENCY, DEEP, MEDIUM, LIGHT, SMART];
const NO_SMART: &[u8] = &[OFF, TRANSPARENCY, DEEP, MEDIUM, LIGHT];
const ONE_LEVEL: &[u8] = &[OFF, TRANSPARENCY, DEEP];

/// The noise values a product has. None: a product not known here, whose
/// values may mean other modes (OPPO's and OnePlus' earbuds use other
/// tables): nothing is offered or written.
fn noise_values(product: u32) -> Option<&'static [u8]> {
    match product {
        // Buds Air 5, Air 5 Pro, Air6, Air6 Pro, Air7, Air7 Pro, Air8, Air8
        // Pro, T500 Pro, N1 Pro, Wireless 5 ANC, Wireless 6 ANC
        0x062012 | 0x061C12 | 0x063412 | 0x063012 | 0x064812 | 0x064C12 | 0x066812 | 0x066C12 | 0x066452 | 0x063812
        | 0x051412 | 0x052052 => Some(ALL_LEVELS),
        // Buds T310, N1
        0x063C12 | 0x064012 => Some(NO_SMART),
        // Buds T300, T200, T200x, T500, Wireless 3
        0x062412 | 0x065452 | 0x065852 | 0x067052 | 0x050812 => Some(ONE_LEVEL),
        _ => None,
    }
}

/// realme's products, by the id the product read gives: those of
/// [`noise_values`] and the
/// models without noise control or whose levels are not known (Buds Air
/// 3S, T110, T01, Wireless 3 Neo, Wireless 6, Air 3, Air 3 Neo, Wireless 6
/// Neo, Clip, T100, T200 Lite, T500 Pro editions)
const REALME_PRODUCTS: [u32; 33] = [
    0x062012, 0x061C12, 0x063412, 0x063012, 0x064812, 0x064C12, 0x066812, 0x066C12, 0x066452, 0x063812, 0x051412,
    0x052052, 0x063C12, 0x064012, 0x062412, 0x065452, 0x065852, 0x067052, 0x050812, 0x061012, 0x062812, 0x064412,
    0x050C12, 0x051C52, 0x060812, 0x061812, 0x051812, 0x065C12, 0x060020, 0x061412, 0x065052, 0x067452, 0x067852,
];

/// Whether a product is realme's: only those get realme's settings
fn realme_product(product: u32) -> bool {
    REALME_PRODUCTS.contains(&product)
}

/// OnePlus' and OPPO's models that read their noise mode in two bytes:
/// OnePlus Buds 3, Buds Pro 2, Buds Pro 2R, Buds Pro 3, Buds Pro 4, Buds 4,
/// Nord Buds 3 Pro, Nord Buds 4, Nord Buds 4 Pro; OPPO Enco Air3 Pro. Their
/// older models use yet other values: none of those is written.
const TWO_BYTE_PRODUCTS: [u32; 10] =
    [0x063C14, 0x062014, 0x063414, 0x064014, 0x067814, 0x065414, 0x064414, 0x067014, 0x066814, 0x065C10];

// The values those models are written: one byte
const TWO_BYTE_OFF: u8 = 0x01;
/// Noise cancellation at the level used last
const TWO_BYTE_NC: u8 = 0x02;
const TWO_BYTE_TRANSPARENCY: u8 = 0x04;

/// The modes those models are offered, in realme's order
const TWO_BYTE_MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation];

/// The mode of a value those models read (two bytes, low byte first): off,
/// noise cancellation (any level), transparency (or its voice kind). Their
/// smart and adaptive values are not offered: none shown.
fn two_byte_mode(value: u16) -> Option<NoiseMode> {
    match value {
        0x0008 => Some(NoiseMode::Off),
        0x0002 | 0x0010 | 0x0020 | 0x0040 => Some(NoiseMode::NoiseCancellation),
        0x0100 | 0x0200 => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// How a product's noise mode is read and written
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Table {
    /// realme's: one byte, the values the product has
    Realme(&'static [u8]),
    /// OnePlus' and OPPO's later models ([`TWO_BYTE_PRODUCTS`])
    TwoByte,
}

/// A product's noise table; None: a product not known here, whose values
/// may mean other modes: nothing is offered or written
fn table(product: u32) -> Option<Table> {
    match noise_values(product) {
        Some(values) => Some(Table::Realme(values)),
        None => TWO_BYTE_PRODUCTS.contains(&product).then_some(Table::TwoByte),
    }
}

/// A noise read's value: one byte (realme's) or two
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    One(u8),
    Two(u16),
}

impl Table {
    /// The mode a value read stands for; a value in the other layout stands
    /// for none
    fn mode(self, value: Value) -> Option<NoiseMode> {
        match (self, value) {
            (Table::Realme(values), Value::One(v)) => mode_of(v, values),
            (Table::TwoByte, Value::Two(v)) => two_byte_mode(v),
            _ => None,
        }
    }

    /// The modes offered, in the order shown
    fn modes(self) -> Vec<NoiseMode> {
        match self {
            Table::Realme(values) => modes_of(values),
            Table::TwoByte => TWO_BYTE_MODES.to_vec(),
        }
    }

    /// The mode a value written asks for; None: not a value of the table
    fn written(self, value: u8) -> Option<NoiseMode> {
        match self {
            Table::Realme(values) => mode_of(value, values),
            Table::TwoByte => match value {
                TWO_BYTE_OFF => Some(NoiseMode::Off),
                TWO_BYTE_NC => Some(NoiseMode::NoiseCancellation),
                TWO_BYTE_TRANSPARENCY => Some(NoiseMode::Transparency),
                _ => None,
            },
        }
    }
}

/// Whether a product id not listed here looks realme's (its low byte): its
/// mode is shown by realme's values while another app reads it. One OPPO
/// product has that low byte too.
fn realme_id(product: u32) -> bool {
    matches!(product & 0xFF, 0x12 | 0x52) && product != 0x060412
}

/// The mode a value of the earbuds stands for among `values`; any level of
/// noise cancellation counts as Noise Cancellation
fn mode_of(value: u8, values: &[u8]) -> Option<NoiseMode> {
    if !values.contains(&value) {
        return None;
    }
    match value {
        OFF => Some(NoiseMode::Off),
        TRANSPARENCY => Some(NoiseMode::Transparency),
        LIGHT | DEEP | MEDIUM => Some(NoiseMode::NoiseCancellation),
        SMART => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

/// The modes `values` offer, in the order shown
fn modes_of(values: &[u8]) -> Vec<NoiseMode> {
    let mut modes: Vec<NoiseMode> = Vec::new();
    for &value in values {
        if let Some(mode) = mode_of(value, values)
            && !modes.contains(&mode)
        {
            modes.push(mode);
        }
    }
    modes
}

/// The value written for a mode other than Noise Cancellation (whose value
/// depends on the levels the earbuds have)
fn value_of(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Off => OFF,
        NoiseMode::Transparency => TRANSPARENCY,
        NoiseMode::NoiseCancellation => DEEP,
        NoiseMode::Adaptive => SMART,
    }
}

/// The value in a noise read's answer: status 0, the kind asked for, the
/// value in one byte (realme's) or two (OPPO's and OnePlus' later models,
/// low byte first). Some(None): read, but in another layout.
fn read_value(payload: &[u8]) -> Option<Option<Value>> {
    match payload {
        &[0, 1, 1, value] => Some(Some(Value::One(value))),
        &[0, 1, 1, low, high] => Some(Some(Value::Two(u16::from_le_bytes([low, high])))),
        [0, ..] => Some(None),
        _ => None,
    }
}

/// The earbuds' time request answered: the same sequence, status 0, the time
/// in Unix seconds (UTC)
fn time_answer(sequence: u8, unix_seconds: u32) -> Vec<u8> {
    let mut payload = vec![0];
    payload.extend(unix_seconds.to_le_bytes());
    packet(TIME_REQUEST | ANSWER, sequence, &payload)
}

fn unix_seconds() -> u32 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    u32::try_from(since.as_secs()).unwrap_or(u32::MAX)
}

/// The read-backs of a write taken at `now`
fn read_backs(now: Instant) -> Vec<Instant> {
    READ_BACKS.iter().map(|&d| now + d).collect()
}

/// Takes the read-backs due; whether one was
fn due(read_backs: &mut Vec<Instant>, now: Instant) -> bool {
    let before = read_backs.len();
    read_backs.retain(|&t| t > now);
    read_backs.len() < before
}

/// Multipoint from a features read's answer; None: not listed, or a value
/// other than off or on
fn read_multipoint(payload: &[u8]) -> Option<bool> {
    match feature(payload, DUAL_CONNECTION)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// One bud's or the case's battery; 0: not known (the case, while the buds
/// are out of it)
fn battery(raw: u8) -> Option<BudBattery> {
    (raw & 0x7F != 0).then_some(BudBattery { percent: (raw & 0x7F).min(100), charging: raw & 0x80 != 0 })
}

/// Left, right and case from a battery read's answer
fn read_batteries(payload: &[u8], status: &mut BudsStatus) -> bool {
    let [0, count, parts @ ..] = payload else { return false };
    let (mut left, mut right, mut case) = (None, None, None);
    for &[part, raw] in parts.as_chunks::<2>().0.iter().take(usize::from(*count)) {
        match part {
            1 => left = battery(raw),
            2 => right = battery(raw),
            3 => case = battery(raw),
            _ => {}
        }
    }
    (status.left, status.right, status.case) = (left, right, case);
    true
}

/// The product id in a product read's answer
fn read_product(payload: &[u8]) -> Option<u32> {
    match payload {
        &[0, low, middle, high] => Some(u32::from_le_bytes([low, middle, high, 0])),
        _ => None,
    }
}

/// Whether realme's four presets are those of `product`: realme's, and not
/// one of the two with other ids
fn presets_known(product: u32) -> bool {
    realme_product(product) && !OTHER_PRESETS.contains(&product)
}

/// The preset in force from a read's answer (status 0, the id). An id past
/// the four presets is the user's own preset: shown as none.
fn read_preset(payload: &[u8]) -> Option<Option<u32>> {
    match payload {
        &[0, id] => Some(preset_of(id)),
        _ => None,
    }
}

fn preset_of(id: u8) -> Option<u32> {
    (usize::from(id) < EQ_PRESETS.len()).then_some(u32::from(id))
}

/// The equalizer with `preset` in force: presets only, the user's own
/// preset is not offered (writing one replaces the presets the user kept)
fn eq_status(preset: Option<u32>) -> EqStatus {
    EqStatus { presets: EQ_PRESETS.map(str::to_owned).to_vec(), preset, ..EqStatus::default() }
}

/// A request waiting for its answer
struct Waiting {
    command: u16,
    sequence: u8,
    until: Instant,
}

/// A read another app sent the earbuds, its answer not seen yet
struct Asked {
    command: u16,
    sequence: u8,
    payload: Vec<u8>,
}

struct Realme {
    packets: Packets,
    /// Another app's channel, each way: to the earbuds, from them
    app_packets: Packets,
    buds_packets: Packets,
    /// Another app's reads waiting for their answers
    asked: VecDeque<Asked>,
    sequence: u8,
    /// Requests not sent yet: command and payload
    queue: VecDeque<(u16, Vec<u8>)>,
    waiting: Option<Waiting>,
    /// No request before this
    next_send: Instant,
    capabilities_tries: u8,
    /// The capabilities read's rounds after a pause ([`SETTLE_AGAIN`])
    rounds: u8,
    /// Something of the protocol came on the channel
    heard: bool,
    /// The capabilities read went unanswered through every pause and nothing
    /// else came: not realme's place
    silent: bool,
    noise: bool,
    /// Noise reads gone unanswered in a row
    noise_misses: u8,
    product_tries: u8,
    /// The product's noise table, once its id is read and known
    table: Option<Table>,
    /// [`NC_VALUES`] from this one on are not refused yet
    nc_from: usize,
    batteries: bool,
    /// The earbuds listed dual connection in their features
    multipoint: bool,
    /// The mode and value of the write waiting for its answer
    writing: Option<(NoiseMode, u8)>,
    /// Multipoint as the write waiting for its answer asks for it
    writing_multipoint: Option<bool>,
    read_back: Vec<Instant>,
    multipoint_read_back: Vec<Instant>,
    poll: Option<Instant>,
    /// The capabilities read went unanswered: nothing more is asked
    given_up: bool,
    /// The capabilities list the presets
    eq_capable: bool,
    /// The presets are offered: listed, and the product's ids are realme's
    eq: bool,
    /// The preset of the write waiting for its answer
    writing_eq: Option<u8>,
    eq_read_back: Vec<Instant>,
    /// What another app's reads found: the presets listed, the product
    app_eq_capable: bool,
    app_product: Option<u32>,
}

impl Realme {
    fn new() -> Realme {
        Realme {
            packets: Packets::default(),
            app_packets: Packets::default(),
            buds_packets: Packets::default(),
            asked: VecDeque::new(),
            sequence: 0,
            queue: VecDeque::new(),
            waiting: None,
            next_send: Instant::now(),
            capabilities_tries: 0,
            rounds: 0,
            heard: false,
            silent: false,
            noise: false,
            noise_misses: 0,
            product_tries: 0,
            table: None,
            nc_from: 0,
            batteries: false,
            multipoint: false,
            writing: None,
            writing_multipoint: None,
            read_back: Vec::new(),
            multipoint_read_back: Vec::new(),
            poll: None,
            given_up: false,
            eq_capable: false,
            eq: false,
            writing_eq: None,
            eq_read_back: Vec::new(),
            app_eq_capable: false,
            app_product: None,
        }
    }

    fn ask(&mut self, command: u16, payload: &[u8]) {
        if !self.queue.iter().any(|(c, p)| *c == command && p == payload) {
            self.queue.push_back((command, payload.to_vec()));
        }
    }

    /// No product known: the noise mode is neither read nor written
    fn no_noise_control(&mut self) {
        self.noise = false;
        self.queue.retain(|(c, _)| *c != NOISE_READ);
    }

    fn start(&mut self, now: Instant) {
        self.next_send = now + OPEN_SETTLE;
        self.ask(CAPABILITIES_READ, &[]);
        self.ask(PRODUCT_READ, &[]);
    }

    /// The reads of a poll or a read-back
    fn ask_reads(&mut self) {
        if self.noise {
            self.ask(NOISE_READ, &NOISE_KIND);
        }
        if self.batteries {
            self.ask(BATTERY_READ, &[]);
        }
        if self.multipoint {
            self.ask(FEATURES_READ, &MULTIPOINT_READ);
        }
        if self.eq {
            self.ask(EQ_READ, &[]);
        }
    }

    /// The next request, when one is due
    fn send_due(&mut self, now: Instant, sent: &mut Vec<Vec<u8>>) {
        if self.waiting.is_some() || now < self.next_send {
            return;
        }
        let Some((command, payload)) = self.queue.pop_front() else { return };
        self.sequence = self.sequence.wrapping_add(1);
        if command == NOISE_WRITE {
            self.writing = payload.get(2).and_then(|&v| Some((self.table?.written(v)?, v)));
        }
        if command == FEATURE_WRITE {
            self.writing_multipoint = payload.get(1).map(|&v| v == 1);
        }
        if command == EQ_WRITE {
            self.writing_eq = payload.first().copied();
        }
        sent.push(packet(command, self.sequence, &payload));
        self.waiting = Some(Waiting { command, sequence: self.sequence, until: now + ANSWER_TIMEOUT });
    }

    fn deadline(&self) -> Option<Instant> {
        let send = match &self.waiting {
            Some(w) => Some(w.until),
            None => (!self.queue.is_empty()).then_some(self.next_send),
        };
        [send, self.poll]
            .into_iter()
            .flatten()
            .chain(self.read_back.iter().chain(&self.multipoint_read_back).chain(&self.eq_read_back).copied())
            .min()
    }

    fn timer(&mut self, now: Instant, status: &mut BudsStatus, sent: &mut Vec<Vec<u8>>) {
        if let Some(w) = self.waiting.take_if(|w| w.until <= now) {
            tracing::info!("realme: no answer to {:04X}", w.command);
            self.next_send = now;
            if w.command == NOISE_WRITE {
                self.writing = None;
            }
            if w.command == FEATURE_WRITE {
                self.writing_multipoint = None;
            }
            if w.command == EQ_WRITE {
                self.writing_eq = None;
            }
            if w.command == CAPABILITIES_READ {
                self.capabilities_tries += 1;
                if self.capabilities_tries < 2 {
                    self.queue.push_front((CAPABILITIES_READ, Vec::new()));
                } else if let Some(&pause) = SETTLE_AGAIN.get(usize::from(self.rounds)) {
                    // Read again after a pause; nothing else is sent before
                    self.rounds += 1;
                    tracing::info!(
                        "realme: no answer to the capabilities read yet, reading it again in {} s",
                        pause.as_secs()
                    );
                    self.queue.push_front((CAPABILITIES_READ, Vec::new()));
                    self.next_send = now + pause;
                } else {
                    tracing::info!("realme: no answer from the earbuds here, no noise control");
                    self.queue.clear();
                    self.given_up = true;
                    self.silent = !self.heard;
                }
            }
            if w.command == PRODUCT_READ {
                self.product_tries += 1;
                if self.product_tries < PRODUCT_TRIES {
                    self.queue.push_front((PRODUCT_READ, Vec::new()));
                } else {
                    tracing::info!("realme: product not read, no noise control");
                    self.no_noise_control();
                }
            }
            if w.command == NOISE_READ && status.noise_modes.is_empty() {
                self.noise_misses += 1;
                if self.noise_misses < NOISE_MISSES {
                    self.ask(NOISE_READ, &NOISE_KIND);
                } else {
                    tracing::info!("realme: the noise mode does not read, no noise control");
                    self.noise = false;
                }
            }
        }
        if due(&mut self.read_back, now) {
            self.ask(NOISE_READ, &NOISE_KIND);
        }
        if due(&mut self.multipoint_read_back, now) {
            self.ask(FEATURES_READ, &MULTIPOINT_READ);
        }
        if due(&mut self.eq_read_back, now) {
            self.ask(EQ_READ, &[]);
        }
        if self.poll.is_some_and(|t| t <= now) {
            self.poll = Some(now + POLL);
            if self.queue.is_empty() {
                self.ask_reads();
            }
        }
        self.send_due(now, sent);
    }

    fn received(&mut self, data: &[u8], now: Instant, status: &mut BudsStatus, sent: &mut Vec<Vec<u8>>) {
        for answer in self.packets.feed(data) {
            self.heard = true;
            // Answered at once, between requests or not
            if answer.command == TIME_REQUEST {
                tracing::debug!("realme: the earbuds ask for the time");
                sent.push(time_answer(answer.sequence, unix_seconds()));
                continue;
            }
            self.answer(answer, now, status);
        }
        self.send_due(now, sent);
    }

    fn answer(&mut self, answer: Answer, now: Instant, status: &mut BudsStatus) {
        if answer.command == EQ_REPORT {
            if self.eq
                && let &[id] = &answer.payload[..]
            {
                self.eq_shown(preset_of(id), status);
            }
            return;
        }
        // The answer to the request in flight, known by its command: only one
        // is ever in flight, and a few models answer with a sequence of
        // their own
        let matches = self.waiting.as_ref().is_some_and(|w| answer.command == w.command | ANSWER);
        // A late answer to the capabilities read, while it waits to be sent
        // again after a pause
        let late = self.waiting.is_none()
            && answer.command == CAPABILITIES_READ | ANSWER
            && self.queue.front().is_some_and(|(c, _)| *c == CAPABILITIES_READ);
        if late {
            self.queue.pop_front();
        } else if !matches {
            return;
        }
        if let Some(w) = &self.waiting
            && w.sequence != answer.sequence
        {
            tracing::debug!(
                "realme: answer to {:04X} with sequence {:02X}, sent {:02X}",
                w.command,
                answer.sequence,
                w.sequence
            );
        }
        let command = answer.command & !ANSWER;
        self.waiting = None;
        self.next_send = now + REQUEST_GAP;
        let payload = answer.payload;
        match command {
            CAPABILITIES_READ if payload.first() == Some(&0) => {
                self.noise = capability(&payload, HAS_NOISE_CONTROL);
                self.batteries = capability(&payload, CAN_READ_BATTERY);
                self.eq_capable = capability(&payload, HAS_EQ_PRESETS);
                tracing::info!("realme: noise control {}, battery read {}", self.noise, self.batteries);
                // The product read, already asked, comes first: the noise
                // read goes only to a product known
                self.ask_reads();
                if self.noise || self.batteries {
                    self.poll = Some(now + POLL);
                }
            }
            CAPABILITIES_READ => {
                tracing::info!("realme: capabilities not read ({:02X?})", payload.first());
                self.queue.clear();
                self.given_up = true;
            }
            PRODUCT_READ => {
                if let Some(product) = read_product(&payload) {
                    self.table = table(product);
                    let realme = realme_product(product);
                    tracing::info!(
                        "realme: product {product:06X} ({}), noise values known {}",
                        if realme { "realme's" } else { "not realme's" },
                        self.table.is_some()
                    );
                    if self.table.is_none() {
                        self.no_noise_control();
                    }
                    // realme's settings only on realme's products. Last:
                    // whether the earbuds have dual connection at all
                    if realme {
                        self.ask(FEATURES_READ, &MULTIPOINT_READ);
                    }
                    // The capabilities come first
                    if self.eq_capable && presets_known(product) {
                        self.eq = true;
                        self.ask(EQ_READ, &[]);
                        if self.poll.is_none() {
                            self.poll = Some(now + POLL);
                        }
                    }
                } else {
                    tracing::info!("realme: product not read ({payload:02X?}), no noise control");
                    self.no_noise_control();
                }
            }
            EQ_READ => match read_preset(&payload) {
                Some(preset) => self.eq_shown(preset, status),
                None => tracing::info!("realme: equalizer preset not read ({payload:02X?})"),
            },
            EQ_WRITE => self.eq_written(&payload, now),
            NOISE_READ => self.noise_read(&payload, status),
            NOISE_WRITE => self.noise_written(&payload, now, status),
            FEATURES_READ => self.multipoint_read(&payload, now, status),
            FEATURE_WRITE => self.multipoint_written(&payload, now, status),
            BATTERY_READ if !read_batteries(&payload, status) => {
                tracing::debug!("realme: battery read {payload:02X?}");
            }
            _ => {}
        }
    }

    fn noise_read(&mut self, payload: &[u8], status: &mut BudsStatus) {
        self.noise_misses = 0;
        let Some(value) = read_value(payload) else {
            tracing::info!("realme: noise mode not read ({payload:02X?})");
            return;
        };
        // A product not known: its values may mean other modes
        let Some(table) = self.table else {
            tracing::info!("realme: noise read {payload:02X?}, product not known, no noise control");
            self.noise = false;
            return;
        };
        let first = status.noise_modes.is_empty();
        if first {
            status.noise_modes = table.modes();
        }
        // Read, but not a mode known: the modes stay offered, none shown
        let Some(mode) = value.and_then(|v| table.mode(v)) else {
            if first || status.noise.is_some() {
                tracing::info!("realme: noise mode not known ({payload:02X?})");
            }
            status.noise = None;
            return;
        };
        if status.noise != Some(mode) {
            tracing::info!("realme: noise mode {mode:?}");
        }
        status.noise = Some(mode);
    }

    fn noise_written(&mut self, payload: &[u8], now: Instant, status: &mut BudsStatus) {
        let Some((mode, written)) = self.writing.take() else { return };
        // Another level of noise cancellation the product has: a write of
        // its own
        let mut next = None;
        if payload.first() == Some(&NO_SUCH_MODE)
            && matches!(self.table, Some(Table::Realme(_)))
            && let Some(i) = NC_VALUES.iter().position(|&v| v == written)
        {
            self.nc_from = self.nc_from.max(i + 1);
            next = self.nc_value();
        }
        match (payload.first(), next) {
            (Some(0), _) => {
                tracing::info!("realme: {mode:?} taken, read back");
                self.read_back = read_backs(now);
            }
            (Some(&NO_SUCH_MODE), Some(value)) => {
                if !self.queue.iter().any(|(c, _)| *c == NOISE_WRITE) {
                    tracing::info!("realme: the earbuds have no noise cancellation {written:02X}, writing {value:02X}");
                    self.queue.push_back((NOISE_WRITE, [&NOISE_KIND[..], &[value]].concat()));
                }
            }
            (Some(&NO_SUCH_MODE), None) => {
                tracing::info!("realme: the earbuds have no {mode:?}");
                status.noise_modes.retain(|&m| m != mode);
            }
            (Some(&NOT_WORN), _) => tracing::info!("realme: {mode:?} refused, the earbuds are not worn"),
            (other, _) => tracing::info!("realme: {mode:?} refused ({other:02X?})"),
        }
    }

    fn eq_shown(&mut self, preset: Option<u32>, status: &mut BudsStatus) {
        if status.eq.as_ref().is_none_or(|e| e.preset != preset) {
            tracing::info!("realme: equalizer preset {preset:?}");
        }
        status.eq = Some(eq_status(preset));
    }

    fn eq_written(&mut self, payload: &[u8], now: Instant) {
        let Some(id) = self.writing_eq.take() else { return };
        match payload.first() {
            Some(0) => {
                tracing::info!("realme: equalizer preset {id} taken, read back");
                self.eq_read_back = read_backs(now);
            }
            Some(&NOT_WORN) => tracing::info!("realme: equalizer preset {id} refused, the earbuds are not worn"),
            other => tracing::info!("realme: equalizer preset {id} refused ({other:02X?})"),
        }
    }

    fn multipoint_read(&mut self, payload: &[u8], now: Instant, status: &mut BudsStatus) {
        if payload.first() != Some(&0) {
            tracing::info!("realme: features not read ({:02X?})", payload.first());
            return;
        }
        let on = read_multipoint(payload);
        if on != status.multipoint {
            tracing::info!("realme: multipoint {on:?}");
        }
        self.multipoint = on.is_some();
        status.multipoint = on;
        if self.multipoint && self.poll.is_none() {
            self.poll = Some(now + POLL);
        }
    }

    fn multipoint_written(&mut self, payload: &[u8], now: Instant, status: &mut BudsStatus) {
        let Some(on) = self.writing_multipoint.take() else { return };
        match payload.first() {
            Some(0) => {
                tracing::info!("realme: multipoint {on} taken, read back");
                self.multipoint_read_back = read_backs(now);
            }
            Some(&NO_SUCH_MODE) => {
                tracing::info!("realme: the earbuds have no multipoint");
                self.multipoint = false;
                status.multipoint = None;
            }
            Some(&NOT_NOW) => tracing::info!("realme: multipoint {on} refused for now"),
            other => tracing::info!("realme: multipoint {on} refused ({other:02X?})"),
        }
    }

    /// Another app's traffic: its reads are kept, and the earbuds' answers
    /// to them read. Nothing else is placed.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, status: &mut BudsStatus) {
        if !from_earbuds {
            for request in self.app_packets.feed(data) {
                if matches!(
                    request.command,
                    NOISE_READ | BATTERY_READ | FEATURES_READ | CAPABILITIES_READ | PRODUCT_READ | EQ_READ
                ) {
                    if self.asked.len() == MAX_ASKED {
                        self.asked.pop_front();
                    }
                    let Answer { command, sequence, payload } = request;
                    self.asked.push_back(Asked { command, sequence, payload });
                }
            }
            return;
        }
        for answer in self.buds_packets.feed(data) {
            // The earbuds report a new preset
            if answer.command == EQ_REPORT
                && self.app_eq()
                && let &[id] = &answer.payload[..]
            {
                status.eq = Some(eq_status(preset_of(id)));
                continue;
            }
            // Notifications and the earbuds' own requests are not placed
            if answer.command & ANSWER == 0 {
                continue;
            }
            let command = answer.command & !ANSWER;
            // The read of the same sequence, else the oldest of that command
            let Some(i) = self
                .asked
                .iter()
                .position(|a| a.command == command && a.sequence == answer.sequence)
                .or_else(|| self.asked.iter().position(|a| a.command == command))
            else {
                continue;
            };
            let Some(asked) = self.asked.remove(i) else { continue };
            match command {
                NOISE_READ if asked.payload == NOISE_KIND => {
                    if let Some(Some(value)) = read_value(&answer.payload)
                        && let Some(mode) = self.app_table().and_then(|t| t.mode(value))
                    {
                        if status.noise != Some(mode) {
                            tracing::info!("realme: another app reads noise mode {mode:?}");
                        }
                        status.noise = Some(mode);
                    }
                }
                BATTERY_READ => {
                    read_batteries(&answer.payload, status);
                }
                FEATURES_READ => {
                    if let Some(on) = read_multipoint(&answer.payload) {
                        if status.multipoint != Some(on) {
                            tracing::info!("realme: another app reads multipoint {on}");
                        }
                        status.multipoint = Some(on);
                    }
                }
                CAPABILITIES_READ if answer.payload.first() == Some(&0) => {
                    self.app_eq_capable = capability(&answer.payload, HAS_EQ_PRESETS);
                }
                PRODUCT_READ => self.app_product = read_product(&answer.payload),
                EQ_READ if self.app_eq() => {
                    if let Some(preset) = read_preset(&answer.payload) {
                        status.eq = Some(eq_status(preset));
                    }
                }
                _ => {}
            }
        }
    }

    /// The Noise Cancellation value to write: the strongest level the product
    /// has that the earbuds did not refuse
    fn nc_value(&self) -> Option<u8> {
        let Some(Table::Realme(values)) = self.table else { return None };
        NC_VALUES.iter().skip(self.nc_from).copied().find(|v| values.contains(v))
    }

    /// The table another app's noise reads are shown by: the product's,
    /// else realme's whole table for a product id that looks realme's. None
    /// while the product is not seen: OPPO's service finds OPPO's and
    /// OnePlus' earbuds too, whose older models use other values.
    fn app_table(&self) -> Option<Table> {
        let product = self.app_product?;
        table(product).or_else(|| realme_id(product).then_some(Table::Realme(ALL_LEVELS)))
    }

    /// Another app's reads found the presets listed and realme's ids
    fn app_eq(&self) -> bool {
        self.app_eq_capable && self.app_product.is_some_and(presets_known)
    }

    fn set_eq_preset(&mut self, preset: usize, now: Instant, sent: &mut Vec<Vec<u8>>) {
        let Some(id) = u8::try_from(preset).ok().filter(|&id| usize::from(id) < EQ_PRESETS.len()) else { return };
        if !self.eq || self.given_up {
            return;
        }
        self.queue.retain(|(c, _)| *c != EQ_WRITE);
        self.queue.push_back((EQ_WRITE, vec![id]));
        self.send_due(now, sent);
    }

    fn set_noise(&mut self, mode: NoiseMode, now: Instant, status: &BudsStatus, sent: &mut Vec<Vec<u8>>) {
        if !status.noise_modes.contains(&mode) || self.given_up {
            return;
        }
        let Some(table) = self.table else { return };
        let value = match (table, mode) {
            (Table::Realme(_), NoiseMode::NoiseCancellation) => {
                let Some(value) = self.nc_value() else { return };
                value
            }
            (Table::Realme(_), _) => value_of(mode),
            (Table::TwoByte, NoiseMode::Off) => TWO_BYTE_OFF,
            (Table::TwoByte, NoiseMode::NoiseCancellation) => TWO_BYTE_NC,
            (Table::TwoByte, NoiseMode::Transparency) => TWO_BYTE_TRANSPARENCY,
            (Table::TwoByte, NoiseMode::Adaptive) => return,
        };
        // Only values of the product's table are ever written
        if table.written(value) != Some(mode) {
            return;
        }
        self.queue.retain(|(c, _)| *c != NOISE_WRITE);
        self.queue.push_back((NOISE_WRITE, [&NOISE_KIND[..], &[value]].concat()));
        self.send_due(now, sent);
    }

    fn set_multipoint(&mut self, on: bool, now: Instant, sent: &mut Vec<Vec<u8>>) {
        if !self.multipoint || self.given_up {
            return;
        }
        self.queue.retain(|(c, _)| *c != FEATURE_WRITE);
        self.queue.push_back((FEATURE_WRITE, vec![DUAL_CONNECTION, u8::from(on)]));
        self.send_due(now, sent);
    }
}

/// Sends what a step asked for
fn send_all(sent: Vec<Vec<u8>>, out: &mut Out) {
    for frame in sent {
        out.send(frame);
    }
}

impl Protocol for Realme {
    fn name(&self) -> &'static str {
        "realme"
    }

    fn start(&mut self, _out: &mut Out) {
        Realme::start(self, Instant::now());
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let mut sent = Vec::new();
        Realme::received(self, data, Instant::now(), &mut out.status, &mut sent);
        send_all(sent, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::set_noise(self, mode, Instant::now(), &out.status, &mut sent);
        send_all(sent, out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::set_multipoint(self, on, Instant::now(), &mut sent);
        send_all(sent, out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::set_eq_preset(self, preset, Instant::now(), &mut sent);
        send_all(sent, out);
    }

    fn deadline(&self) -> Option<Instant> {
        Realme::deadline(self)
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::timer(self, now, &mut out.status, &mut sent);
        send_all(sent, out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        Realme::observe(self, data, from_earbuds, &mut out.status);
    }

    /// The capabilities read went unanswered through every pause, and
    /// nothing else of the protocol came
    fn wrong_place(&self) -> bool {
        self.silent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// An answer from the earbuds
    fn answer(command: u16, sequence: u8, payload: &[u8]) -> Vec<u8> {
        packet(command | ANSWER, sequence, payload)
    }

    /// Capabilities with noise control and the battery read
    const CAPS: [u8; 3] = [0, 0x02, 0x01];

    /// A run up to the mode read: the protocol, its status, the time
    fn running(mode: u8) -> (Realme, BudsStatus, Instant) {
        running_with(mode, &[0, 1, DUAL_CONNECTION, 1])
    }

    /// A run up to the features read, answered with `features`
    fn running_with(mode: u8, features: &[u8]) -> (Realme, BudsStatus, Instant) {
        running_on(T310, mode, features)
    }

    /// A run of `product` (low byte first) up to the features read
    fn running_on(product: [u8; 3], mode: u8, features: &[u8]) -> (Realme, BudsStatus, Instant) {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        r.timer(r.deadline().unwrap(), &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 07 00 00 00 01 01 00 00")]);
        sent.clear();
        let t = t + Duration::from_secs(1);
        r.received(&answer(CAPABILITIES_READ, 1, &CAPS), t, &mut s, &mut sent);
        assert!(sent.is_empty(), "the gap between requests");
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 07 00 00 03 01 02 00 00")]);
        sent.clear();
        r.received(&answer(PRODUCT_READ, 2, &[0, product[0], product[1], product[2]]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 3, &[1, 1])]);
        sent.clear();
        r.received(&answer(NOISE_READ, 3, &[0, 1, 1, mode]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 07 00 00 06 01 04 00 00")]);
        sent.clear();
        r.received(&answer(BATTERY_READ, 4, &hex("00 03 01 64 02 E4 03 00")), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 09 00 00 0D 01 05 02 00 01 11")]);
        r.received(&answer(FEATURES_READ, 5, features), t, &mut s, &mut sent);
        (r, s, t)
    }

    #[test]
    fn frames_as_the_earbuds_expect_them() {
        assert_eq!(
            packet(NOISE_WRITE, 6, &[1, 1, value_of(NoiseMode::Off)]),
            hex("AA 0A 00 00 04 04 06 03 00 01 01 01")
        );
        assert_eq!(packet(BATTERY_READ, 4, &[]), hex("AA 07 00 00 06 01 04 00 00"));
    }

    #[test]
    fn modes_and_batteries_read() {
        assert_eq!(read_value(&[0, 1, 1, DEEP]), Some(Some(Value::One(DEEP))));
        assert_eq!(read_value(&[0, 1, 1, 0x40]), Some(Some(Value::One(0x40))));
        assert_eq!(read_value(&[1]), None);
        assert_eq!(read_value(&[]), None);
        // OPPO's and OnePlus' two bytes, low byte first
        assert_eq!(read_value(&[0, 1, 1, 0x08, 0x00]), Some(Some(Value::Two(0x0008))));
        assert_eq!(read_value(&[0, 1, 1, 0x00, 0x01]), Some(Some(Value::Two(0x0100))));
        // Read, but in another layout: short, or longer
        assert_eq!(read_value(&[0, 1, 1, 1, 2, 3]), Some(None));
        assert_eq!(read_value(&[0, MEDIUM]), Some(None));
        assert_eq!(read_value(&[0]), Some(None));
        // A value means a mode only where the product has it
        assert_eq!(mode_of(DEEP, ONE_LEVEL), Some(NoiseMode::NoiseCancellation));
        assert_eq!(mode_of(MEDIUM, ONE_LEVEL), None);
        assert_eq!(mode_of(SMART, NO_SMART), None);
        assert_eq!(mode_of(SMART, ALL_LEVELS), Some(NoiseMode::Adaptive));
        assert_eq!(mode_of(0x40, ALL_LEVELS), None);
        assert_eq!(modes_of(ONE_LEVEL), [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation]);
        assert_eq!(
            modes_of(ALL_LEVELS),
            [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation, NoiseMode::Adaptive]
        );
        assert_eq!(noise_values(0x063C12), Some(NO_SMART));
        assert_eq!(noise_values(0x064C12), Some(ALL_LEVELS));
        assert_eq!(noise_values(0x065852), Some(ONE_LEVEL));
        // No noise control (Buds T110), OnePlus Buds 4, an id not known
        assert_eq!(noise_values(0x062812), None);
        assert_eq!(noise_values(0x065414), None);
        assert_eq!(noise_values(0x200005), None);
        let mut s = BudsStatus::default();
        assert!(read_batteries(&hex("00 03 01 64 02 E4 03 00"), &mut s));
        assert_eq!(s.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(s.case, None);
        assert!(!read_batteries(&[1], &mut s));
    }

    #[test]
    fn a_run_offers_modes_and_confirms_a_write_by_reading_back() {
        let (mut r, mut s, t) = running(OFF);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation]);
        assert_eq!(s.right, Some(BudBattery { percent: 100, charging: true }));

        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, DEEP])]);
        sent.clear();
        r.received(&answer(NOISE_WRITE, 6, &[0]), t, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::Off), "taken is not done");
        let at = r.deadline().unwrap();
        assert_eq!(at, t + READ_BACKS[0]);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 7, &[1, 1])]);
        sent.clear();
        // Not applied yet: the second read-back shows it
        r.received(&answer(NOISE_READ, 7, &[0, 1, 1, OFF]), at, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        let at = r.deadline().unwrap();
        assert_eq!(at, t + READ_BACKS[1]);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 8, &[1, 1])]);
        sent.clear();
        r.received(&answer(NOISE_READ, 8, &[0, 1, 1, DEEP]), at, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert!(r.read_back.is_empty());
        assert_eq!(r.deadline(), Some(t - Duration::from_secs(1) + POLL), "the poll only");
    }

    #[test]
    fn a_mode_the_earbuds_lack_is_dropped() {
        let (mut r, mut s, t) = running(TRANSPARENCY);
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, DEEP])]);
        // Each strength the earbuds lack is followed by the next, each written once
        for (sequence, next) in [(6, MEDIUM), (7, LIGHT)] {
            sent.clear();
            r.received(&answer(NOISE_WRITE, sequence, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
            assert!(s.noise_modes.contains(&NoiseMode::NoiseCancellation));
            r.timer(t + REQUEST_GAP, &mut s, &mut sent);
            assert_eq!(sent, [packet(NOISE_WRITE, sequence + 1, &[1, 1, next])]);
        }
        sent.clear();
        r.received(&answer(NOISE_WRITE, 8, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert!(sent.is_empty(), "no strength left");
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        // Not worn: refused this time, the mode stays offered
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::Off, t, &s, &mut sent);
        assert_eq!(sent.len(), 1);
        r.received(&answer(NOISE_WRITE, 9, &[NOT_WORN]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent.len(), 1, "never written again");
        assert!(s.noise_modes.contains(&NoiseMode::Off));
        assert!(r.read_back.is_empty());
    }

    #[test]
    fn a_strength_that_works_is_kept_and_a_refusal_otherwise_keeps_the_mode() {
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        r.received(&answer(NOISE_WRITE, 6, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        r.received(&answer(NOISE_WRITE, 7, &[0]), t, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, DEEP]), packet(NOISE_WRITE, 7, &[1, 1, MEDIUM])]);
        assert_eq!(r.read_back.len(), 2);
        // The next write of Noise Cancellation starts at the strength taken
        sent.clear();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::Off, t, &s, &mut sent);
        r.received(&answer(NOISE_WRITE, 8, &[0]), t, &mut s, &mut sent);
        let t = t + REQUEST_GAP;
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        assert_eq!(sent.last(), Some(&packet(NOISE_WRITE, 9, &[1, 1, MEDIUM])));
        // Refused for another reason: no other strength, still offered
        sent.clear();
        r.received(&answer(NOISE_WRITE, 9, &[NOT_WORN]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert!(sent.iter().all(|f| sent_request(f).0 != NOISE_WRITE));
        assert!(s.noise_modes.contains(&NoiseMode::NoiseCancellation));
    }

    #[test]
    fn adaptive_is_offered_where_the_product_has_it_and_a_poll_reads_a_button_change() {
        // The Buds T310 has no Smart: the value shows no mode
        let (_, s, _) = running(SMART);
        assert!(!s.noise_modes.contains(&NoiseMode::Adaptive));
        assert_eq!(s.noise, None);
        // The Buds Air7 Pro has it, offered while another mode is in force
        let (mut r, s, t) = running_on(AIR7_PRO, OFF, &[0, 1, DUAL_CONNECTION, 1]);
        assert_eq!(
            s.noise_modes,
            [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation, NoiseMode::Adaptive]
        );
        let mut sent = Vec::new();
        r.set_noise(NoiseMode::Adaptive, t + Duration::from_secs(1), &s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, SMART])]);
        let (mut r, mut s, t) = running_on(AIR7_PRO, SMART, &[0, 1, DUAL_CONNECTION, 1]);
        assert_eq!(s.noise, Some(NoiseMode::Adaptive));
        let mut sent = Vec::new();
        let at = r.deadline().unwrap();
        assert_eq!(at, t + POLL);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 6, &[1, 1])]);
        r.received(&answer(NOISE_READ, 6, &[0, 1, 1, TRANSPARENCY]), at, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        r.timer(t + OPEN_SETTLE, &mut s, &mut sent);
        let stream = [answer(0x0204, 0, &[5, 1]), answer(CAPABILITIES_READ, 1, &CAPS)].concat();
        r.received(&stream[..4], t, &mut s, &mut sent);
        assert!(r.waiting.is_some());
        r.received(&stream[4..], t, &mut s, &mut sent);
        assert!(r.waiting.is_none());
        assert!(r.noise && r.batteries);
    }

    /// Bytes of another app's channel, each way, fed in turns of `piece`
    /// bytes so that the two directions interleave
    fn watch(r: &mut Realme, s: &mut BudsStatus, app: &[u8], buds: &[u8], piece: usize) {
        let (mut a, mut b) = (app.chunks(piece), buds.chunks(piece));
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                return;
            }
            if let Some(x) = x {
                r.observe(x, false, s);
            }
            if let Some(y) = y {
                r.observe(y, true, s);
            }
        }
    }

    /// Another app reads the product id `id`, and the earbuds answer
    fn app_product(r: &mut Realme, s: &mut BudsStatus, id: [u8; 3]) {
        r.observe(&packet(PRODUCT_READ, 2, &[]), false, s);
        r.observe(&answer(PRODUCT_READ, 2, &[0, id[0], id[1], id[2]]), true, s);
    }

    #[test]
    fn another_apps_reads_show_the_mode_and_batteries() {
        let app = [
            hex("AA 07 00 00 03 01 02 00 00"),
            hex("AA 09 00 00 0C 01 03 02 00 01 01"),
            hex("AA 07 00 00 06 01 04 00 00"),
        ]
        .concat();
        let buds = [
            answer(PRODUCT_READ, 2, &[0, T310[0], T310[1], T310[2]]),
            answer(NOISE_READ, 3, &[0, 1, 1, DEEP]),
            answer(BATTERY_READ, 4, &hex("00 03 01 64 02 64 03 00")),
        ]
        .concat();
        for piece in [1, 3, 7, 64] {
            let mut r = Realme::new();
            let mut s = BudsStatus::default();
            watch(&mut r, &mut s, &app, &buds, piece);
            assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation), "pieces of {piece}");
            assert_eq!(s.left, Some(BudBattery { percent: 100, charging: false }));
            assert_eq!(s.case, None);
            assert!(s.noise_modes.is_empty());
        }
        // Nothing is sent while watching
        let mut out = Out::default();
        let mut r = Realme::new();
        Protocol::observe(&mut r, &app, false, &mut out);
        Protocol::observe(&mut r, &buds, true, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn a_write_shows_only_once_read_back() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        app_product(&mut r, &mut s, AIR7_PRO);
        r.observe(&packet(NOISE_READ, 1, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, OFF]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        r.observe(&hex("AA 0A 00 00 04 04 06 03 00 01 01 02"), false, &mut s);
        r.observe(&answer(NOISE_WRITE, 6, &[0]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Off), "taken is not done");
        // A notification is not placed
        r.observe(&answer(0x0204, 0, &[5, 1]), true, &mut s);
        r.observe(&packet(0x0204, 0, &[1, TRANSPARENCY]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        // The app's read-back, the sequence left at 0
        r.observe(&packet(NOISE_READ, 0, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 0, &[0, 1, 1, TRANSPARENCY]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        // A change made on the earbuds, seen by the app's next read
        r.observe(&packet(NOISE_READ, 0, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 0, &[0, 1, 1, SMART]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn an_answer_to_no_read_seen_shows_nothing() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, DEEP]), true, &mut s);
        r.observe(&answer(BATTERY_READ, 2, &hex("00 03 01 64 02 64 03 00")), true, &mut s);
        assert_eq!(s, BudsStatus::default());
        // A noise read of another kind: its answer is not the mode
        r.observe(&packet(NOISE_READ, 3, &[2, 1]), false, &mut s);
        r.observe(&answer(NOISE_READ, 3, &[0, 2, 1, DEEP]), true, &mut s);
        assert_eq!(s.noise, None);
        // Refused: nothing either
        r.observe(&packet(NOISE_READ, 4, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 4, &[1]), true, &mut s);
        assert_eq!(s, BudsStatus::default());
        // The answer from the wrong side is not one
        r.observe(&packet(NOISE_READ, 5, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 5, &[0, 1, 1, DEEP]), false, &mut s);
        assert_eq!(s.noise, None);
    }

    #[test]
    fn garbage_changes_nothing() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&packet(NOISE_READ, 1, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, TRANSPARENCY]), true, &mut s);
        let before = s.clone();
        r.observe(&packet(NOISE_READ, 2, &NOISE_KIND), false, &mut s);
        for data in [
            &b"AT+BRSF=1023\r\n"[..],
            &[0xAA, 0x05, 0x00, 0x00, 0x0C, 0x81, 0x02],
            &[0xAA, 0xFF, 0xFF, 0xFF, 0xFF],
            &[0xAA, 0x0A, 0x00, 0x00, 0x0C, 0x81, 0x02, 0x09, 0x00, 0x00],
            &[0x01, 0x02, 0x03],
        ] {
            r.observe(data, true, &mut s);
        }
        assert_eq!(s, before);

        // Any bytes, many of them frame starts: never a panic, never a list
        let mut x: u32 = 0x1234_5678;
        for _ in 0..20_000 {
            let mut data = Vec::new();
            for _ in 0..(x % 40) {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                data.push(if x.is_multiple_of(7) { 0xAA } else { x as u8 });
            }
            r.observe(&data, x.is_multiple_of(2), &mut s);
        }
        assert!(s.noise_modes.is_empty());
        assert!(r.asked.len() <= MAX_ASKED);
    }

    #[test]
    fn the_watcher_shows_the_mode_read_only() {
        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        w.feed(&packet(PRODUCT_READ, 2, &[]), false);
        w.feed(&answer(PRODUCT_READ, 2, &[0, T310[0], T310[1], T310[2]]), true);
        assert_eq!(w.feed(&packet(NOISE_READ, 1, &NOISE_KIND), false), None);
        let s = w.feed(&answer(NOISE_READ, 1, &[0, 1, 1, OFF]), true).unwrap();
        assert_eq!(s.noise, Some(NoiseMode::Off));
        assert!(s.read_only);
        assert!(s.noise_modes.is_empty());
    }

    #[test]
    fn multipoint_frames_and_reads() {
        assert_eq!(packet(FEATURE_WRITE, 0x0B, &[DUAL_CONNECTION, 1]), hex("AA 09 00 00 03 04 0B 02 00 11 01"));
        assert_eq!(packet(FEATURE_WRITE, 0x0C, &[DUAL_CONNECTION, 0]), hex("AA 09 00 00 03 04 0C 02 00 11 00"));
        let features = hex("00 08 05 00 04 00 0B 01 11 01 18 01 06 00 1B 00 1D 01");
        assert_eq!(read_multipoint(&features), Some(true));
        assert_eq!(read_multipoint(&[0, 1, DUAL_CONNECTION, 0]), Some(false));
        assert_eq!(read_multipoint(&[0, 1, 0x18, 1]), None);
        assert_eq!(read_multipoint(&[0, 1, DUAL_CONNECTION, 7]), None);
        assert_eq!(read_multipoint(&[1]), None);
    }

    #[test]
    fn multipoint_is_offered_and_shown_once_read_back() {
        let (mut r, mut s, t) = running(OFF);
        assert_eq!(s.multipoint, Some(true));
        assert_eq!(s.noise, Some(NoiseMode::Off), "noise control as before");
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        Realme::set_multipoint(&mut r, false, t, &mut sent);
        assert_eq!(sent, [packet(FEATURE_WRITE, 6, &[DUAL_CONNECTION, 0])]);
        sent.clear();
        r.received(&answer(FEATURE_WRITE, 6, &[0]), t, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(true), "taken is not done");
        let at = r.deadline().unwrap();
        assert_eq!(at, t + READ_BACKS[0]);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(FEATURES_READ, 7, &MULTIPOINT_READ)]);
        sent.clear();
        r.received(&answer(FEATURES_READ, 7, &[0, 1, DUAL_CONNECTION, 0]), at, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(false));

        // Taken without effect: the read-back shows the old value
        let t = at + Duration::from_secs(1);
        Realme::set_multipoint(&mut r, true, t, &mut sent);
        r.received(&answer(FEATURE_WRITE, 8, &[0]), t, &mut s, &mut sent);
        r.timer(t + READ_BACKS[0], &mut s, &mut sent);
        r.received(&answer(FEATURES_READ, 9, &[0, 1, DUAL_CONNECTION, 0]), t + READ_BACKS[0], &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(false));
        assert_eq!(sent.len(), 2);
    }

    #[test]
    fn a_refused_multipoint_write() {
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        // Refused for now: no read-back, still offered
        Realme::set_multipoint(&mut r, false, t, &mut sent);
        r.received(&answer(FEATURE_WRITE, 6, &[NOT_NOW]), t, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(true));
        assert!(r.multipoint_read_back.is_empty());
        // The earbuds lack the feature after all: no longer offered
        let t = t + Duration::from_secs(1);
        Realme::set_multipoint(&mut r, false, t, &mut sent);
        r.received(&answer(FEATURE_WRITE, 7, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
        assert_eq!(s.multipoint, None);
        Realme::set_multipoint(&mut r, true, t + Duration::from_secs(1), &mut sent);
        assert_eq!(sent.len(), 2, "nothing more is written");
    }

    #[test]
    fn earbuds_without_dual_connection_offer_no_multipoint() {
        for features in [&[0, 0][..], &[0, 1, 0x18, 1], &[1]] {
            let (mut r, mut s, t) = running_with(OFF, features);
            assert_eq!(s.multipoint, None);
            let mut sent = Vec::new();
            Realme::set_multipoint(&mut r, true, t + Duration::from_secs(1), &mut sent);
            assert!(sent.is_empty());
            // The poll reads noise and batteries only
            let at = r.deadline().unwrap();
            r.timer(at, &mut s, &mut sent);
            r.received(&answer(NOISE_READ, 6, &[0, 1, 1, OFF]), at, &mut s, &mut sent);
            r.timer(at + REQUEST_GAP, &mut s, &mut sent);
            r.received(&answer(BATTERY_READ, 7, &hex("00 03 01 64 02 64 03 00")), at, &mut s, &mut sent);
            r.timer(at + REQUEST_GAP * 2, &mut s, &mut sent);
            assert_eq!(sent, [packet(NOISE_READ, 6, &NOISE_KIND), packet(BATTERY_READ, 7, &[])]);
        }
    }

    #[test]
    fn a_poll_reads_multipoint_changed_elsewhere() {
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        let at = r.deadline().unwrap();
        assert_eq!(at, t + POLL);
        r.timer(at, &mut s, &mut sent);
        r.received(&answer(NOISE_READ, 6, &[0, 1, 1, OFF]), at, &mut s, &mut sent);
        r.timer(at + REQUEST_GAP, &mut s, &mut sent);
        r.received(&answer(BATTERY_READ, 7, &hex("00 03 01 64 02 64 03 00")), at, &mut s, &mut sent);
        r.timer(at + REQUEST_GAP * 2, &mut s, &mut sent);
        assert_eq!(sent.last(), Some(&packet(FEATURES_READ, 8, &MULTIPOINT_READ)));
        r.received(&answer(FEATURES_READ, 8, &[0, 1, DUAL_CONNECTION, 0]), at, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(false));
    }

    #[test]
    fn another_apps_feature_read_shows_multipoint() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&hex("AA 0B 00 00 0D 01 07 04 00 03 11 18 06"), false, &mut s);
        r.observe(&answer(FEATURES_READ, 7, &[0, 3, DUAL_CONNECTION, 1, 0x18, 0, 6, 0]), true, &mut s);
        assert_eq!(s.multipoint, Some(true));
        // Its write's answer is "taken" only
        r.observe(&hex("AA 09 00 00 03 04 0C 02 00 11 00"), false, &mut s);
        r.observe(&answer(FEATURE_WRITE, 0x0C, &[0]), true, &mut s);
        assert_eq!(s.multipoint, Some(true));
        // An answer to no read seen shows nothing
        r.observe(&answer(FEATURES_READ, 9, &[0, 1, DUAL_CONNECTION, 0]), true, &mut s);
        assert_eq!(s.multipoint, Some(true));
        // Its read-back does
        r.observe(&packet(FEATURES_READ, 0, &MULTIPOINT_READ), false, &mut s);
        r.observe(&answer(FEATURES_READ, 0, &[0, 1, DUAL_CONNECTION, 0]), true, &mut s);
        assert_eq!(s.multipoint, Some(false));
        assert!(s.noise_modes.is_empty() && s.noise.is_none());

        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        w.feed(&packet(FEATURES_READ, 1, &MULTIPOINT_READ), false);
        let s = w.feed(&answer(FEATURES_READ, 1, &[0, 1, DUAL_CONNECTION, 1]), true).unwrap();
        assert_eq!(s.multipoint, Some(true));
        assert!(s.read_only);
    }

    #[test]
    fn silent_earbuds_get_no_noise_control() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let begin = Instant::now();
        r.start(begin);
        let mut end = begin;
        while let Some(at) = r.deadline() {
            assert!(!r.wrong_place());
            r.timer(at, &mut s, &mut sent);
            end = at;
        }
        // Twice, then once after each pause: the capabilities read only
        assert_eq!(sent.len(), 2 + SETTLE_AGAIN.len());
        assert!(sent.iter().all(|f| sent_request(f).0 == CAPABILITIES_READ));
        let total = end - begin;
        assert!(total > Duration::from_secs(30) && total < Duration::from_secs(45), "{total:?}");
        assert!(r.given_up);
        assert!(Protocol::wrong_place(&r), "the next place is tried");
        assert!(s.noise_modes.is_empty());
        r.set_noise(NoiseMode::Off, Instant::now(), &s, &mut sent);
        assert_eq!(sent.len(), 2 + SETTLE_AGAIN.len());
    }

    #[test]
    fn capabilities_answered_after_a_pause() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        // Two tries unanswered, then the first pause
        for _ in 0..3 {
            r.timer(r.deadline().unwrap(), &mut s, &mut sent);
        }
        assert_eq!(sent.len(), 2);
        let paused = r.deadline().unwrap();
        // Late, while paused: taken, and the read not sent again
        r.received(&answer(CAPABILITIES_READ, 2, &CAPS), paused - Duration::from_secs(1), &mut s, &mut sent);
        assert!(r.noise && !r.given_up);
        r.timer(paused, &mut s, &mut sent);
        assert_eq!(sent.len(), 3);
        assert_eq!(sent_request(&sent[2]).0, PRODUCT_READ);

        // Answered after the second pause
        let mut r = Realme::new();
        let mut sent = Vec::new();
        r.start(t);
        for _ in 0..5 {
            r.timer(r.deadline().unwrap(), &mut s, &mut sent);
        }
        assert_eq!(sent.len(), 3);
        let (command, sequence) = sent_request(&sent[2]);
        r.received(&answer(command, sequence, &CAPS), r.deadline().unwrap(), &mut s, &mut sent);
        assert!(r.noise && !r.given_up && !r.wrong_place());
    }

    #[test]
    fn earbuds_that_say_something_else_are_not_the_wrong_place() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        r.start(Instant::now());
        // The earbuds ask for the time: the protocol is here
        r.received(&packet(TIME_REQUEST, 0, &[]), Instant::now(), &mut s, &mut sent);
        while let Some(at) = r.deadline() {
            r.timer(at, &mut s, &mut sent);
        }
        assert!(r.given_up);
        assert!(!r.wrong_place());
        // Refused capabilities: realme's, not the wrong place either
        let (mut r, mut sent) = (Realme::new(), Vec::new());
        let t = Instant::now();
        r.start(t);
        r.timer(t + OPEN_SETTLE, &mut s, &mut sent);
        r.received(&answer(CAPABILITIES_READ, 1, &[1]), t + OPEN_SETTLE, &mut s, &mut sent);
        assert!(r.given_up && !r.wrong_place());
    }

    #[test]
    fn answers_are_known_by_their_command() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        r.timer(t + OPEN_SETTLE, &mut s, &mut sent);
        // The sequence left at 0
        r.received(&answer(CAPABILITIES_READ, 0, &CAPS), t + OPEN_SETTLE, &mut s, &mut sent);
        assert!(r.noise && r.batteries);
        // An answer to another command is not the one waited for
        r.timer(t + OPEN_SETTLE + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent_request(sent.last().unwrap()).0, PRODUCT_READ);
        r.received(&answer(NOISE_READ, 2, &[0, 1, 1, OFF]), t, &mut s, &mut sent);
        assert!(r.waiting.is_some());
        assert_eq!(s.noise, None);
    }

    #[test]
    fn a_missed_noise_read_is_read_again() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        // Two noise reads unanswered, the third answered
        let misses = std::cell::Cell::new(0);
        let earbuds = |command| match command {
            CAPABILITIES_READ => Some(CAPS.to_vec()),
            PRODUCT_READ => Some(vec![0, 0x12, 0x3C, 0x06]),
            NOISE_READ if misses.get() < 2 => {
                misses.set(misses.get() + 1);
                None
            }
            NOISE_READ => Some(vec![0, 1, 1, TRANSPARENCY]),
            BATTERY_READ => Some(hex("00 03 01 64 02 64 03 00")),
            FEATURES_READ => Some(vec![0, 0]),
            _ => None,
        };
        let commands = run(&mut r, &mut s, &mut t, earbuds);
        assert_eq!(commands.iter().filter(|&&c| c == NOISE_READ).count(), 3);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        assert_eq!(s.noise_modes.len(), 3);

        // Never answered: given up after a few, the rest goes on
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, |command| match command {
            NOISE_READ => None,
            other => earbuds(other),
        });
        assert_eq!(commands.iter().filter(|&&c| c == NOISE_READ).count(), usize::from(NOISE_MISSES));
        assert!(!r.noise);
        assert!(s.noise_modes.is_empty());
        assert!(s.left.is_some());
    }

    #[test]
    fn an_unknown_mode_still_offers_the_modes() {
        let (mut r, mut s, t) = running(0x40);
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation]);
        assert_eq!(s.noise, None);
        // Writable, and a known value read later shows
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::Off, t, &s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, OFF])]);
        r.received(&answer(NOISE_WRITE, 6, &[0]), t, &mut s, &mut sent);
        r.timer(t + READ_BACKS[0], &mut s, &mut sent);
        r.received(&answer(NOISE_READ, 7, &[0, 1, 1, OFF]), t, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        // A refused read offers nothing
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.waiting = Some(Waiting { command: NOISE_READ, sequence: 1, until: t + ANSWER_TIMEOUT });
        r.received(&answer(NOISE_READ, 1, &[1]), t, &mut s, &mut sent);
        assert!(s.noise_modes.is_empty());
        assert_eq!(s.noise, None);
    }

    /// The command and sequence of a frame sent
    fn sent_request(frame: &[u8]) -> (u16, u8) {
        (u16::from_le_bytes([frame[4], frame[5]]), frame[6])
    }

    /// Runs the earbuds until nothing more is asked: each request sent is
    /// answered with what `earbuds` gives for its command (None: no
    /// answer). The commands sent, in order.
    fn run(r: &mut Realme, s: &mut BudsStatus, t: &mut Instant, earbuds: impl Fn(u16) -> Option<Vec<u8>>) -> Vec<u16> {
        let mut commands = Vec::new();
        for _ in 0..32 {
            let mut sent = Vec::new();
            *t = (*t + REQUEST_GAP).max(r.next_send);
            r.timer(*t, s, &mut sent);
            let Some(frame) = sent.pop() else { break };
            let (command, sequence) = sent_request(&frame);
            commands.push(command);
            match earbuds(command) {
                Some(payload) => r.received(&answer(command, sequence, &payload), *t, s, &mut sent),
                None => *t += ANSWER_TIMEOUT,
            }
        }
        commands
    }

    /// Earbuds with the presets (capability bit 10), product `product`,
    /// preset `preset` in force; no noise control or battery read
    fn presets_buds(product: [u8; 3], preset: u8) -> impl Fn(u16) -> Option<Vec<u8>> {
        move |command| match command {
            CAPABILITIES_READ => Some(vec![0, 0x00, 0x04]),
            PRODUCT_READ => Some(vec![0, product[0], product[1], product[2]]),
            FEATURES_READ => Some(vec![0, 0]),
            EQ_READ => Some(vec![0, preset]),
            EQ_WRITE => Some(vec![0]),
            _ => None,
        }
    }

    /// The Buds T310's product id, low byte first
    const T310: [u8; 3] = [0x12, 0x3C, 0x06];
    /// The Buds Air7 Pro's and the T200x's
    const AIR7_PRO: [u8; 3] = [0x12, 0x4C, 0x06];
    const T200X: [u8; 3] = [0x52, 0x58, 0x06];

    /// Earbuds with every capability (noise control, battery read, presets),
    /// product `product`, noise answer `noise`; dual connection on
    fn every_capability(product: [u8; 3], noise: Vec<u8>) -> impl Fn(u16) -> Option<Vec<u8>> {
        move |command| match command {
            CAPABILITIES_READ => Some(vec![0, 0x02, 0x05]),
            PRODUCT_READ => Some(vec![0, product[0], product[1], product[2]]),
            NOISE_READ => Some(noise.clone()),
            BATTERY_READ => Some(hex("00 03 01 64 02 64 03 00")),
            FEATURES_READ => Some(vec![0, 1, DUAL_CONNECTION, 1]),
            EQ_READ => Some(vec![0, 1]),
            _ => None,
        }
    }

    #[test]
    fn noise_control_only_for_a_product_known() {
        // realme's Buds Wireless 3 as one source gives its id, OnePlus Nord
        // Buds 3 and an OPPO model (01 is noise cancelling on both), an id
        // not known: the batteries only, nothing of realme's
        for product in [[0x05, 0x00, 0x20], [0x14, 0x50, 0x06], [0x12, 0x04, 0x06], [0x10, 0x00, 0x07]] {
            let mut r = Realme::new();
            let mut s = BudsStatus::default();
            let mut t = Instant::now();
            r.start(t);
            let commands = run(&mut r, &mut s, &mut t, every_capability(product, vec![0, 1, 1, OFF]));
            assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, BATTERY_READ], "{product:02X?}");
            assert!(s.noise_modes.is_empty());
            assert_eq!(s.noise, None);
            assert_eq!((s.multipoint, &s.eq), (None, &None));
            assert!(s.left.is_some());
            let mut sent = Vec::new();
            r.set_noise(NoiseMode::Off, t, &s, &mut sent);
            r.set_multipoint(false, t, &mut sent);
            r.set_eq_preset(1, t, &mut sent);
            assert!(sent.is_empty());
            // The poll reads the batteries only
            t += POLL;
            assert_eq!(run(&mut r, &mut s, &mut t, every_capability(product, vec![0, 1, 1, OFF])), [BATTERY_READ]);
        }
    }

    #[test]
    fn the_product_read_is_sent_again_once() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, |command| match command {
            CAPABILITIES_READ => Some(CAPS.to_vec()),
            NOISE_READ => Some(vec![0, 1, 1, OFF]),
            _ => None,
        });
        // No product: neither the noise read nor the features read
        assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, PRODUCT_READ, BATTERY_READ]);
        assert!(s.noise_modes.is_empty(), "no product, no noise control");
        assert_eq!(s.noise, None);
        // A refused product read: the same
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, |command| match command {
            CAPABILITIES_READ => Some(CAPS.to_vec()),
            PRODUCT_READ => Some(vec![1]),
            NOISE_READ => Some(vec![0, 1, 1, OFF]),
            _ => None,
        });
        assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, BATTERY_READ]);
        assert!(s.noise_modes.is_empty());
    }

    #[test]
    fn two_byte_frames_as_the_earbuds_send_them() {
        // The product read's answer of OnePlus Nord Buds 3 Pro
        let got = Packets::default().feed(&hex("AA 0B 00 00 03 81 3B 04 00 00 14 44 06"));
        assert_eq!(read_product(&got[0].payload), Some(0x064414));
        assert_eq!(table(0x064414), Some(Table::TwoByte));
        // Their noise read, and its answer with the mode off
        assert_eq!(packet(NOISE_READ, 0x3E, &NOISE_KIND), hex("AA 09 00 00 0C 01 3E 02 00 01 01"));
        let got = Packets::default().feed(&hex("AA 0C 00 00 0C 81 3E 05 00 00 01 01 08 00"));
        let value = read_value(&got[0].payload).unwrap().unwrap();
        assert_eq!(Table::TwoByte.mode(value), Some(NoiseMode::Off));
        // The same off in realme's table is a level of noise cancellation:
        // a two-byte value never reads as one of realme's
        assert_eq!(Table::Realme(ALL_LEVELS).mode(value), None);
        assert_eq!(Table::TwoByte.mode(Value::One(OFF)), None);
        // Off as OnePlus Buds 4 take it
        assert_eq!(packet(NOISE_WRITE, 6, &[1, 1, TWO_BYTE_OFF]), hex("AA 0A 00 00 04 04 06 03 00 01 01 01"));
        for (value, mode) in [
            (0x0008, Some(NoiseMode::Off)),
            (0x0002, Some(NoiseMode::NoiseCancellation)),
            (0x0010, Some(NoiseMode::NoiseCancellation)),
            (0x0020, Some(NoiseMode::NoiseCancellation)),
            (0x0040, Some(NoiseMode::NoiseCancellation)),
            (0x0100, Some(NoiseMode::Transparency)),
            (0x0200, Some(NoiseMode::Transparency)),
            // Smart, adaptive: not offered, none shown
            (0x0080, None),
            (0x0800, None),
            (0x0001, None),
        ] {
            assert_eq!(two_byte_mode(value), mode, "{value:04X}");
        }
        for mode in TWO_BYTE_MODES {
            let value = match mode {
                NoiseMode::Off => TWO_BYTE_OFF,
                NoiseMode::NoiseCancellation => TWO_BYTE_NC,
                _ => TWO_BYTE_TRANSPARENCY,
            };
            assert_eq!(Table::TwoByte.written(value), Some(mode));
        }
        assert_eq!(Table::TwoByte.written(0x08), None);
    }

    #[test]
    fn oneplus_and_oppo_get_their_own_noise_modes_and_nothing_of_realmes() {
        // OnePlus Buds 4, Nord Buds 3 Pro; OPPO Enco Air3 Pro
        for product in [[0x14, 0x54, 0x06], [0x14, 0x44, 0x06], [0x10, 0x5C, 0x06]] {
            let mut r = Realme::new();
            let mut s = BudsStatus::default();
            let mut t = Instant::now();
            r.start(t);
            let off = vec![0, 1, 1, 0x08, 0x00];
            let commands = run(&mut r, &mut s, &mut t, every_capability(product, off.clone()));
            // No features read, no preset read
            assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, NOISE_READ, BATTERY_READ], "{product:02X?}");
            assert_eq!(s.noise_modes, TWO_BYTE_MODES);
            assert_eq!(s.noise, Some(NoiseMode::Off));
            assert_eq!((s.multipoint, &s.eq), (None, &None));
            let mut sent = Vec::new();
            r.set_multipoint(false, t, &mut sent);
            r.set_eq_preset(1, t, &mut sent);
            r.received(&packet(EQ_REPORT, 0, &[1]), t, &mut s, &mut sent);
            assert!(sent.is_empty() && s.eq.is_none());
            // Each mode written in their own values, shown once read back
            for (mode, value, read) in [
                (NoiseMode::NoiseCancellation, TWO_BYTE_NC, [0x10, 0x00]),
                (NoiseMode::Transparency, TWO_BYTE_TRANSPARENCY, [0x00, 0x01]),
                (NoiseMode::Off, TWO_BYTE_OFF, [0x08, 0x00]),
            ] {
                t += REQUEST_GAP;
                let mut sent = Vec::new();
                r.set_noise(mode, t, &s, &mut sent);
                let (command, sequence) = sent_request(&sent[0]);
                assert_eq!(sent, [packet(NOISE_WRITE, sequence, &[1, 1, value])]);
                r.received(&answer(command, sequence, &[0]), t, &mut s, &mut sent);
                t += READ_BACKS[0];
                let reads = run(&mut r, &mut s, &mut t, every_capability(product, vec![0, 1, 1, read[0], read[1]]));
                assert_eq!(reads, [NOISE_READ]);
                assert_eq!(s.noise, Some(mode));
                t += READ_BACKS[1];
                run(&mut r, &mut s, &mut t, every_capability(product, vec![0, 1, 1, read[0], read[1]]));
            }
            // Adaptive is not theirs to write here
            let mut sent = Vec::new();
            r.set_noise(NoiseMode::Adaptive, t, &s, &mut sent);
            assert!(sent.is_empty());
            // A refusal of noise cancellation tries no realme level
            t += REQUEST_GAP;
            r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
            let (command, sequence) = sent_request(&sent[0]);
            sent.clear();
            r.received(&answer(command, sequence, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
            r.timer(t + REQUEST_GAP, &mut s, &mut sent);
            assert!(sent.is_empty());
            assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        }
    }

    #[test]
    fn realme_products_get_realmes_settings() {
        // Buds Air7 Pro: realme's levels, presets and multipoint
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, every_capability(AIR7_PRO, vec![0, 1, 1, DEEP]));
        assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, NOISE_READ, BATTERY_READ, FEATURES_READ, EQ_READ]);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(s.multipoint, Some(true));
        assert_eq!(s.eq.as_ref().unwrap().presets[0], "Nature Balance");
        // A realme model without noise control: presets and multipoint
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, every_capability([0x12, 0x10, 0x06], vec![0, 1, 1, OFF]));
        assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, BATTERY_READ, FEATURES_READ, EQ_READ]);
        assert!(s.noise_modes.is_empty());
        assert!(s.multipoint.is_some() && s.eq.is_some());
        // Each product of a noise table is realme's or OnePlus'/OPPO's
        for &p in &REALME_PRODUCTS {
            assert!(!TWO_BYTE_PRODUCTS.contains(&p), "{p:06X}");
        }
        for p in [0x062012, 0x063C12, 0x065852, 0x050812] {
            assert!(realme_product(p) && matches!(table(p), Some(Table::Realme(_))));
        }
    }

    #[test]
    fn the_serial_port_only_after_oppos_service() {
        let record = |class: &str| bt_host::SdpRecord { classes: vec![class.into()], ..Default::default() };
        let services = |places: Vec<Place>| {
            places
                .into_iter()
                .map(|p| match p {
                    Place::Service(s) => s,
                    _ => panic!("not a service"),
                })
                .collect::<Vec<_>>()
        };
        let both = [OWN_SERVICE, OTHER_SERVICE];
        let all = [OWN_SERVICE, OTHER_SERVICE, SERIAL_PORT];
        // As realme's Buds Air7 Pro list them
        let air7_pro = [record(SERIAL_PORT), record("0000079A-D102-11E1-9B23-00025B00A5A5")];
        assert_eq!(services(places_of(Some(&air7_pro))), all);
        // OPPO's other service only
        assert_eq!(services(places_of(Some(&[record(SERIAL_PORT), record(OTHER_SERVICE)]))), all);
        // A serial port without OPPO's services, realme's own service, the
        // records not known: never the serial port
        assert_eq!(services(places_of(Some(&[record(SERIAL_PORT), record(SERVICE)]))), both);
        assert_eq!(services(places_of(Some(&[]))), both);
        assert_eq!(services(places_of(None)), both);
    }

    #[test]
    fn one_level_of_noise_cancellation_and_its_refusal() {
        let (mut r, mut s, t) = running_on(T200X, OFF, &[0, 0]);
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation]);
        // A medium or light value would mean nothing there: never written
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, DEEP])]);
        r.received(&answer(NOISE_WRITE, 6, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent.len(), 1);
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
    }

    #[test]
    fn the_time_request_is_answered() {
        // The worked frame: 2026-12-14 00:00:00 UTC
        assert_eq!(time_answer(9, 1_797_206_400), hex("AA 0C 00 00 00 85 09 05 00 00 80 31 1F 6B"));
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        r.timer(t + OPEN_SETTLE, &mut s, &mut sent);
        assert_eq!(sent.len(), 1);
        // Answered at once, with its sequence, while the capabilities read waits
        r.received(&hex("AA 0B 00 00 00 05 09 04 00 00 00 00 00"), t + OPEN_SETTLE, &mut s, &mut sent);
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1][..10], hex("AA 0C 00 00 00 85 09 05 00 00"));
        let seconds = u32::from_le_bytes(sent[1][10..14].try_into().unwrap());
        assert!(seconds > 1_700_000_000);
        assert!(r.waiting.is_some());
        // Watching another app: not answered
        let mut out = Out::default();
        Protocol::observe(&mut Realme::new(), &hex("AA 0B 00 00 00 05 09 04 00 00 00 00 00"), true, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_noise_read_by_its_product() {
        let read = |r: &mut Realme, s: &mut BudsStatus, value: u8| {
            r.observe(&packet(NOISE_READ, 1, &NOISE_KIND), false, s);
            r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, value]), true, s);
        };
        let product = |r: &mut Realme, s: &mut BudsStatus, id: [u8; 3]| {
            r.observe(&packet(PRODUCT_READ, 2, &[]), false, s);
            r.observe(&answer(PRODUCT_READ, 2, &[0, id[0], id[1], id[2]]), true, s);
        };
        // No product seen: nothing shown (OPPO's service finds OPPO's and
        // OnePlus' earbuds too)
        let (mut r, mut s) = (Realme::new(), BudsStatus::default());
        read(&mut r, &mut s, OFF);
        assert_eq!(s.noise, None);
        // OnePlus Buds 4: a one-byte value means nothing there; their own
        // two bytes do
        product(&mut r, &mut s, [0x14, 0x54, 0x06]);
        read(&mut r, &mut s, OFF);
        assert_eq!(s.noise, None);
        r.observe(&packet(NOISE_READ, 1, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, 0x00, 0x01]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        // OnePlus Nord Buds 3, an OPPO id with realme's low byte: nothing
        for id in [[0x14, 0x50, 0x06], [0x12, 0x04, 0x06]] {
            let (mut r, mut s) = (Realme::new(), BudsStatus::default());
            product(&mut r, &mut s, id);
            read(&mut r, &mut s, OFF);
            assert_eq!(s.noise, None);
        }
        // The T310 has no Smart
        let (mut r, mut s) = (Realme::new(), BudsStatus::default());
        product(&mut r, &mut s, T310);
        read(&mut r, &mut s, SMART);
        assert_eq!(s.noise, None);
        read(&mut r, &mut s, DEEP);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        // realme's id not known here: realme's values
        let (mut r, mut s) = (Realme::new(), BudsStatus::default());
        product(&mut r, &mut s, [0x52, 0x74, 0x06]);
        read(&mut r, &mut s, SMART);
        assert_eq!(s.noise, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn preset_frames() {
        assert_eq!(packet(EQ_READ, 7, &[]), hex("AA 07 00 00 0F 01 07 00 00"));
        assert_eq!(packet(EQ_WRITE, 7, &[1]), hex("AA 08 00 00 06 04 07 01 00 01"));
        assert_eq!(packet(EQ_WRITE, 7, &[3]), hex("AA 08 00 00 06 04 07 01 00 03"));
        assert_eq!(read_product(&[0, 0x12, 0x3C, 0x06]), Some(0x063C12));
        assert_eq!(read_preset(&[0, 4]), Some(None));
        assert_eq!(read_preset(&[0, 2]), Some(Some(2)));
        assert_eq!(read_preset(&[1, 2]), None);
    }

    #[test]
    fn presets_offered_written_and_reported() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, presets_buds(T310, 1));
        assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, FEATURES_READ, EQ_READ]);
        let eq = s.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Nature Balance", "Bass Boost", "Clear Vocals", "Clear Bass"]);
        assert_eq!(eq.preset, Some(1));
        assert!(eq.bands.is_empty());
        assert!(s.noise_modes.is_empty());
        // Clear Bass: written, shown once read back
        let mut sent = Vec::new();
        t += REQUEST_GAP;
        r.set_eq_preset(3, t, &mut sent);
        assert_eq!(sent.len(), 1);
        let (command, sequence) = sent_request(&sent[0]);
        assert_eq!(sent[0], packet(EQ_WRITE, sequence, &[3]));
        r.received(&answer(command, sequence, &[0]), t, &mut s, &mut sent);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(1));
        t += READ_BACKS[0];
        assert_eq!(run(&mut r, &mut s, &mut t, presets_buds(T310, 3)), [EQ_READ]);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(3));
        // Changed elsewhere: the earbuds report it
        let mut sent = Vec::new();
        r.received(&packet(EQ_REPORT, 0, &[2]), t, &mut s, &mut sent);
        assert!(sent.is_empty());
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(2));
        // A preset of the user's own: none shown, and never written
        r.received(&packet(EQ_REPORT, 0, &[4]), t, &mut s, &mut sent);
        assert_eq!(s.eq.as_ref().unwrap().preset, None);
        r.set_eq_preset(4, t, &mut sent);
        assert!(sent.is_empty());
        // The poll reads it again
        t += POLL;
        assert!(run(&mut r, &mut s, &mut t, presets_buds(T310, 0)).contains(&EQ_READ));
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn a_refused_preset_is_not_read_back() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        run(&mut r, &mut s, &mut t, presets_buds(T310, 0));
        let mut sent = Vec::new();
        t += REQUEST_GAP;
        r.set_eq_preset(1, t, &mut sent);
        let (command, sequence) = sent_request(&sent[0]);
        r.received(&answer(command, sequence, &[NOT_WORN]), t, &mut s, &mut sent);
        assert!(r.eq_read_back.is_empty());
        assert_eq!(s.eq.unwrap().preset, Some(0));
    }

    #[test]
    fn no_presets_on_other_models_or_without_the_capability() {
        // The Buds T110 and T01 have presets of other ids
        for product in [[0x12, 0x28, 0x06], [0x12, 0x44, 0x06]] {
            let mut r = Realme::new();
            let mut s = BudsStatus::default();
            let mut t = Instant::now();
            r.start(t);
            let commands = run(&mut r, &mut s, &mut t, presets_buds(product, 0));
            assert!(!commands.contains(&EQ_READ));
            assert_eq!(s.eq, None);
            let mut sent = Vec::new();
            r.set_eq_preset(1, t, &mut sent);
            r.received(&packet(EQ_REPORT, 0, &[1]), t, &mut s, &mut sent);
            assert!(sent.is_empty());
            assert_eq!(s.eq, None);
        }
        // Not in the capabilities
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        r.set_eq_preset(1, t, &mut sent);
        r.received(&packet(EQ_REPORT, 0, &[1]), t, &mut s, &mut sent);
        assert!(sent.is_empty());
        assert_eq!(s.eq, None);
    }

    #[test]
    fn another_apps_preset_reads_and_reports() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        // A preset read before the capabilities and product: nothing
        watch(&mut r, &mut s, &packet(EQ_READ, 1, &[]), &answer(EQ_READ, 1, &[0, 1]), 3);
        assert_eq!(s.eq, None);
        let app = [packet(CAPABILITIES_READ, 2, &[]), packet(PRODUCT_READ, 3, &[]), packet(EQ_READ, 4, &[])].concat();
        let buds = [
            answer(CAPABILITIES_READ, 2, &[0, 0x00, 0x04]),
            answer(PRODUCT_READ, 3, &[0, 0x12, 0x3C, 0x06]),
            answer(EQ_READ, 4, &[0, 2]),
        ]
        .concat();
        watch(&mut r, &mut s, &app, &buds, 5);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(2));
        // A report from the earbuds; the app's write and its answer tell nothing
        watch(&mut r, &mut s, &[], &packet(EQ_REPORT, 0, &[3]), 4);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(3));
        watch(&mut r, &mut s, &packet(EQ_WRITE, 5, &[1]), &answer(EQ_WRITE, 5, &[0]), 4);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(3));
        let mut out = Out::default();
        Protocol::observe(&mut r, &[], true, &mut out);
        assert!(out.take_sent().is_empty());
    }
}
