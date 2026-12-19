//! The Auracast assistant: while a broadcast runs, tells receivers with a
//! Broadcast Audio Scan Service (BASS) to play it, each its own BIS, and
//! takes it off them again when it stops.
//!
//! Each receiver is found and connected bare (SM and GATT only: no PACS /
//! ASCS, no VCP or CSIP, so it keeps its own volume), in turn with the
//! others (BTstack sets up one LE connection at a time). Once all are
//! connected, or have failed, all are sent Add Source together, so that
//! they start at about the same time. Then their Broadcast Receive States
//! are followed (and a Broadcast_Code given when one asks) until the stop.
//! A source left on a receiver from before (another assistant, an earlier
//! run) is taken off first, so that it plays only this broadcast. Once a
//! receiver plays, its link is slowed ([`SLOW_INTERVAL`]) so that it takes
//! little air beside the BIGs, or closed with [`Job::leave`]. A link that
//! goes down while the broadcast runs (some receivers close a slow one) is
//! connected again ([`RECONNECT_EVERY`]); one down at the stop is connected
//! again after it ([`TAKE_OFF_WITHIN`]) to take the source off.
//!
//! [`receivers`] is what each receiver does now, for the app; `out` (given
//! to [`Assistants::start`]) gets a line for each step, for the command
//! line and the log.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bt_host::{BtHost, LeDeviceId};
use le_audio::bass;
use le_audio::broadcast::{BroadcastGroup, BroadcastLayout};
use le_audio::plan::ChannelSource;
use le_audio::vcp_scale::VolumeState;

/// How long a receiver is looked for
const FIND_TIMEOUT: Duration = Duration::from_secs(15);
/// How long its connection may take
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How long the broadcast may take to come up
const BROADCAST_TIMEOUT: Duration = Duration::from_secs(45);
/// Broadcast Receive State PA_Sync_State: synchronized to the PA
const PA_SYNCHRONIZED: u8 = 2;
/// PA_Sync_State: failed to synchronize to the PA
const PA_SYNC_FAILED: u8 = 3;
/// BIG_Encryption: the Broadcast_Code given is wrong
const BIG_BAD_CODE: u8 = 3;

/// One receiver to tell
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Job {
    /// "XX:XX:XX:XX:XX:XX", the address it advertises with (its identity)
    pub address: String,
    pub name: String,
    /// 0-based, of the layout's broadcasts
    pub broadcast: usize,
    /// BIS indexes (1-based) in that broadcast's BIG; empty: the receiver picks
    pub bis: Vec<u8>,
    /// The outputs it plays, as the API names them ("FL", "RR"; empty: not
    /// named), each one's BIS in `bis` order
    pub channels: Vec<String>,
    /// Its own volume (VCP Volume_Setting 0-255), set each time it is
    /// connected; None: left as it is
    pub volume: Option<u8>,
    /// The config folder where a volume changed on the speaker itself is
    /// kept ([`save_volume`]); None: not kept
    pub config: Option<std::path::PathBuf>,
    pub code: Option<String>,
    /// Close the link once the receiver plays (it keeps the broadcast; the
    /// source is not taken off at the stop): no LE connection beside the
    /// BIG while it runs
    pub leave: bool,
    /// While the broadcast runs, look at the receiver again: one not
    /// reached at the start is looked for again ([`LATE_RETRY_EVERY`]), one
    /// whose link was closed ([`Job::leave`]) is connected to see that it
    /// still plays ([`CHECK_EVERY`]), and one that keeps not playing is
    /// told again past [`RESYNC_TRIES`] ([`RESYNC_LATER`]). Each look opens
    /// an LE link beside the BIG for a few seconds.
    pub check: bool,
    /// Its media commands (MCP, AVRCP buttons) reach the PC's player while
    /// the broadcast runs; off: ignored (an earbud put in its case paused
    /// the music for every receiver)
    pub control: bool,
    /// Another earbud of the set of the receiver at this address, told
    /// with it ([`with_set_members`])
    pub set_of: Option<String>,
}

/// With [`Job::leave`]: how long a receiver plays all the BIS it was asked
/// before its link closes
const LEAVE_AFTER: Duration = Duration::from_secs(3);
/// With [`Job::leave`]: how long a receiver that reports other BIS than
/// those asked (some report BIS 1, 2 whatever is asked) plays before its
/// link closes
const LEAVE_AFTER_OTHER_BIS: Duration = Duration::from_secs(10);

/// Without [`Job::leave`]: once a receiver plays (after [`LEAVE_AFTER`] /
/// [`LEAVE_AFTER_OTHER_BIS`], as a leave would), its link is slowed to this
/// connection interval (1.25 ms units: 300 ms) instead of the 30-50 ms it
/// was set up with: an ASUS BT600 sent its BIGs at half the rate for
/// minutes while assistant links stayed open beside them. The source can
/// still be taken off at the stop (two writes, about 2 s at this interval).
const SLOW_INTERVAL: u16 = 240;
/// ... and its supervision timeout (10 ms units: 20 s): 5 s lost a link 14 s
/// after the BIGs were set up again in place (auracast.set_quality), the
/// source then could not be taken off at the stop
const SLOW_TIMEOUT: u16 = 2000;
/// How long after the slow link was asked its interval is logged
const SLOW_CHECK_AFTER: Duration = Duration::from_secs(5);

/// The assistants run on an adapter of their own (the second adapter's
/// process): their links take no air from a BIG there
static OWN_ADAPTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The assistants of this process run on an adapter without the broadcast:
/// their links keep the interval they were set up with (receivers closed
/// links slowed to 300 ms after a few minutes, 0x13)
pub fn set_own_adapter(on: bool) {
    OWN_ADAPTER.store(on, std::sync::atomic::Ordering::Release);
}

/// The links keep the interval they were set up with: on an adapter of
/// their own, or `BLUECASTER_AURACAST_ASSIST_FAST=1` (a test knob)
fn slow_link_off() -> bool {
    OWN_ADAPTER.load(std::sync::atomic::Ordering::Acquire)
        || std::env::var("BLUECASTER_AURACAST_ASSIST_FAST").is_ok_and(|v| v.trim() == "1")
}

/// A receiver that played and lost its BIS (the BIG set up again after slow
/// sending: some sync to the new one by themselves, some never do) while it
/// keeps the periodic advertising: told again after this long without BIS,
/// and again as long after each try
const RESYNC_AFTER: Duration = Duration::from_secs(3);
/// Tries per loss (see [`Resync`]); then it is left as it is, or with
/// [`Job::check`] told again (Remove and Add Source) every [`RESYNC_LATER`]
const RESYNC_TRIES: u32 = 3;
/// With [`Job::check`]: after [`RESYNC_TRIES`], how long between the next tries
const RESYNC_LATER: Duration = Duration::from_secs(30);
/// With [`Job::check`]: a receiver not reached at the start is looked for
/// again after this long, and again as long after each miss
const LATE_RETRY_EVERY: Duration = Duration::from_secs(20);
/// How long the broadcast's groups stay away before a receiver not reached
/// stops being looked for: the broadcast ended
const GONE_AFTER: Duration = Duration::from_secs(2);
/// With [`Job::check`] and [`Job::leave`]: how often a receiver whose link
/// was closed is connected to see that it still plays
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// Reconnect asked again within this long after the last is left alone
const KICK_AGAIN: Duration = Duration::from_secs(5);
/// Connected again to a receiver whose link was closed: closed again after
/// this long if it does not play (looked at again later)
const REJOIN_FOR: Duration = Duration::from_secs(30);

/// How often a receiver's link is checked while the broadcast runs; down at
/// two checks in a row, it is connected again
const LINK_CHECK_EVERY: Duration = Duration::from_secs(1);
/// A receiver that closed its link by itself (0x13) while it played: shown
/// playing ([`LINK_CLOSED_BY_IT`]), as it goes on doing (the speakers seen
/// so close it 2-5 min after Add Source and stop advertising), and looked
/// for this often, without "looking" / "not found" in its state
const UNLINKED_LOOK_EVERY: Duration = Duration::from_secs(60);
/// Its detail then (shown translated by the app)
pub const LINK_CLOSED_BY_IT: &str = "link closed by it";
/// HCI reason: Remote User Terminated Connection
const REMOTE_USER_TERMINATED: u8 = 0x13;

/// A receiver not reached again is looked for once more after this long:
/// some closed the slow link by themselves (0x13) and kept the source, and
/// without a link one that does not resync after the BIG is set up again
/// cannot be told, nor the source taken off at the stop
const RECONNECT_EVERY: Duration = Duration::from_secs(10);
/// After the stop: how long a receiver whose link is down is still looked
/// for to take the source off it (it keeps waiting for the broadcast
/// otherwise); the stop does not wait for that
const TAKE_OFF_WITHIN: Duration = Duration::from_secs(60);

/// How a receiver that lost its BIS is told to play them again
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resync {
    /// Modify Source with the BIS asked
    Modify,
    /// Modify Source with no BIS, then with the BIS asked
    Toggle,
    /// Remove Source and Add Source again
    ReAdd,
}

/// The try due for a receiver without BIS for `lost_for`, `tries` made for
/// this loss, the last `since_try` ago; None: nothing (yet)
/// (`more`: [`Job::check`], past [`RESYNC_TRIES`] every [`RESYNC_LATER`])
fn resync_due(lost_for: Duration, tries: u32, since_try: Option<Duration>, more: bool) -> Option<Resync> {
    if tries >= RESYNC_TRIES {
        return (more && since_try.is_none_or(|t| t >= RESYNC_LATER)).then_some(Resync::ReAdd);
    }
    if lost_for < RESYNC_AFTER || since_try.is_some_and(|t| t < RESYNC_AFTER) {
        return None;
    }
    Some(match tries {
        0 => Resync::Modify,
        1 => Resync::Toggle,
        _ => Resync::ReAdd,
    })
}

/// An output of a layout by the name the API gives it: "FL" (also "L"),
/// "FR" ("R"), "RL", "RR", "SUBL" / "SUBR" (a 2.1 broadcast's subwoofer),
/// "SUB" (a mono subwoofer), "C" (a 3.1 broadcast's centre),
/// "M"
pub fn channel_source(name: &str) -> Option<ChannelSource> {
    Some(match name.trim().to_ascii_uppercase().as_str() {
        "FL" | "L" => ChannelSource::Left,
        "FR" | "R" => ChannelSource::Right,
        "RL" | "BL" => ChannelSource::RearLeft,
        "RR" | "BR" => ChannelSource::RearRight,
        "SUBL" => ChannelSource::SubLeft,
        "SUBR" => ChannelSource::SubRight,
        "SUB" | "LFE" => ChannelSource::SubMono,
        "C" | "FC" => ChannelSource::Center,
        "M" | "MONO" => ChannelSource::Mono,
        _ => return None,
    })
}

/// The job of a receiver that plays `channels` of `layout`: the broadcast
/// of the first of them that the layout has, and the BIS of all of them in
/// it. Err: why not (an unknown channel, none in the layout, channels in
/// two broadcasts).
pub fn job_for(
    layout: BroadcastLayout,
    address: &str,
    name: &str,
    channels: &[String],
    code: Option<String>,
) -> Result<Job, String> {
    let map = layout.bis_map();
    let mut broadcast = None;
    let mut bis = Vec::new();
    for c in channels {
        let source = channel_source(c).ok_or_else(|| format!("unknown channel \"{c}\""))?;
        let Some(&(g, b, _)) = map.iter().find(|(_, _, s)| *s == source) else {
            return Err(format!("layout {} has no {c}", layout.as_str()));
        };
        match broadcast {
            None => broadcast = Some(g),
            Some(first) if first != g => {
                return Err(format!("{} and {c} are in two broadcasts of layout {}", channels[0], layout.as_str()));
            }
            Some(_) => {}
        }
        if !bis.contains(&b) {
            bis.push(b);
        }
    }
    let Some(broadcast) = broadcast else { return Err("no channel".into()) };
    bis.sort_unstable();
    Ok(Job {
        address: address.trim().to_ascii_uppercase(),
        name: name.to_string(),
        broadcast,
        bis,
        code,
        leave: false,
        check: false,
        control: false,
        set_of: None,
        channels: channels.iter().map(|c| c.trim().to_ascii_uppercase()).collect(),
        volume: None,
        config: None,
    })
}

/// What a receiver does now
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    /// Waiting for its turn (another receiver is being connected)
    Waiting,
    Looking,
    Connecting,
    /// Connected, waiting for the others and the broadcast
    Ready,
    /// Add Source sent, not synchronized yet
    Added,
    /// Synchronized to the broadcast's periodic advertising, no BIS yet
    Synced,
    /// Synchronized to BIS
    Playing,
    /// Taken off at the stop
    Done,
    NotFound,
    NoBass,
    /// It refused pairing (out of pairing mode): looked for again only when
    /// asked ([`reconnect`])
    Refused,
    Failed,
}

impl Phase {
    /// The name in the API
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Waiting => "waiting",
            Phase::Looking => "looking",
            Phase::Connecting => "connecting",
            Phase::Ready => "ready",
            Phase::Added => "added",
            Phase::Synced => "synced",
            Phase::Playing => "playing",
            Phase::Done => "done",
            Phase::NotFound => "not_found",
            Phase::NoBass => "no_bass",
            Phase::Refused => "refused",
            Phase::Failed => "failed",
        }
    }
}

/// A receiver of the broadcast and what it does
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Receiver {
    pub address: String,
    pub name: String,
    /// The BIS asked for (1-based, in its broadcast)
    pub asked: Vec<u8>,
    /// The outputs it plays ([`Job::channels`])
    pub channels: Vec<String>,
    /// Its own volume (VCP Volume_Setting 0-255) as last read or set; None:
    /// not known (no Volume Control Service, or not connected yet)
    pub volume: Option<u8>,
    pub phase: Phase,
    /// The BIS it reports synchronized to
    pub bis: Vec<u8>,
    /// Why it failed, or what it reports besides (an error, a code asked for)
    pub detail: String,
    /// Its battery level (%), read once connected when it has a Battery
    /// Service
    pub battery: Option<u8>,
    /// [`Job::set_of`]
    pub set_of: Option<String>,
    /// Off its BIS by its own button or by [`mute`]: not told again until
    /// it plays or is unmuted
    pub muted: bool,
}

/// The receivers of the last [`Assistants::start`], and its number: the
/// assistants of a broadcast before it may still run (a stop does not wait
/// for one that looks for its receiver), and their receivers are no longer
/// these
static RECEIVERS: Mutex<(u64, Vec<Receiver>)> = Mutex::new((0, Vec::new()));

/// What the app asks of a receiver ([`reconnect`], [`mute`],
/// [`set_volume`]) while its assistant runs in another process
/// ([`crate::assist_child`]): carried there
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ask {
    Reconnect(String),
    Mute(String, bool),
    Volume(String, u8),
    /// A channel's name spoken on its output (auracast.announce): mono
    /// samples at `rate` Hz, for an output the other process sends
    Announce {
        channel: String,
        rate: u32,
        samples: Vec<i16>,
    },
}

/// Carries an [`Ask`] to the assistants of another process; false: not
/// carried
pub type AskElsewhere = Arc<dyn Fn(&Ask) -> bool + Send + Sync>;

/// Set while the broadcast's assistants run in another process
static ELSEWHERE: Mutex<Option<(u64, AskElsewhere)>> = Mutex::new(None);

fn elsewhere() -> Option<AskElsewhere> {
    let current = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).0;
    ELSEWHERE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(run, _)| *run == current)
        .map(|(_, f)| f.clone())
}

/// A receiver of the broadcast running
fn known(address: &str) -> bool {
    RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).1.iter().any(|r| r.address.eq_ignore_ascii_case(address.trim()))
}

/// The receivers of assistants that run in another process: a new start
/// listed as waiting, as [`Assistants::start`] lists its own, with the
/// asks for them carried by `ask`. Returns its run ([`show_receivers`]).
pub fn begin_elsewhere(jobs: &[Job], ask: AskElsewhere) -> u64 {
    let mut list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    list.0 += 1;
    list.1 = jobs.iter().map(waiting).collect();
    *ELSEWHERE.lock().unwrap_or_else(|e| e.into_inner()) = Some((list.0, ask));
    bt_host::set_silenced_receivers(silenced(jobs));
    list.0
}

/// What the assistants of another process report of their receivers, as
/// theirs; nothing once another start replaced `run`
pub fn show_receivers(run: u64, receivers: Vec<Receiver>) {
    let mut list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    if list.0 == run {
        list.1 = receivers;
    }
}

/// The assistants of another process ended: the asks are no longer
/// carried there, and the receivers' buttons work again (unless another
/// start took over)
pub fn end_elsewhere(run: u64) {
    let mut slot = ELSEWHERE.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|(r, _)| *r == run) {
        *slot = None;
        if !superseded(run) {
            bt_host::set_silenced_receivers(Vec::new());
        }
    }
}

/// Receivers whose assistants run in another process beside this one's
/// (5.1 on two adapters: the rear's on the second adapter,
/// [`crate::surround_rear`]): the run of [`RECEIVERS`] they belong to,
/// their list, and where the asks for them go
struct Apart {
    run: u64,
    list: Vec<Receiver>,
    ask: AskElsewhere,
}

static APART: Mutex<Option<Apart>> = Mutex::new(None);

/// The receivers of `jobs` are told by another process's assistants,
/// beside those of `run` ([`Assistants::run`]) here: listed as waiting,
/// the asks for them carried by `ask`
pub fn begin_apart(run: u64, jobs: &[Job], ask: AskElsewhere) {
    *APART.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Apart { run, list: jobs.iter().map(waiting).collect(), ask });
}

/// What the other process reports of the receivers of [`begin_apart`]
pub fn show_apart(run: u64, receivers: Vec<Receiver>) {
    if let Some(a) = APART.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|a| a.run == run) {
        a.list = receivers;
    }
}

/// The receivers of [`begin_apart`] as last reported
pub fn apart_receivers(run: u64) -> Vec<Receiver> {
    APART
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|a| a.run == run)
        .map(|a| a.list.clone())
        .unwrap_or_default()
}

fn end_apart(run: u64) {
    let mut slot = APART.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|a| a.run == run) {
        *slot = None;
    }
}

/// Plays a channel's name on an output of the broadcast's other process
/// (5.1 on two adapters); false: none runs, or it was not carried
pub fn announce_apart(channel: &str, rate: u32, samples: Vec<i16>) -> bool {
    let current = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).0;
    let ask =
        APART.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|a| a.run == current).map(|a| a.ask.clone());
    ask.is_some_and(|ask| ask(&Ask::Announce { channel: channel.to_owned(), rate, samples }))
}

/// The receivers of [`begin_apart`] of the broadcast running
fn apart_now() -> Vec<Receiver> {
    let current = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).0;
    apart_receivers(current)
}

/// Where an ask for the receiver at `address` goes when the other
/// process tells it
fn apart_for(address: &str) -> Option<AskElsewhere> {
    let current = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).0;
    APART
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|a| a.run == current && a.list.iter().any(|r| r.address.eq_ignore_ascii_case(address.trim())))
        .map(|a| a.ask.clone())
}

/// A receiver's entry before its assistant starts
fn waiting(j: &Job) -> Receiver {
    Receiver {
        address: j.address.clone(),
        name: j.name.clone(),
        asked: j.bis.clone(),
        channels: j.channels.clone(),
        volume: None,
        phase: Phase::Waiting,
        bis: Vec::new(),
        detail: String::new(),
        battery: None,
        set_of: j.set_of.clone(),
        muted: false,
    }
}

/// Receivers asked to be connected again ([`reconnect`]): the start they
/// belong to and their indexes
static KICKS: Mutex<(u64, Vec<usize>)> = Mutex::new((0, Vec::new()));

/// Asks the assistant of the receiver at `address` (of the broadcast
/// running) to reach it again now: looked for if it was not reached,
/// connected to if its link was closed, and told the source again if it
/// does not play. False: no such receiver.
pub fn reconnect(address: &str) -> bool {
    if let Some(f) = apart_for(address) {
        return f(&Ask::Reconnect(address.trim().to_string()));
    }
    if let Some(f) = elsewhere() {
        return known(address) && f(&Ask::Reconnect(address.trim().to_string()));
    }
    let (run, index) = {
        let list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = list.1.iter().position(|r| r.address.eq_ignore_ascii_case(address.trim())) else {
            return false;
        };
        (list.0, index)
    };
    let mut kicks = KICKS.lock().unwrap_or_else(|e| e.into_inner());
    if kicks.0 != run {
        *kicks = (run, Vec::new());
    }
    if !kicks.1.contains(&index) {
        kicks.1.push(index);
    }
    true
}

/// Mute / unmute asked for receivers ([`mute`]): the start they belong to,
/// their indexes and whether muted
static MUTES: Mutex<(u64, Vec<(usize, bool)>)> = Mutex::new((0, Vec::new()));

/// Asks the assistant of the receiver at `address` (of the broadcast
/// running) to take it off its BIS (it keeps the PA: muted, not told again)
/// or to put it back on them. False: no such receiver.
pub fn mute(address: &str, muted: bool) -> bool {
    if let Some(f) = apart_for(address) {
        return f(&Ask::Mute(address.trim().to_string(), muted));
    }
    if let Some(f) = elsewhere() {
        return known(address) && f(&Ask::Mute(address.trim().to_string(), muted));
    }
    let (run, index) = {
        let list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = list.1.iter().position(|r| r.address.eq_ignore_ascii_case(address.trim())) else {
            return false;
        };
        (list.0, index)
    };
    let mut asks = MUTES.lock().unwrap_or_else(|e| e.into_inner());
    if asks.0 != run {
        *asks = (run, Vec::new());
    }
    asks.1.retain(|(x, _)| *x != index);
    asks.1.push((index, muted));
    true
}

/// [`mute`] asked for the receiver at `i` (once): muted or not
fn take_mute(i: At) -> Option<bool> {
    let mut asks = MUTES.lock().unwrap_or_else(|e| e.into_inner());
    if asks.0 != i.run {
        return None;
    }
    let pos = asks.1.iter().position(|(x, _)| *x == i.index)?;
    Some(asks.1.remove(pos).1)
}

/// The volume each receiver of a start is to have (VCP Volume_Setting) and
/// whether it changed since its assistant last looked ([`set_volume`])
static VOLUMES: Mutex<(u64, Vec<WantedVolume>)> = Mutex::new((0, Vec::new()));

/// A receiver's volume to set (None: as it is), and whether it changed
/// since its assistant last looked
type WantedVolume = (Option<u8>, bool);

/// Sets the own volume (VCP Volume_Setting 0-255) of the receiver at
/// `address` of the running broadcast: written now if its link is up,
/// else it is connected to for it; kept for each connection after. False:
/// no such receiver.
pub fn set_volume(address: &str, setting: u8) -> bool {
    if let Some(f) = apart_for(address) {
        return f(&Ask::Volume(address.trim().to_string(), setting));
    }
    if let Some(f) = elsewhere() {
        return known(address) && f(&Ask::Volume(address.trim().to_string(), setting));
    }
    let (run, index) = {
        let list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = list.1.iter().position(|r| r.address.eq_ignore_ascii_case(address.trim())) else {
            return false;
        };
        (list.0, index)
    };
    let mut v = VOLUMES.lock().unwrap_or_else(|e| e.into_inner());
    if v.0 != run {
        return false;
    }
    if let Some(slot) = v.1.get_mut(index) {
        *slot = (Some(setting), true);
    }
    true
}

/// The file of the receivers' own volumes ([`saved_volumes`])
const VOLUMES_FILE: &str = "auracast_volumes.json";

/// The own volume (VCP Volume_Setting 0-255) last set for each receiver,
/// by its address: set again each time it is connected for a broadcast, so
/// that the speakers keep their balance
pub fn saved_volumes(config: &std::path::Path) -> std::collections::BTreeMap<String, u8> {
    std::fs::read_to_string(config.join(VOLUMES_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Keeps `setting` as the own volume of the receiver at `address`
pub fn save_volume(config: &std::path::Path, address: &str, setting: u8) -> std::io::Result<()> {
    let mut all = saved_volumes(config);
    all.insert(address.trim().to_ascii_uppercase(), setting);
    let text = serde_json::to_string_pretty(&all).map_err(std::io::Error::other)?;
    std::fs::write(config.join(VOLUMES_FILE), text)
}

/// The receiver at `i` changed its volume itself: set to that from now on,
/// without writing it back
fn keep_volume(i: At, setting: u8) {
    let mut v = VOLUMES.lock().unwrap_or_else(|e| e.into_inner());
    if v.0 == i.run
        && let Some(slot) = v.1.get_mut(i.index)
        && !slot.1
    {
        slot.0 = Some(setting);
    }
}

/// The volume the receiver at `i` is to have
fn wanted_volume(i: At) -> Option<u8> {
    let v = VOLUMES.lock().unwrap_or_else(|e| e.into_inner());
    if v.0 != i.run { None } else { v.1.get(i.index).and_then(|s| s.0) }
}

/// A volume [`set_volume`] asked for the receiver at `i` since the last look
fn take_volume(i: At) -> Option<u8> {
    let mut v = VOLUMES.lock().unwrap_or_else(|e| e.into_inner());
    if v.0 != i.run {
        return None;
    }
    let slot = v.1.get_mut(i.index)?;
    if !slot.1 {
        return None;
    }
    slot.1 = false;
    slot.0
}

/// [`reconnect`] asked for the receiver at `i` (once)
fn take_kick(i: At) -> bool {
    let mut kicks = KICKS.lock().unwrap_or_else(|e| e.into_inner());
    if kicks.0 != i.run {
        return false;
    }
    let before = kicks.1.len();
    kicks.1.retain(|&x| x != i.index);
    kicks.1.len() != before
}

/// The receivers of the broadcast running (or of the last one)
pub fn receivers() -> Vec<Receiver> {
    let mut list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
    list.extend(apart_now());
    list
}

/// A receiver's place in [`RECEIVERS`]: the start it belongs to and its index
#[derive(Debug, Clone, Copy)]
struct At {
    run: u64,
    index: usize,
}

/// Changes the receiver at `at`, unless a newer start has replaced the list
fn update(at: At, f: impl FnOnce(&mut Receiver)) {
    let mut list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    if list.0 == at.run
        && let Some(r) = list.1.get_mut(at.index)
    {
        f(r);
    }
}

/// A newer start has replaced the receivers of `run`
fn superseded(run: u64) -> bool {
    RECEIVERS.lock().unwrap_or_else(|e| e.into_inner()).0 != run
}

fn set_phase(i: At, phase: Phase, detail: &str) {
    update(i, |r| {
        r.phase = phase;
        if !detail.is_empty() || matches!(phase, Phase::Ready | Phase::Added | Phase::Synced | Phase::Playing) {
            r.detail = detail.to_string();
        }
    });
}

fn set_bis(i: At, bis: Vec<u8>) {
    update(i, |r| r.bis = bis);
}

/// Where a step is told: a line each
pub type Out = Arc<dyn Fn(&str) + Send + Sync>;

/// The assistants of one broadcast
pub struct Assistants {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    /// Its run of [`RECEIVERS`]
    run: u64,
    /// The assistants run in another process instead
    remote: Option<Box<dyn Remote>>,
    /// More assistants in another process, beside these ([`begin_apart`])
    apart: Option<Box<dyn Remote>>,
}

/// Assistants that run in another process ([`crate::assist_child`])
pub trait Remote: Send {
    /// Tells them to take the sources off and go, without waiting
    fn signal_stop(&self);
    /// [`Remote::signal_stop`] and waits for them to end
    fn stop(self: Box<Self>);
}

impl Assistants {
    /// One thread per job; `host` gives the host running now. Each thread
    /// waits for the host that broadcasts: the stream's start may replace
    /// the one running before (a broadcast on the Auracast adapter, a stack
    /// restarted after sleep or for changed settings), and a receiver looked
    /// for on that one is never found.
    pub fn start(
        host: impl Fn() -> Option<Arc<BtHost>> + Send + Sync + 'static,
        jobs: Vec<Job>,
        out: Out,
    ) -> Assistants {
        let host: Arc<dyn Fn() -> Option<Arc<BtHost>> + Send + Sync> = Arc::new(host);
        let side = Arc::new(OnHost(host.clone()));
        Assistants::start_apart(move || host(), side, jobs, out)
    }

    /// [`Assistants::start`] with the receivers connected through `host`
    /// and the broadcast told by `side`: the stack of another adapter
    /// (`--assist-host`, [`crate::assist_child`]), its broadcast running in
    /// the core
    pub fn start_apart(
        host: impl Fn() -> Option<Arc<BtHost>> + Send + Sync + 'static,
        side: Arc<dyn BroadcastSide>,
        jobs: Vec<Job>,
        out: Out,
    ) -> Assistants {
        let stop = Arc::new(AtomicBool::new(false));
        let run = {
            let mut list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
            list.0 += 1;
            list.1 = jobs.iter().map(waiting).collect();
            *VOLUMES.lock().unwrap_or_else(|e| e.into_inner()) =
                (list.0, jobs.iter().map(|j| (j.volume, false)).collect());
            list.0
        };
        bt_host::set_silenced_receivers(silenced(&jobs));
        if jobs.is_empty() {
            return Assistants { stop, threads: Vec::new(), run, remote: None, apart: None };
        }
        let host = Arc::new(host);
        let turn = Arc::new(Mutex::new(()));
        let start = Arc::new(Barrier::new(jobs.len()));
        let threads = jobs
            .into_iter()
            .enumerate()
            .filter_map(|(index, job)| {
                let i = At { run, index };
                let (host, side, stop, turn, start, out) =
                    (host.clone(), side.clone(), stop.clone(), turn.clone(), start.clone(), out.clone());
                std::thread::Builder::new()
                    .name("le-assist".into())
                    .spawn(move || {
                        let stopped = || stop.load(Ordering::Acquire);
                        let until = Instant::now() + BROADCAST_TIMEOUT;
                        let host = loop {
                            if let Some(h) = host().filter(|_| !side.groups().is_empty()) {
                                break Some(h);
                            }
                            if stopped() || Instant::now() > until {
                                break None;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        };
                        match host {
                            Some(h) => assist(&h, &*side, i, &job, &stopped, &turn, &start, &*out),
                            None => {
                                if !stopped() {
                                    out(&format!("Assistant {}: the broadcast did not start", job.address));
                                    set_phase(i, Phase::Failed, "the broadcast did not start");
                                }
                                start.wait();
                            }
                        }
                    })
                    .ok()
            })
            .collect();
        Assistants { stop, threads, run, remote: None, apart: None }
    }

    /// Its run of the receivers (for [`begin_apart`])
    pub fn run(&self) -> u64 {
        self.run
    }

    /// With the assistants of another process beside (their receivers
    /// [`begin_apart`]'s for this run)
    pub fn with_apart(mut self, apart: Box<dyn Remote>) -> Assistants {
        self.apart = Some(apart);
        self
    }

    /// The assistants of a broadcast that run in another process
    /// ([`begin_elsewhere`] gave `run`)
    pub fn elsewhere(run: u64, remote: Box<dyn Remote>) -> Assistants {
        Assistants {
            stop: Arc::new(AtomicBool::new(false)),
            threads: Vec::new(),
            run,
            remote: Some(remote),
            apart: None,
        }
    }

    /// Tells each assistant to take the source off its receiver and go;
    /// the receivers' buttons work again (unless another broadcast's
    /// assistants took over)
    pub fn signal_stop(&self) {
        if let Some(r) = &self.remote {
            r.signal_stop();
        }
        if let Some(r) = &self.apart {
            r.signal_stop();
        }
        self.stop.store(true, Ordering::Release);
        if !superseded(self.run) {
            bt_host::set_silenced_receivers(Vec::new());
        }
    }

    /// Assistants replaced by a new broadcast's: [`Assistants::signal_stop`],
    /// and those in another process are waited for on a thread of their own
    /// (ended past their limit), so that their adapter is freed for the next
    pub fn replace(self) {
        self.signal_stop();
        if self.is_remote() {
            let _ = std::thread::Builder::new().name("le-assist-replaced".into()).spawn(move || self.stop());
        }
    }

    /// [`Assistants::signal_stop`] and waits for them, at most `limit` (one
    /// still looking for its receiver or connecting ends with that, later)
    pub fn stop_within(self, limit: Duration) {
        let (tx, rx) = mpsc::channel();
        let joiner = std::thread::Builder::new().name("le-assist-stop".into()).spawn(move || {
            self.stop();
            let _ = tx.send(());
        });
        if joiner.is_ok() {
            let _ = rx.recv_timeout(limit);
        }
    }

    /// They run in another process, on an adapter of their own
    pub fn is_remote(&self) -> bool {
        self.remote.is_some() || self.apart.is_some()
    }

    /// [`Assistants::signal_stop`] and waits for them
    pub fn stop(mut self) {
        self.signal_stop();
        if let Some(r) = self.remote.take() {
            r.stop();
            end_elsewhere(self.run);
        }
        if let Some(r) = self.apart.take() {
            r.stop();
            end_apart(self.run);
        }
        for t in self.threads {
            let _ = t.join();
        }
    }
}

/// The broadcast the receivers are told of, as an assistant sees it: on
/// the stack the assistant connects through ([`OnHost`]), or in the core
/// while the assistant runs on an adapter of its own ([`crate::assist_child`])
pub trait BroadcastSide: Send + Sync {
    /// The broadcasts once their BIGs are up; empty otherwise
    fn groups(&self) -> Vec<BroadcastGroup>;
    /// The broadcasting adapter's public address ([0; 6]: not known), of
    /// which the advertisers' addresses are made
    fn public(&self) -> [u8; 6];
    /// Its BIGs were set up, or their rounds dipped, within `within`
    /// ([`bt_host::big_disturbed_within`])
    fn set_up_within(&self, within: Duration) -> bool;
    /// The public address of the adapter that runs broadcast `broadcast`
    /// of [`BroadcastSide::groups`]
    fn public_of(&self, _broadcast: usize) -> [u8; 6] {
        self.public()
    }
}

/// The broadcast on `host`'s stack
pub fn on_host(host: impl Fn() -> Option<Arc<BtHost>> + Send + Sync + 'static) -> Arc<dyn BroadcastSide> {
    Arc::new(OnHost(Arc::new(host)))
}

/// Two adapters' broadcasts as one list: this one's (`own`), then the
/// other's (5.1 as 1.1 + 4.0: the assistants of the 1.1 adapter tell all
/// the receivers). Up when both are.
pub struct Both {
    pub own: Arc<dyn BroadcastSide>,
    pub other: Arc<dyn BroadcastSide>,
}

impl BroadcastSide for Both {
    fn groups(&self) -> Vec<BroadcastGroup> {
        let (own, other) = (self.own.groups(), self.other.groups());
        if own.is_empty() || other.is_empty() {
            return Vec::new();
        }
        own.into_iter().chain(other).collect()
    }

    fn public(&self) -> [u8; 6] {
        self.own.public()
    }

    fn set_up_within(&self, within: Duration) -> bool {
        self.own.set_up_within(within) || self.other.set_up_within(within)
    }

    fn public_of(&self, broadcast: usize) -> [u8; 6] {
        if broadcast < self.own.groups().len() { self.own.public() } else { self.other.public() }
    }
}

/// The broadcast on the stack the assistant runs on
struct OnHost(Arc<dyn Fn() -> Option<Arc<BtHost>> + Send + Sync>);

impl BroadcastSide for OnHost {
    fn groups(&self) -> Vec<BroadcastGroup> {
        (self.0)().map(|h| h.le_broadcast_groups()).unwrap_or_default()
    }

    fn public(&self) -> [u8; 6] {
        (self.0)().and_then(|h| h.local_address()).and_then(|a| bt_host::parse_addr(&a)).unwrap_or([0; 6])
    }

    fn set_up_within(&self, within: Duration) -> bool {
        bt_host::big_disturbed_within(within)
    }
}

/// A receiver connected: its link, its Broadcast Audio Scan Control Point,
/// and the notifications of its Broadcast Receive States
struct Link {
    id: LeDeviceId,
    cp: u16,
    watches: Vec<(u16, mpsc::Receiver<Vec<u8>>)>,
    /// Connected again (`keep`): the receive states with that broadcast,
    /// as read
    kept: Vec<(u16, Vec<u8>)>,
    /// Its Volume Control Service: Volume State and Volume Control Point
    vcs: Option<(u16, u16)>,
    /// Notifications of its Volume State: its own buttons change it
    volume_watch: Option<mpsc::Receiver<Vec<u8>>>,
    /// Notifications of its Battery Level: shown as it changes
    battery_watch: Option<mpsc::Receiver<Vec<u8>>>,
    /// Its PACS Sink Audio Locations, when it tells them
    locations: Option<u32>,
}

/// The receiver's own volume read through `vcs` (shown with its state)
/// Err: the ATT error, [`bt_host::LE_NO_ANSWER`] for none, 0 for a value
/// that is no Volume State
fn read_volume(host: &BtHost, i: At, id: LeDeviceId, vcs: (u16, u16)) -> Result<VolumeState, u8> {
    let s = VolumeState::parse(&host.le_read(id, vcs.0)?).ok_or(0)?;
    update(i, |r| r.volume = Some(s.setting));
    Ok(s)
}

/// Sets the receiver's own volume (and unmutes it above 0): Set Absolute
/// Volume with the Change_Counter just read, once more after an Invalid
/// Change Counter (it moved meanwhile). false: it gave no answer (left
/// alone after that: a speaker such as the Avantree Harmony hangs on it and
/// drops the link at the next BASS write)
fn write_volume(host: &BtHost, i: At, link: &Link, setting: u8, who: &str, out: &dyn Fn(&str)) -> bool {
    use le_audio::vcp_scale::{ATT_ERROR_INVALID_CHANGE_COUNTER, OP_UNMUTE, cp_set_absolute_volume, cp_simple};
    let Some(vcs) = link.vcs else {
        out(&format!("Assistant {who}: no Volume Control Service; its volume stays"));
        return true;
    };
    let setting = in_range(setting);
    for _ in 0..2 {
        let s = match read_volume(host, i, link.id, vcs) {
            Ok(s) => s,
            Err(e) if hangs(host, link, e) => {
                out(&format!("Assistant {who}: no answer to the volume read; left alone from now"));
                return false;
            }
            Err(e) => {
                out(&format!("Assistant {who}: volume not read (0x{e:02X})"));
                return true;
            }
        };
        if s.setting == setting && (!s.mute || setting == 0) {
            return true;
        }
        if s.setting != setting {
            match host.le_write(link.id, vcs.1, cp_set_absolute_volume(s.change_counter, setting).to_vec()) {
                Err(ATT_ERROR_INVALID_CHANGE_COUNTER) => continue,
                Err(e) => {
                    out(&format!("Assistant {who}: volume not set (0x{e:02X})"));
                    return !hangs(host, link, e);
                }
                Ok(()) => out(&format!("Assistant {who}: volume {} -> {setting} of 255", s.setting)),
            }
        }
        if s.mute && setting > 0 {
            let counter = read_volume(host, i, link.id, vcs).map_or(s.change_counter, |n| n.change_counter);
            let _ = host.le_write(link.id, vcs.1, cp_simple(OP_UNMUTE, counter).to_vec());
        }
        // No read back: each GATT operation takes a connection event beside
        // the BIG; the Volume State notification tells the new volume
        update(i, |r| r.volume = Some(setting));
        return true;
    }
    out(&format!("Assistant {who}: volume not set (the change counter kept moving)"));
    true
}

/// On each connection, after its source is told: the volume asked for,
/// else the one it has, read. `answers` false: it gave no answer before,
/// left alone; set false when it gives none now
fn settle_volume(host: &BtHost, i: At, link: &Link, who: &str, out: &dyn Fn(&str), answers: &mut bool) {
    if !*answers {
        return;
    }
    *answers = match wanted_volume(i) {
        Some(v) => write_volume(host, i, link, v, who, out),
        None => match link.vcs.map(|vcs| read_volume(host, i, link.id, vcs)) {
            None => true,
            Some(Err(e)) => !hangs(host, link, e),
            // Out of 1..99 % while its buttons move the broadcast's volume
            Some(Ok(s)) if in_range(s.setting) != s.setting => write_volume(host, i, link, s.setting, who, out),
            Some(Ok(_)) => true,
        },
    };
}

/// A GATT request on `link` failed with `e` because the receiver hangs on
/// it: no answer while its link stays up (a link that went down tells
/// nothing of that)
fn hangs(host: &BtHost, link: &Link, e: u8) -> bool {
    e == bt_host::LE_NO_ANSWER && host.le_connected(link.id)
}

/// A Broadcast Receive State told; the state when it has a source
/// A receiver leaving its BIS this long after the BIGs were set up (or
/// later) left them by itself: its own mute or pause button (HomeBuddy,
/// Xiaomi Buds 5), not told again. Sooner it lost them so: told again.
const SET_UP_SETTLES: Duration = Duration::from_secs(10);
/// A receiver out of its BIS (PA kept) this long paused or muted itself;
/// shorter, the BIG dropped it for a moment (seen for 0.1..0.6 s). Longer
/// waits miss a pause pressed and let go of soon (HomeBuddy at 3 s).
const OWN_PAUSE_AFTER: Duration = Duration::from_secs(1);

/// It may control the player (Developer > Debug's
/// auracast_control_receivers)
fn controls(address: &str) -> bool {
    let Some(a) = bt_host::parse_addr(address) else { return false };
    match &*FED_SILENCED.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(list) => !list.contains(&a),
        None => !bt_host::receiver_silenced(&a),
    }
}

/// The second adapter's process: the receivers not let to control the
/// player, as the core told them (None: this process's own list)
static FED_SILENCED: Mutex<Option<Vec<[u8; 6]>>> = Mutex::new(None);

pub fn set_fed_silenced(list: Option<Vec<[u8; 6]>>) {
    *FED_SILENCED.lock().unwrap_or_else(|e| e.into_inner()) = list;
}

/// A receiver let to control the player moves the broadcast's volume with
/// its own buttons; its own level is put back (Developer > Debug's
/// auracast_sync_master_volume)
static SYNC_MASTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_sync_master_volume(on: bool) {
    SYNC_MASTER.store(on, std::sync::atomic::Ordering::Release);
}

pub fn sync_master_volume() -> bool {
    SYNC_MASTER.load(std::sync::atomic::Ordering::Acquire)
}

/// Where a step of the broadcast's volume goes (the second adapter's
/// process: to the core); None: [`crate::broadcast_volume`] here
type MasterStep = Arc<dyn Fn(i16) + Send + Sync>;
static MASTER_FORWARD: Mutex<Option<MasterStep>> = Mutex::new(None);

pub fn set_master_forward(forward: Option<MasterStep>) {
    *MASTER_FORWARD.lock().unwrap_or_else(|e| e.into_inner()) = forward;
}

/// Moves the broadcast's volume (0..=127) by `delta`
pub fn master_step(delta: i16) {
    let forward = MASTER_FORWARD.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match forward {
        Some(f) => f(delta),
        None => {
            let max = i16::from(crate::broadcast_volume::MAX_LEVEL);
            let level = (i16::from(crate::broadcast_volume::level()) + delta).clamp(0, max);
            crate::broadcast_volume::set_level(level as u8);
        }
    }
}

/// A receiver's volume step (0..=255) as a step of the broadcast's
/// (0..=127), at least one. At its end (0 or 255) the step was cut short:
/// `last` (its steps before) is taken.
fn master_delta(from: u8, to: u8, last: &mut i16) -> i16 {
    let raw = i16::from(to) - i16::from(from);
    if to == 0 || to == 255 {
        return raw.signum() * *last;
    }
    let d = raw / 2;
    let d = if d == 0 { raw.signum() } else { d };
    *last = d.abs().max(1);
    d
}

/// Volume_Setting at 1 % and 99 %
const SYNC_LOW: u8 = 3;
const SYNC_HIGH: u8 = 252;

/// While its buttons move the broadcast's volume ([`sync_master_volume`])
/// each receiver is kept within 1..99 %: one at 0 or 100 % could not step
/// that way any more (all of them, so that their levels stay alike)
fn in_range(setting: u8) -> u8 {
    if sync_master_volume() { setting.clamp(SYNC_LOW, SYNC_HIGH) } else { setting }
}

/// A receiver that plays on but paused the player itself (JBL Tour Pro 3
/// keeps its BIS and sends PAUSE): "paused on it" beside its state, until
/// it sends PLAY
fn set_paused_by_command(i: At, address: &str) {
    const PAUSED: &str = "paused on it";
    // The player's last Play / Pause came from it or another earbud of
    // its set, and was Pause
    let set = set_addresses(i, address);
    let paused = bt_host::last_player_command()
        .is_some_and(|(from, op)| op == le_audio::mcp_model::OP_PAUSE && set.contains(&from));
    update(i, |r| {
        if r.phase != Phase::Playing {
            return;
        }
        if paused && r.detail.is_empty() {
            r.detail = PAUSED.into();
        } else if !paused && r.detail == PAUSED {
            r.detail.clear();
        }
    });
}

/// The receiver at `i` and the other earbuds of its set
/// ([`Job::set_of`]), as addresses
fn set_addresses(i: At, address: &str) -> Vec<[u8; 6]> {
    let list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<[u8; 6]> = bt_host::parse_addr(address).into_iter().collect();
    if list.0 != i.run {
        return out;
    }
    let head = list.1.get(i.index).and_then(|r| r.set_of.clone()).unwrap_or_else(|| address.to_string());
    for r in &list.1 {
        let member =
            r.address.eq_ignore_ascii_case(&head) || r.set_of.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&head));
        if member
            && let Some(a) = bt_host::parse_addr(&r.address)
            && !out.contains(&a)
        {
            out.push(a);
        }
    }
    out
}

/// All its BIS left (none, not "failed to synchronize") with the PA kept
fn left_its_bis(s: &bass::ReceiveState) -> bool {
    s.pa_sync == PA_SYNCHRONIZED && !s.subgroups.is_empty() && s.subgroups.iter().all(|g| g.bis_sync == 0)
}

/// A Broadcast Receive State notified: one cut at the link's MTU (two
/// subgroups with metadata: 25 bytes of JBL Tour Pro 3's) is read whole,
/// as BASS has a client do
fn whole(host: &BtHost, id: LeDeviceId, handle: u16, v: Vec<u8>) -> Vec<u8> {
    if bass::parse_receive_state(&v).is_ok() {
        return v;
    }
    host.le_read(id, handle).ok().filter(|r| r.len() > v.len()).unwrap_or(v)
}

fn show_state(out: &dyn Fn(&str), who: &str, handle: u16, v: &[u8]) -> Option<bass::ReceiveState> {
    match bass::parse_receive_state(v) {
        Ok(None) => {
            out(&format!("Receiver {who} 0x{handle:04X}: empty"));
            None
        }
        Ok(Some(s)) => {
            out(&format!("Receiver {who} 0x{handle:04X}: {}", s.describe()));
            Some(s)
        }
        Err(e) => {
            out(&format!("Receiver {who} 0x{handle:04X}: {e}"));
            None
        }
    }
}

/// Finds and connects the receiver, watches its Broadcast Receive States
/// and takes a source left from before off it, but one of Broadcast_ID
/// `keep` (connected again while it runs: [`Link::kept`]). `turn`: held
/// throughout; `cancel`: nothing done when it holds once `turn` is had.
fn connect(
    host: &BtHost,
    i: At,
    who: &str,
    cancel: &dyn Fn() -> bool,
    turn: &Mutex<()>,
    out: &dyn Fn(&str),
    keep: Option<u32>,
) -> Option<Link> {
    connect_as(host, i, who, cancel, turn, out, keep, false)
}

/// [`connect`]; `quiet`: its state is left as it is while it is looked for
/// and connected to (one shown playing whose link it closed)
#[allow(clippy::too_many_arguments)]
fn connect_as(
    host: &BtHost,
    i: At,
    who: &str,
    cancel: &dyn Fn() -> bool,
    turn: &Mutex<()>,
    out: &dyn Fn(&str),
    keep: Option<u32>,
    quiet: bool,
) -> Option<Link> {
    use le_audio::defs::{UUID_CHR_BASS_CONTROL_POINT, UUID_CHR_BROADCAST_RECEIVE_STATE, UUID_SERVICE_BASS};
    // Battery Service, Battery Level
    const UUID_SERVICE_BATTERY: u16 = 0x180F;
    const UUID_CHR_BATTERY_LEVEL: u16 = 0x2A19;

    let Some(parsed) = bt_host::parse_addr(who) else {
        out(&format!("Assistant {who}: invalid address"));
        set_phase(i, Phase::Failed, "invalid address");
        return None;
    };
    let _held = turn.lock().unwrap_or_else(|e| e.into_inner());
    if cancel() {
        return None;
    }
    out(&format!("Assistant {who}: looking for it..."));
    if !quiet {
        set_phase(i, Phase::Looking, "");
    }
    let Some(found) = host.le_find(parsed, FIND_TIMEOUT) else {
        out(&format!("Assistant {who}: not seen advertising in {} s", FIND_TIMEOUT.as_secs()));
        if !quiet {
            set_phase(i, Phase::NotFound, "");
        }
        return None;
    };
    if !quiet {
        set_phase(i, Phase::Connecting, "");
    }
    let id = match host.le_connect_bare(found.addr, &found.name, CONNECT_TIMEOUT) {
        Ok(id) => id,
        Err(e) => {
            out(&format!("Assistant {who}: cannot connect: {e}"));
            match e.strip_prefix(bt_host::LE_PAIRING_REFUSED) {
                // Its phase says it: "reason 0x05" beside it
                Some(rest) => set_phase(i, Phase::Refused, rest.trim().trim_matches(['(', ')'])),
                None => set_phase(i, Phase::Failed, &e),
            }
            return None;
        }
    };
    let services = host.le_services(id);
    // Its battery level, when it tells it (shown with its state), and as
    // it changes while it is connected
    let battery = services
        .iter()
        .filter(|s| s.uuid16 == UUID_SERVICE_BATTERY)
        .flat_map(|s| &s.chars)
        .find(|c| c.uuid16 == UUID_CHR_BATTERY_LEVEL)
        .map(|c| c.value_handle);
    // Read now, then as it tells it changes (when it does)
    let battery_watch = battery.and_then(|h| host.le_watch(id, h).ok());
    if let Some(level) =
        battery.and_then(|h| host.le_read(id, h).ok()).and_then(|v| v.first().copied()).filter(|l| *l <= 100)
    {
        let told = if battery_watch.is_some() { "" } else { " (not told as it changes)" };
        out(&format!("Assistant {who}: battery {level}%{told}"));
        update(i, |r| r.battery = Some(level));
    }
    let Some(svc) = services.iter().find(|s| s.uuid16 == UUID_SERVICE_BASS) else {
        out(&format!("Assistant {who}: no BASS"));
        set_phase(i, Phase::NoBass, "");
        host.le_disconnect(id);
        return None;
    };
    let cp = svc.chars.iter().find(|c| c.uuid16 == UUID_CHR_BASS_CONTROL_POINT).map(|c| c.value_handle);
    let states: Vec<u16> =
        svc.chars.iter().filter(|c| c.uuid16 == UUID_CHR_BROADCAST_RECEIVE_STATE).map(|c| c.value_handle).collect();
    let Some(cp) = cp else {
        out(&format!("Assistant {who}: no Broadcast Audio Scan Control Point"));
        set_phase(i, Phase::NoBass, "no control point");
        host.le_disconnect(id);
        return None;
    };
    let mut watches = Vec::new();
    let mut kept = Vec::new();
    for &h in &states {
        match host.le_watch(id, h) {
            Ok(rx) => watches.push((h, rx)),
            Err(e) => out(&format!("Assistant {who}: notifications of 0x{h:04X} not on (0x{e:02X})")),
        }
        let Ok(v) = host.le_read(id, h) else { continue };
        if keep.is_some()
            && let Ok(Some(s)) = bass::parse_receive_state(&v)
            && Some(s.broadcast_id) == keep
        {
            kept.push((h, v));
        } else if let Some(old) = show_state(out, who, h, &v) {
            out(&format!("Assistant {who}: taking source {} off the receiver first", old.source_id));
            take_off(host, id, cp, old.source_id, old.subgroups.len(), who, out);
        }
    }
    let vcs = services.iter().find(|s| s.uuid16 == le_audio::defs::UUID_SERVICE_VCS).and_then(|s| {
        let of = |uuid: u16| s.chars.iter().find(|c| c.uuid16 == uuid).map(|c| c.value_handle);
        Some((of(le_audio::vcp_scale::UUID_VOLUME_STATE)?, of(le_audio::vcp_scale::UUID_VOLUME_CONTROL_POINT)?))
    });
    let volume_watch = vcs.and_then(|(state, _)| host.le_watch(id, state).ok());
    // Where it plays: an earbud of a set takes only its side's BIS
    let locations = services
        .iter()
        .filter(|s| s.uuid16 == le_audio::defs::UUID_SERVICE_PACS)
        .flat_map(|s| &s.chars)
        .find(|c| c.uuid16 == le_audio::defs::UUID_CHR_SINK_AUDIO_LOCATIONS)
        .and_then(|c| host.le_read(id, c.value_handle).ok())
        .and_then(|v| <[u8; 4]>::try_from(v.get(..4)?).ok())
        .map(u32::from_le_bytes);
    let link = Link { id, cp, watches, kept, vcs, volume_watch, battery_watch, locations };
    link.show_changes(who, out);
    out(&format!("Assistant {who}: ready"));
    set_phase(i, Phase::Ready, "");
    Some(link)
}

/// Modify Source (PA off, no BIS) and Remove Source
fn take_off(host: &BtHost, id: LeDeviceId, cp: u16, source_id: u8, subgroups: usize, who: &str, out: &dyn Fn(&str)) {
    let off = vec![0; subgroups];
    let modify = bass::modify_source(source_id, bass::PA_SYNC_OFF, bass::PA_INTERVAL_UNKNOWN, &off);
    if let Err(e) = host.le_write(id, cp, modify) {
        out(&format!("Assistant {who}: Modify Source refused (0x{e:02X})"));
    }
    std::thread::sleep(Duration::from_millis(500));
    if let Err(e) = host.le_write(id, cp, bass::remove_source(source_id)) {
        out(&format!("Assistant {who}: Remove Source refused (0x{e:02X})"));
    }
    std::thread::sleep(Duration::from_millis(300));
}

impl Link {
    fn show_changes(&self, who: &str, out: &dyn Fn(&str)) {
        for (h, rx) in &self.watches {
            while let Ok(v) = rx.try_recv() {
                show_state(out, who, *h, &v);
            }
        }
    }
}

/// The source to add: waits for the broadcast's BIGs; Err (why) when the
/// job's broadcast or BIS are not there
fn source_of(
    side: &dyn BroadcastSide,
    job: &Job,
    stopped: &dyn Fn() -> bool,
) -> Result<(BroadcastGroup, bass::Source), String> {
    let until = Instant::now() + BROADCAST_TIMEOUT;
    let groups = loop {
        let g = side.groups();
        if !g.is_empty() {
            break g;
        }
        if stopped() || Instant::now() > until {
            return Err("the broadcast did not start".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let Some(g) = groups.into_iter().nth(job.broadcast) else {
        return Err(format!("the layout has fewer than {} broadcast(s)", job.broadcast + 1));
    };
    let (addr, random) = g.advertiser_address(side.public_of(job.broadcast));
    let wanted: u32 = job.bis.iter().filter(|&&b| b > 0).fold(0, |m, &b| m | 1 << (b - 1));
    let bis_sync: Vec<u32> = g
        .subgroup_bis()
        .iter()
        .map(|&m| if job.bis.is_empty() { bass::BIS_NO_PREFERENCE } else { m & wanted })
        .collect();
    if !job.bis.is_empty() && bis_sync.iter().all(|&m| m == 0) {
        return Err(format!("\"{}\" has BIS 1-{} only", g.name, g.bis.len()));
    }
    let source = bass::Source {
        addr_type: u8::from(random),
        addr,
        adv_sid: g.sid,
        broadcast_id: g.broadcast_id,
        pa_sync: bass::PA_SYNC_NO_PAST,
        pa_interval: bass::PA_INTERVAL_UNKNOWN,
        bis_sync,
    };
    Ok((g, source))
}

/// A saved LE Audio device an assistant can tell
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub address: String,
    pub name: String,
    /// BASS among the GATT services kept at its last connection; None:
    /// none kept (never connected)
    pub bass: Option<bool>,
}

/// The saved LE Audio devices (le_audio_devices.txt), and the classic ones
/// whose LE side has BASS without LE Audio streaming (an Auracast receiver
/// only, [`crate::le_gatt_check::Outcome::BroadcastSink`]), each with
/// whether it has BASS as far as known: those with first, then not known,
/// then without; by name within each
pub fn candidates(config_dir: &std::path::Path) -> Vec<Candidate> {
    let cache = crate::paths::pairing_dir(config_dir).join(bt_host::le_gatt_cache::FILE_NAME);
    const BASS: &str = "0000184f-0000-1000-8000-00805f9b34fb";
    let mut list: Vec<Candidate> = crate::devices::load_le(config_dir)
        .into_iter()
        .map(|d| {
            let bass = bt_host::le_gatt_cache::service_uuids(&cache, &d.address).map(|u| u.iter().any(|s| s == BASS));
            Candidate { address: d.address, name: d.name, bass }
        })
        .collect();
    let codecs = crate::devices::load_codecs(config_dir);
    for d in crate::devices::load(config_dir) {
        // BASS as the codec record tells it, or among the GATT services kept
        // at its last LE connection (a BASS-only speaker such as the
        // Avantree Harmony has only the latter)
        let sink = codecs.get(&d.address.to_uppercase()).and_then(|k| k.le_gatt).and_then(|r| r.bass) == Some(true)
            || bt_host::le_gatt_cache::service_uuids(&cache, &d.address).is_some_and(|u| u.iter().any(|s| s == BASS));
        if sink && !list.iter().any(|c| c.address.eq_ignore_ascii_case(&d.address)) {
            list.push(Candidate { address: d.address, name: d.name, bass: Some(true) });
        }
    }
    let rank = |b: Option<bool>| match b {
        Some(true) => 0,
        None => 1,
        Some(false) => 2,
    };
    list.sort_by(|a, b| {
        rank(a.bass).cmp(&rank(b.bass)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list
}

/// The BIS (1-based) a receive state reports synchronized to, over its
/// subgroups
fn synced_bis(s: &bass::ReceiveState) -> Vec<u8> {
    let mut v: Vec<u8> = s
        .subgroups
        .iter()
        .filter(|g| g.bis_sync != bass::BIS_NO_PREFERENCE)
        .flat_map(|g| (0..31u8).filter(move |b| g.bis_sync & (1 << b) != 0).map(|b| b + 1))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The receiver reports every BIS it was asked (`asked` empty: it picks,
/// so any)
fn plays_all_asked(asked: &[u8], synced: &[u8]) -> bool {
    !synced.is_empty() && asked.iter().all(|b| synced.contains(b))
}

/// The receivers whose media commands are ignored while the broadcast runs:
/// those not let to control it ([`Job::control`])
fn silenced(jobs: &[Job]) -> Vec<[u8; 6]> {
    jobs.iter().filter(|j| !j.control).filter_map(|j| bt_host::parse_addr(&j.address)).collect()
}

/// The setting of the receivers let to control the player changed: those
/// of the broadcast running (or last run) not in `allowed` are ignored
/// from now on, while it is on air
pub fn apply_control(allowed: &[String]) {
    let list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    let silenced = list
        .1
        .iter()
        .filter(|r| !allowed.iter().any(|a| a.eq_ignore_ascii_case(&r.address)))
        .filter_map(|r| bt_host::parse_addr(&r.address))
        .collect();
    bt_host::set_silenced_receivers(silenced);
}

/// The Audio Location bit of an output named as the API names it (FL,
/// RR, ...); 0: none (mono, subwoofer)
fn location_bit(name: &str) -> u32 {
    match channel_source(name) {
        Some(ChannelSource::Left) => 0x01,
        Some(ChannelSource::Right) => 0x02,
        Some(ChannelSource::Center) => 0x04,
        Some(ChannelSource::RearLeft) => 0x10,
        Some(ChannelSource::RearRight) => 0x20,
        _ => 0,
    }
}

/// Audio Locations on the left: front, back, front-left-of-centre, side,
/// top front, top back, top side
const LEFT_SIDE: u32 = 0x1 | 0x10 | 0x40 | 0x400 | 0x1000 | 0x10000 | 0x40000;
/// Their right counterparts
const RIGHT_SIDE: u32 = LEFT_SIDE << 1;

/// The BIS (and their outputs) of `job` at the receiver's own locations:
/// an earbud of JBL Tour Pro 3 (FR) asked for BIS 1 (FL) and 2 (FR) took
/// BIS 1, the first allowed, not its side's. None at its locations: those
/// on its side when it has one side only (the earbuds as the rear pair, RL
/// RR, at FL and FR). Unchanged when it tells no location, none of the
/// job's outputs matches, or all do.
fn narrow_to(job: &Job, locations: Option<u32>) -> Option<Job> {
    let loc = locations.filter(|&l| l != 0)?;
    if job.channels.len() != job.bis.len() {
        return None;
    }
    let at = |want: u32| -> Vec<usize> {
        (0..job.bis.len()).filter(|&k| location_bit(&job.channels[k]) & want != 0).collect()
    };
    let mut keep = at(loc);
    if keep.is_empty() {
        let side = match (loc & LEFT_SIDE != 0, loc & RIGHT_SIDE != 0) {
            (true, false) => LEFT_SIDE,
            (false, true) => RIGHT_SIDE,
            _ => 0,
        };
        keep = at(side);
    }
    if keep.is_empty() || keep.len() == job.bis.len() {
        return None;
    }
    Some(Job {
        bis: keep.iter().map(|&k| job.bis[k]).collect(),
        channels: keep.iter().map(|&k| job.channels[k].clone()).collect(),
        ..job.clone()
    })
}

/// [`narrow_to`], told and shown with the receiver
fn own_side(i: At, job: &Job, locations: Option<u32>, out: &dyn Fn(&str)) -> Job {
    let Some(own) = narrow_to(job, locations) else { return job.clone() };
    out(&format!(
        "Assistant {}: its locations 0x{:08X}: BIS {:?} of {:?} only",
        job.address,
        locations.unwrap_or(0),
        own.bis,
        job.bis
    ));
    update(i, |r| {
        r.asked = own.bis.clone();
        r.channels = own.channels.clone();
    });
    own
}

/// A set's other members as receivers of their own, with the same BIS and
/// settings: each earbud of JBL Tour Pro 3 is a receiver with its own BASS
/// and takes its side's BIS by its location; told only one of them, the
/// other stayed silent (until it took the source from its twin after a
/// trip to the case). `group_of`: the members of the set an address
/// belongs to, with it.
pub fn with_set_members(jobs: Vec<Job>, group_of: impl Fn(&str) -> Option<Vec<String>>) -> Vec<Job> {
    let mut all: Vec<Job> = Vec::with_capacity(jobs.len());
    for j in &jobs {
        all.push(j.clone());
        for m in group_of(&j.address).unwrap_or_default() {
            let m = m.trim().to_ascii_uppercase();
            if all.iter().chain(&jobs).any(|x| x.address == m) {
                continue;
            }
            // Right after it: shown under its name
            all.push(Job { address: m, volume: None, set_of: Some(j.address.clone()), ..j.clone() });
        }
    }
    all
}

/// The phase of the receiver at `i` now
fn phase_of(i: At) -> Option<Phase> {
    let list = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    (list.0 == i.run).then(|| list.1.get(i.index).map(|r| r.phase)).flatten()
}

/// A receiver not reached with the others: looked for again while the
/// broadcast runs, every [`LATE_RETRY_EVERY`] with [`Job::check`] (not one
/// without BASS: it never will be) and at once when [`reconnect`] asks.
/// None: the broadcast stopped first.
fn connect_later(
    host: &BtHost,
    side: &dyn BroadcastSide,
    i: At,
    job: &Job,
    stopped: &dyn Fn() -> bool,
    turn: &Mutex<()>,
    out: &dyn Fn(&str),
) -> Option<Link> {
    let who = job.address.as_str();
    let mut next = Instant::now() + LATE_RETRY_EVERY;
    // No groups for a moment (a call to the stack that timed out) is not
    // the broadcast's end
    let mut gone_since: Option<Instant> = None;
    loop {
        if side.groups().is_empty() {
            if gone_since.get_or_insert_with(Instant::now).elapsed() >= GONE_AFTER {
                return None;
            }
        } else {
            gone_since = None;
        }
        if stopped() || superseded(i.run) {
            return None;
        }
        let kicked = take_kick(i);
        // Asking again would get the same no, holding a link beside the BIG
        let hopeless = matches!(phase_of(i), Some(Phase::NoBass | Phase::Refused));
        if kicked || (job.check && !hopeless && Instant::now() >= next) {
            out(&format!("Assistant {who}: looking for it again{}", if kicked { " (asked)" } else { "" }));
            if let Some(l) = connect(host, i, who, stopped, turn, out, None) {
                return Some(l);
            }
            next = Instant::now() + LATE_RETRY_EVERY;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// One receiver from connection to stop (see the module's description)
#[allow(clippy::too_many_arguments)]
fn assist(
    host: &BtHost,
    side: &dyn BroadcastSide,
    i: At,
    job: &Job,
    stopped: &dyn Fn() -> bool,
    turn: &Mutex<()>,
    start: &Barrier,
    out: &dyn Fn(&str),
) {
    let who = job.address.as_str();
    let first = connect(host, i, who, stopped, turn, out, None);
    let mut own = first.as_ref().map(|l| own_side(i, job, l.locations, out));
    let mut plan = own.as_ref().map(|j| source_of(side, j, stopped));
    start.wait();
    let mut link = match first {
        Some(l) => l,
        None => {
            // Not reached with the others: joins while the broadcast runs
            let Some(l) = connect_later(host, side, i, job, stopped, turn, out) else { return };
            let j = own_side(i, job, l.locations, out);
            plan = Some(source_of(side, &j, stopped));
            own = Some(j);
            l
        }
    };
    let own = own.unwrap_or_else(|| job.clone());
    let job = &own;
    let (g, source) = match plan {
        Some(Ok(p)) if !stopped() => p,
        other => {
            // Not a failure when the stop came first
            if let Some(Err(e)) = other
                && !stopped()
            {
                out(&format!("Assistant {who}: {e}"));
                set_phase(i, Phase::Failed, &e);
            }
            host.le_disconnect(link.id);
            return;
        }
    };
    let (mut id, mut cp) = (link.id, link.cp);
    // Its Volume Control answers (see write_volume)
    let mut vcs_answers = true;
    link.show_changes(who, out);
    out(&format!(
        "Assistant {who}: Add Source \"{}\" (Broadcast_ID 0x{:06X}, SID {}, {} address, BIS_Sync {:08X?})",
        g.name,
        g.broadcast_id,
        g.sid,
        if source.addr_type != 0 { "random" } else { "public" },
        source.bis_sync
    ));
    set_phase(i, Phase::Added, "");
    if let Err(e) = host.le_write(id, cp, bass::add_source(&source)) {
        out(&format!("Assistant {who}: Add Source refused (0x{e:02X})"));
        set_phase(i, Phase::Failed, &format!("Add Source refused (0x{e:02X})"));
    }
    // Its own volume after the source: a receiver that hangs on it (no
    // answer) has the broadcast already
    settle_volume(host, i, &link, who, out, &mut vcs_answers);
    let mut source_id = None;
    let mut code_sent = false;
    let mut seen_groups = false;
    let mut playing_since: Option<Instant> = None;
    // Playing every BIS asked (not only the first of a stereo pair)
    let mut all_asked = false;
    // [`Job::leave`]: the link is closed, the receiver plays on
    let mut left = false;
    // The link slowed once it plays ([`SLOW_INTERVAL`]); when to log the
    // interval it got
    let mut slowed = false;
    let mut slow_check: Option<Instant> = None;
    // It played: losing the BIS later (with or without the PA) is told again ([`Resync`])
    let mut played = false;
    let mut lost_since: Option<Instant> = None;
    // Lost with the PA too (not synchronized to it any more)
    let mut lost_pa = false;
    // It left its BIS by itself (its pause) and may control the player:
    // left as it is until it plays again
    let mut paused = false;
    // Off its BIS by itself or by [`mute`]: not told again
    let mut muted = false;
    // Since when it is out of its BIS with the PA kept: its own pause once
    // that lasted OWN_PAUSE_AFTER (a moment out is the BIG's doing)
    let mut out_of_bis: Option<Instant> = None;
    // Its volume being put back to this (its buttons moved the broadcast's)
    let mut restoring: Option<u8> = None;
    // Its volume buttons' step, as the broadcast's
    let mut volume_step: i16 = 8;
    let mut resyncs = 0u32;
    let mut last_resync: Option<Instant> = None;
    // The link down at this many checks in a row; when to connect again
    let mut link_check = Instant::now();
    let mut down_checks = 0u32;
    let mut reconnect_at: Option<Instant> = None;
    // It closed the link by itself while it played: shown playing, looked
    // for every [`UNLINKED_LOOK_EVERY`]
    let mut unlinked = false;
    // Receive states read when it was connected again
    let mut read: Vec<(u16, Vec<u8>)> = Vec::new();
    // [`Job::check`] with [`Job::leave`]: when its closed link was last
    // looked at; connected again to look, since when (closed again after
    // [`REJOIN_FOR`] if it does not play)
    let mut last_look = Instant::now();
    let mut rejoined: Option<Instant> = None;
    // [`reconnect`] asked while connected: the source is told again at once
    let mut readd_now = false;
    // A volume asked while its link was closed: connected to for it
    let mut volume_look = false;
    // The last Reconnect acted on: another within KICK_AGAIN is left (each
    // one takes the source off and on again: silence on that speaker)
    let mut last_kick: Option<Instant> = None;
    while !stopped() {
        let mut idle = true;
        let mut kicked = take_kick(i);
        if kicked && last_kick.is_some_and(|t| t.elapsed() < KICK_AGAIN) {
            out(&format!("Assistant {who}: asked to reach it again too soon after the last; left"));
            kicked = false;
        }
        if kicked {
            last_kick = Some(Instant::now());
            out(&format!("Assistant {who}: asked to reach it again"));
            if !left {
                if host.le_connected(id) {
                    readd_now = true;
                } else {
                    (down_checks, reconnect_at) = (down_checks.max(2), None);
                }
            }
        }
        // Muted or unmuted from the app: off its BIS (PA kept) or back on
        if let Some(m) = take_mute(i) {
            match source_id {
                Some(sid) if !left && host.le_connected(id) => {
                    let bis = if m { vec![0; source.bis_sync.len()] } else { source.bis_sync.clone() };
                    out(&format!("Assistant {who}: {} as asked", if m { "muted" } else { "unmuted" }));
                    let w = bass::modify_source(sid, source.pa_sync, source.pa_interval, &bis);
                    if let Err(e) = host.le_write(id, cp, w) {
                        out(&format!("Assistant {who}: Modify Source refused (0x{e:02X})"));
                    }
                    // Shown its own pause (Xiaomi Buds 5 without control):
                    // shown playing, it comes back to its BIS only on that
                    if !m
                        && let Some(a) = bt_host::parse_addr(&job.address)
                        && host.le_resume_receiver(a)
                    {
                        out(&format!("Assistant {who}: shown playing again (its own pause was kept to it)"));
                    }
                    // Its own pause is over once muted from here: no Play at its return
                    (muted, paused) = (m, false);
                    update(i, |r| r.muted = m);
                    (lost_since, resyncs, last_resync) = (None, 0, None);
                }
                _ => out(&format!(
                    "Assistant {who}: not connected with the source: {} not sent",
                    if m { "mute" } else { "unmute" }
                )),
            }
        }
        if let Some(v) = take_volume(i) {
            if !left && host.le_connected(id) && vcs_answers {
                vcs_answers = write_volume(host, i, &link, v, who, out);
            } else if left {
                volume_look = true;
            }
            // A link down (not closed on purpose): set when connected again
        }
        if left && (kicked || volume_look || (job.check && last_look.elapsed() >= CHECK_EVERY)) {
            last_look = Instant::now();
            volume_look = false;
            out(&format!("Assistant {who}: connecting again to see that it plays"));
            if let Some(mut l) = connect(host, i, who, stopped, turn, out, Some(g.broadcast_id)) {
                read = std::mem::take(&mut l.kept);
                (id, cp) = (l.id, l.cp);
                link = l;
                settle_volume(host, i, &link, who, out, &mut vcs_answers);
                left = false;
                rejoined = Some(Instant::now());
                (down_checks, reconnect_at) = (0, None);
                (lost_since, resyncs, last_resync) = (None, 0, None);
                (slowed, slow_check, playing_since) = (false, None, None);
                // It played: without BIS now it is told again
                played = true;
                if read.is_empty() {
                    out(&format!("Assistant {who}: it has no source of the broadcast; Add Source again"));
                    if let Err(e) = host.le_write(id, cp, bass::add_source(&source)) {
                        out(&format!("Assistant {who}: Add Source refused (0x{e:02X})"));
                    }
                    (source_id, code_sent) = (None, false);
                }
            }
            continue;
        }
        // Its volume changed on the speaker (or by a write): shown as it
        // is, and one changed on the speaker is kept as its own
        // Its battery level as it changes
        if let Some(rx) = &link.battery_watch {
            while let Ok(v) = rx.try_recv() {
                if let Some(&level) = v.first().filter(|l| **l <= 100) {
                    update(i, |r| r.battery = Some(level));
                }
            }
        }
        if let Some(rx) = &link.volume_watch {
            while let Ok(v) = rx.try_recv() {
                if let Some(s) = VolumeState::parse(&v) {
                    let mut was = None;
                    update(i, |r| was = r.volume.replace(s.setting));
                    // Its own level put back (below): told back, nothing more
                    if restoring.take() == Some(s.setting) {
                        continue;
                    }
                    // Its buttons move the broadcast's volume, its own level
                    // is put back: the balance stays
                    if let Some(w) = was.filter(|w| *w != s.setting)
                        && sync_master_volume()
                        && controls(&job.address)
                    {
                        let delta = master_delta(w, s.setting, &mut volume_step);
                        let w = in_range(w);
                        out(&format!(
                            "Assistant {who}: its volume {w} -> {}: the broadcast's volume {delta:+}, its own put back",
                            s.setting
                        ));
                        master_step(delta);
                        restoring = Some(w);
                        if !write_volume(host, i, &link, w, who, out) {
                            restoring = None;
                        }
                        continue;
                    }
                    if was.is_some_and(|w| w != s.setting) {
                        keep_volume(i, s.setting);
                        if let Some(config) = &job.config
                            && let Err(e) = save_volume(config, &job.address, s.setting)
                        {
                            out(&format!("Assistant {who}: its volume not saved ({e})"));
                        }
                    }
                }
            }
        }
        // The option turned on while it plays: into 1..99 %
        if vcs_answers && restoring.is_none() && link.vcs.is_some() {
            let mut now = None;
            update(i, |r| now = r.volume);
            if let Some(v) = now.filter(|v| in_range(*v) != *v) {
                vcs_answers = write_volume(host, i, &link, v, who, out);
            }
        }
        let mut got = std::mem::take(&mut read);
        for (h, rx) in &link.watches {
            while let Ok(v) = rx.try_recv() {
                got.push((*h, whole(host, link.id, *h, v)));
            }
        }
        for (h, v) in got {
            {
                idle = false;
                let Some(s) = show_state(out, who, h, &v) else { continue };
                if s.broadcast_id != g.broadcast_id {
                    continue;
                }
                source_id = Some(s.source_id);
                let bis = synced_bis(&s);
                let (phase, detail) = if !bis.is_empty() {
                    (Phase::Playing, "")
                } else if s.big_encryption == BIG_BAD_CODE {
                    (Phase::Failed, "wrong Broadcast_Code")
                } else if s.pa_sync == PA_SYNCHRONIZED {
                    (Phase::Synced, "")
                } else if s.pa_sync == PA_SYNC_FAILED {
                    (Phase::Failed, "cannot synchronize to the broadcast")
                } else {
                    (Phase::Added, "")
                };
                if phase != Phase::Playing {
                    playing_since = None;
                } else if playing_since.is_none() {
                    playing_since = Some(Instant::now());
                }
                if phase == Phase::Playing {
                    if resyncs > 0 || paused {
                        out(&format!("Assistant {who}: it plays again"));
                    }
                    // Back from its own pause: the player goes on
                    // Not when its control was taken away meanwhile
                    if paused
                        && let Some(a) = bt_host::parse_addr(&job.address)
                        && !bt_host::receiver_silenced(&a)
                    {
                        host.le_player_command(a, le_audio::mcp_model::OP_PLAY);
                    }
                    (paused, muted, out_of_bis) = (false, false, None);
                    update(i, |r| r.muted = false);
                    played = true;
                    (lost_since, resyncs, last_resync) = (None, 0, None);
                } else if played && left_its_bis(&s) && (muted || !side.set_up_within(SET_UP_SETTLES)) {
                    if !muted && out_of_bis.get_or_insert_with(Instant::now).elapsed() < OWN_PAUSE_AFTER {
                        // Looked at again below, without a new state
                    } else if !muted {
                        out_of_bis = None;
                        muted = true;
                        update(i, |r| r.muted = true);
                        if controls(&job.address) {
                            out(&format!(
                                "Assistant {who}: it left the BIS with the PA kept (its pause): left as it is"
                            ));
                            // It sends no command (Xiaomi Buds 5): the player pauses
                            if let Some(a) = bt_host::parse_addr(&job.address) {
                                host.le_player_command(a, le_audio::mcp_model::OP_PAUSE);
                            }
                            paused = true;
                        } else {
                            out(&format!(
                                "Assistant {who}: it left the BIS with the PA kept (muted on it): left as it is"
                            ));
                        }
                    }
                    (lost_since, resyncs, last_resync) = (None, 0, None);
                } else if played && matches!(phase, Phase::Synced | Phase::Added) {
                    // Without the PA too it is told the same way (its link
                    // was down when the BIG was set up again)
                    lost_pa = phase == Phase::Added;
                    lost_since.get_or_insert_with(Instant::now);
                } else {
                    lost_since = None;
                }
                all_asked = plays_all_asked(&job.bis, &bis);
                set_bis(i, bis);
                // Left its BIS by itself: paused (let to control the player)
                // or muted on it (told again)
                let detail = match () {
                    _ if phase != Phase::Synced => detail,
                    _ if paused => "paused on it",
                    _ if muted => "muted on it",
                    _ => detail,
                };
                set_phase(i, phase, detail);
                if s.big_encryption == 1 && !code_sent {
                    match &job.code {
                        Some(code) => {
                            code_sent = true;
                            out(&format!("Assistant {who}: Set Broadcast_Code"));
                            if let Err(e) =
                                host.le_write(id, cp, bass::set_broadcast_code(s.source_id, code.as_bytes()))
                            {
                                out(&format!("Assistant {who}: Set Broadcast_Code refused (0x{e:02X})"));
                            }
                        }
                        None => set_phase(i, phase, "asks for a Broadcast_Code"),
                    }
                }
            }
        }
        // Out of its BIS a while: its own pause or mute, unless the BIGs
        // were set up again meanwhile (then it is told again)
        if !muted && out_of_bis.is_some_and(|t| t.elapsed() >= OWN_PAUSE_AFTER) {
            out_of_bis = None;
            if side.set_up_within(SET_UP_SETTLES + OWN_PAUSE_AFTER) {
                lost_since.get_or_insert_with(Instant::now);
            } else {
                muted = true;
                update(i, |r| r.muted = true);
                if controls(&job.address) {
                    out(&format!("Assistant {who}: it left the BIS with the PA kept (its pause): left as it is"));
                    // It sends no command (Xiaomi Buds 5): the player pauses
                    if let Some(a) = bt_host::parse_addr(&job.address) {
                        host.le_player_command(a, le_audio::mcp_model::OP_PAUSE);
                    }
                    paused = true;
                } else {
                    out(&format!("Assistant {who}: it left the BIS with the PA kept (muted on it): left as it is"));
                }
                set_phase(i, Phase::Synced, if paused { "paused on it" } else { "muted on it" });
            }
        }
        // Its PAUSE / PLAY to the player come between its states
        set_paused_by_command(i, &job.address);
        let wait = if all_asked { LEAVE_AFTER } else { LEAVE_AFTER_OTHER_BIS };
        if job.leave && !left && playing_since.is_some_and(|t| t.elapsed() >= wait) {
            out(&format!("Assistant {who}: it plays; closing the link (the receiver keeps the broadcast)"));
            set_phase(i, Phase::Playing, "link closed");
            host.le_disconnect(id);
            left = true;
        }
        if !job.leave && !slowed && playing_since.is_some_and(|t| t.elapsed() >= wait) {
            slowed = true;
            if !slow_link_off() {
                let before = host.le_link_interval(id);
                match host.le_set_link_interval(id, SLOW_INTERVAL, SLOW_TIMEOUT) {
                    Ok(()) => {
                        out(&format!(
                            "Assistant {who}: it plays; connection interval {} -> {} ms",
                            before.map_or("?".into(), |i| format!("{}", f32::from(i) * 1.25)),
                            f32::from(SLOW_INTERVAL) * 1.25
                        ));
                        slow_check = Some(Instant::now() + SLOW_CHECK_AFTER);
                    }
                    Err(e) => out(&format!("Assistant {who}: slower connection interval not sent (0x{e:02X})")),
                }
            }
        }
        if slow_check.is_some_and(|t| Instant::now() >= t) {
            slow_check = None;
            let now = host.le_link_interval(id).map_or("?".into(), |i| format!("{}", f32::from(i) * 1.25));
            out(&format!("Assistant {who}: connection interval now {now} ms"));
        }
        if !left && link_check.elapsed() >= LINK_CHECK_EVERY {
            link_check = Instant::now();
            down_checks = if host.le_connected(id) { 0 } else { down_checks + 1 };
        }
        if !left && down_checks >= 2 && reconnect_at.is_none_or(|t| Instant::now() >= t) {
            if reconnect_at.is_none() {
                let reason = host.le_down_reason(id);
                unlinked = playing_since.is_some() && reason == Some(REMOTE_USER_TERMINATED);
                if unlinked {
                    out(&format!(
                        "Assistant {who}: it closed the link while playing (0x13); shown playing, looked for every {} s",
                        UNLINKED_LOOK_EVERY.as_secs()
                    ));
                    set_phase(i, Phase::Playing, LINK_CLOSED_BY_IT);
                } else {
                    out(&format!("Assistant {who}: its link went down; connecting again"));
                }
            }
            match connect_as(host, i, who, stopped, turn, out, Some(g.broadcast_id), unlinked) {
                Some(mut l) => {
                    unlinked = false;
                    read = std::mem::take(&mut l.kept);
                    (id, cp) = (l.id, l.cp);
                    link = l;
                    settle_volume(host, i, &link, who, out, &mut vcs_answers);
                    (down_checks, reconnect_at) = (0, None);
                    (lost_since, resyncs, last_resync) = (None, 0, None);
                    // Slowed again once it plays
                    (slowed, slow_check, playing_since) = (false, None, None);
                    if read.is_empty() {
                        // It dropped the source: added again
                        out(&format!("Assistant {who}: it has no source of the broadcast; Add Source again"));
                        if let Err(e) = host.le_write(id, cp, bass::add_source(&source)) {
                            out(&format!("Assistant {who}: Add Source refused (0x{e:02X})"));
                        }
                        (source_id, code_sent) = (None, false);
                    }
                }
                None => {
                    let every = if unlinked { UNLINKED_LOOK_EVERY } else { RECONNECT_EVERY };
                    reconnect_at = Some(Instant::now() + every);
                }
            }
            continue;
        }
        // Connected again to look and still not playing: closed again,
        // looked at later
        if let Some(t) = rejoined {
            if left || playing_since.is_some() {
                rejoined = None;
            } else if t.elapsed() >= REJOIN_FOR {
                out(&format!("Assistant {who}: it does not play; closing the link, looked at again later"));
                set_phase(i, Phase::Failed, "does not play");
                set_bis(i, Vec::new());
                host.le_disconnect(id);
                (left, rejoined) = (true, None);
                continue;
            }
        }
        let due = match (lost_since, source_id) {
            _ if left || down_checks != 0 => None,
            (_, None) => None,
            (_, Some(_)) if readd_now => Some(Resync::ReAdd),
            (Some(lost), Some(_)) => resync_due(lost.elapsed(), resyncs, last_resync.map(|t| t.elapsed()), job.check),
            (None, Some(_)) => None,
        };
        // A Reconnect is acted on here or not at all: one asked before the
        // source was added (or while the link went down) never fires later
        readd_now = false;
        if let (Some(how), Some(sid)) = (due, source_id) {
            resyncs += 1;
            last_resync = Some(Instant::now());
            let tries = if resyncs <= RESYNC_TRIES {
                format!("{resyncs} of {RESYNC_TRIES}")
            } else {
                format!("try {resyncs}, every {} s", RESYNC_LATER.as_secs())
            };
            match lost_since {
                Some(lost) => out(&format!(
                    "Assistant {who}: no BIS for {} ms (PA {}): {how:?} ({tries})",
                    lost.elapsed().as_millis(),
                    if lost_pa { "lost" } else { "kept" }
                )),
                None => out(&format!("Assistant {who}: told the source again as asked: {how:?}")),
            }
            let modify = |bis: &[u32]| {
                let m = bass::modify_source(sid, source.pa_sync, source.pa_interval, bis);
                if let Err(e) = host.le_write(id, cp, m) {
                    out(&format!("Assistant {who}: Modify Source refused (0x{e:02X})"));
                }
            };
            match how {
                Resync::Modify => modify(&source.bis_sync),
                Resync::Toggle => {
                    modify(&vec![0; source.bis_sync.len()]);
                    std::thread::sleep(Duration::from_millis(500));
                    modify(&source.bis_sync);
                }
                Resync::ReAdd => {
                    // PA off first: a receiver synchronized to it keeps the
                    // source on a bare Remove (Xiaomi Buds 5 then held two
                    // sources of the broadcast and played neither)
                    take_off(host, id, cp, sid, source.bis_sync.len(), who, out);
                    std::thread::sleep(Duration::from_millis(500));
                    if let Err(e) = host.le_write(id, cp, bass::add_source(&source)) {
                        out(&format!("Assistant {who}: Add Source refused (0x{e:02X})"));
                    }
                    // A new source: it asks for the Broadcast_Code again
                    code_sent = false;
                }
            }
        }
        // The broadcast gone (stopped elsewhere): nothing left to play
        let up = !side.groups().is_empty();
        if up {
            seen_groups = true;
        } else if seen_groups {
            break;
        }
        if idle {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    if left {
        // No link to take the source off through: the receiver drops the
        // broadcast by itself once it is gone
        set_bis(i, Vec::new());
        set_phase(i, Phase::Done, "link closed");
        return;
    }
    let mut detail = "";
    if let Some(sid) = source_id {
        if host.le_connected(id) {
            out(&format!("Assistant {who}: taking the source off the receiver"));
            take_off(host, id, cp, sid, source.bis_sync.len(), who, out);
            link.show_changes(who, out);
        } else {
            // Connected again, it is taken off as one left from before
            out(&format!("Assistant {who}: its link is down; connecting again to take the source off"));
            let until = Instant::now() + TAKE_OFF_WITHIN;
            let cancel = || superseded(i.run) || Instant::now() > until;
            loop {
                if let Some(l) = connect(host, i, who, &cancel, turn, out, None) {
                    id = l.id;
                    break;
                }
                if cancel() {
                    out(&format!("Assistant {who}: not reached; the source stays on it"));
                    detail = "not reached at the stop";
                    break;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            if superseded(i.run) {
                // A new broadcast's assistant has this receiver now, and a
                // device keeps its id: its link is not this one's to close
                return;
            }
        }
    }
    set_bis(i, Vec::new());
    set_phase(i, Phase::Done, detail);
    host.le_disconnect(id);
}

#[cfg(test)]
mod tests {
    use le_audio::broadcast::{PairMode, SingleMode};

    use super::*;

    #[test]
    fn a_volume_step_at_the_end_takes_the_steps_before() {
        let mut last = 8;
        assert_eq!(master_delta(191, 223, &mut last), 16);
        assert_eq!(last, 16);
        assert_eq!(master_delta(252, 255, &mut last), 16);
        assert_eq!(master_delta(3, 0, &mut last), -16);
        assert_eq!(master_delta(100, 101, &mut last), 1);
    }

    #[test]
    fn a_classic_device_with_bass_only_is_a_candidate() {
        let dir = std::env::temp_dir().join(format!("bluecaster-bass-sink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::devices::save(&dir, "00:11:22:33:44:01", "Speaker").unwrap();
        crate::devices::save(&dir, "00:11:22:33:44:02", "Headphones").unwrap();
        let mut codecs = std::collections::BTreeMap::new();
        let sink = crate::le_gatt_check::Record::after(None, 1, crate::le_gatt_check::Outcome::BroadcastSink);
        let none = crate::le_gatt_check::Record::after(None, 1, crate::le_gatt_check::Outcome::NoLeAudio);
        codecs.insert(
            "00:11:22:33:44:01".to_string(),
            crate::stream::KnownCodecs { le_gatt: sink, ..Default::default() },
        );
        codecs.insert(
            "00:11:22:33:44:02".to_string(),
            crate::stream::KnownCodecs { le_gatt: none, ..Default::default() },
        );
        crate::devices::save_codecs(&dir, &codecs).unwrap();
        let list = candidates(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(list, [Candidate { address: "00:11:22:33:44:01".into(), name: "Speaker".into(), bass: Some(true) }]);
    }

    fn job(address: &str, control: bool) -> Job {
        Job {
            address: address.into(),
            name: "JBL".into(),
            broadcast: 0,
            bis: vec![1, 2],
            channels: vec!["FL".into(), "FR".into()],
            volume: Some(90),
            config: None,
            code: None,
            leave: false,
            check: true,
            control,
            set_of: None,
        }
    }

    #[test]
    fn each_earbud_of_a_set_is_told_with_the_same_bis() {
        let set = ["24:C4:06:41:21:6F".to_string(), "24:c4:06:44:32:ef".to_string()];
        let group_of = |a: &str| set.iter().any(|m| m.eq_ignore_ascii_case(a)).then(|| set.to_vec());
        let jobs = with_set_members(vec![job("24:C4:06:41:21:6F", false), job("11:22:33:44:55:66", true)], group_of);
        let addresses: Vec<&str> = jobs.iter().map(|j| j.address.as_str()).collect();
        // The twin right after the earbud chosen
        assert_eq!(addresses, ["24:C4:06:41:21:6F", "24:C4:06:44:32:EF", "11:22:33:44:55:66"]);
        // The twin: same BIS and settings, its own volume unknown
        assert_eq!(jobs[1].bis, [1, 2]);
        assert!(jobs[1].check && !jobs[1].control);
        assert_eq!(jobs[1].volume, None);
        assert_eq!(jobs[1].set_of.as_deref(), Some("24:C4:06:41:21:6F"));
        // Both earbuds chosen: neither twice
        let both = with_set_members(vec![job("24:C4:06:41:21:6F", false), job("24:C4:06:44:32:EF", false)], group_of);
        assert_eq!(both.len(), 2);
    }

    #[test]
    fn an_earbud_is_asked_only_its_side() {
        let j = job("24:C4:06:44:32:EF", false);
        let right = narrow_to(&j, Some(0x2)).unwrap();
        assert_eq!((right.bis, right.channels), (vec![2], vec!["FR".to_string()]));
        // A stereo receiver, one at no output's location, one telling none: as asked
        assert_eq!(narrow_to(&j, Some(0x3)), None);
        assert_eq!(narrow_to(&j, Some(0x30)), None);
        assert_eq!(narrow_to(&j, None), None);
        // The earbuds as the rear pair: by their side
        let rear = Job { bis: vec![3, 4], channels: vec!["RL".into(), "RR".into()], ..j };
        assert_eq!(narrow_to(&rear, Some(0x1)).unwrap().bis, [3]);
        assert_eq!(narrow_to(&rear, Some(0x2)).unwrap().bis, [4]);
        // A stereo receiver at the front locations: as asked
        assert_eq!(narrow_to(&rear, Some(0x3)), None);
    }

    #[test]
    fn a_pause_is_its_bis_left_with_the_pa_kept() {
        let state = |pa_sync, bis_sync| bass::ReceiveState {
            source_id: 1,
            addr_type: 0,
            addr: [0; 6],
            adv_sid: 1,
            broadcast_id: 0x81BE8E,
            pa_sync,
            big_encryption: 0,
            bad_code: None,
            subgroups: vec![bass::ReceiveSubgroup { bis_sync, metadata: Vec::new() }],
        };
        assert!(left_its_bis(&state(PA_SYNCHRONIZED, 0)));
        // Failed to synchronize, the PA lost too, still playing: not its pause
        assert!(!left_its_bis(&state(PA_SYNCHRONIZED, 0xFFFF_FFFF)));
        assert!(!left_its_bis(&state(0, 0)));
        assert!(!left_its_bis(&state(PA_SYNCHRONIZED, 0x4)));
    }

    #[test]
    fn only_receivers_not_let_to_control_are_silenced() {
        let jobs = [job("24:C4:06:41:21:6F", false), job("11:22:33:44:55:66", true)];
        assert_eq!(silenced(&jobs), [[0x24, 0xC4, 0x06, 0x41, 0x21, 0x6F]]);
    }

    fn ch(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_job_takes_the_bis_of_its_channels() {
        let single = BroadcastLayout::Single(SingleMode::RearMono);
        let j = job_for(single, "aa:bb:cc:dd:ee:ff", "Speaker", &ch(&["RL"]), None).unwrap();
        assert_eq!((j.address.as_str(), j.broadcast, j.bis.clone()), ("AA:BB:CC:DD:EE:FF", 0, vec![3]));
        let j = job_for(single, "A", "", &ch(&["FR", "FL"]), None).unwrap();
        assert_eq!(j.bis, [1, 2]);
        // Left and right in two broadcasts: the second one's BIS 1
        let j = job_for(BroadcastLayout::Split, "A", "", &ch(&["R"]), None).unwrap();
        assert_eq!((j.broadcast, j.bis.clone()), (1, vec![1]));
        assert!(job_for(BroadcastLayout::Split, "A", "", &ch(&["L", "R"]), None).is_err());
        let pairs = BroadcastLayout::Matrix { front: PairMode::Stereo, rear: PairMode::Stereo };
        let j = job_for(pairs, "A", "", &ch(&["RL", "RR"]), None).unwrap();
        assert_eq!((j.broadcast, j.bis.clone()), (1, vec![1, 2]));
        assert!(job_for(BroadcastLayout::Stereo, "A", "", &ch(&["RL"]), None).is_err());
        assert!(job_for(BroadcastLayout::Stereo, "A", "", &ch(&["X"]), None).is_err());
        assert_eq!(job_for(BroadcastLayout::Mono, "A", "", &ch(&["M"]), None).unwrap().bis, [1]);
    }

    #[test]
    fn the_slow_link_is_one_the_controller_takes() {
        // 7.5 ms to 4 s, and a supervision timeout above twice the interval
        assert!((6..=3200).contains(&SLOW_INTERVAL));
        assert!((10..=3200).contains(&SLOW_TIMEOUT));
        assert!(u32::from(SLOW_TIMEOUT) * 10 > u32::from(SLOW_INTERVAL) * 125 / 100 * 2);
    }

    #[test]
    fn a_receiver_plays_all_it_was_asked_once_each_bis_is_reported() {
        // A stereo receiver that has only its first BIS yet
        assert!(!plays_all_asked(&[3, 4], &[3]));
        assert!(plays_all_asked(&[3, 4], &[3, 4]));
        // One that reports BIS 1, 2 whatever is asked
        assert!(!plays_all_asked(&[3, 4], &[1, 2]));
        // Left to pick: any BIS, but one
        assert!(plays_all_asked(&[], &[1]));
        assert!(!plays_all_asked(&[], &[]));
    }

    #[test]
    fn a_receiver_that_lost_its_bis_is_told_again_three_ways() {
        let s = Duration::from_secs;
        // Not before RESYNC_AFTER without BIS
        assert_eq!(resync_due(s(2), 0, None, false), None);
        assert_eq!(resync_due(s(3), 0, None, false), Some(Resync::Modify));
        // Each try waits as long after the last
        assert_eq!(resync_due(s(4), 1, Some(s(1)), false), None);
        assert_eq!(resync_due(s(6), 1, Some(s(3)), false), Some(Resync::Toggle));
        assert_eq!(resync_due(s(9), 2, Some(s(3)), false), Some(Resync::ReAdd));
        // Then it is left as it is
        assert_eq!(resync_due(s(60), 3, Some(s(30)), false), None);
        // Or, looked at again (Job::check), told again every RESYNC_LATER
        assert_eq!(resync_due(s(20), 3, Some(s(10)), true), None);
        assert_eq!(resync_due(s(40), 3, Some(s(30)), true), Some(Resync::ReAdd));
        assert_eq!(resync_due(s(400), 12, Some(s(30)), true), Some(Resync::ReAdd));
    }

    #[test]
    fn the_bis_a_receiver_reports() {
        let s = bass::ReceiveState {
            source_id: 1,
            addr_type: 0,
            addr: [0; 6],
            adv_sid: 1,
            broadcast_id: 1,
            pa_sync: PA_SYNCHRONIZED,
            big_encryption: 0,
            bad_code: None,
            subgroups: vec![
                bass::ReceiveSubgroup { bis_sync: 0b0001, metadata: Vec::new() },
                bass::ReceiveSubgroup { bis_sync: 0b0100, metadata: Vec::new() },
            ],
        };
        assert_eq!(synced_bis(&s), [1, 3]);
    }

    /// 5.1 on two adapters: the rear's receivers are told the first
    /// broadcast, the front's the second
    #[test]
    fn surround_receivers_go_to_their_broadcast() {
        use le_audio::broadcast::SingleMode;
        let layout = BroadcastLayout::Single(SingleMode::SurroundPair);
        let of = |c: &str| {
            let j = job_for(layout, "00:11:22:33:44:55", "", &ch(&[c]), None).unwrap();
            (j.broadcast, j.bis)
        };
        assert_eq!(of("SUB"), (0, vec![1]));
        assert_eq!(of("RL"), (0, vec![2]));
        assert_eq!(of("RR"), (0, vec![3]));
        assert_eq!(of("FL"), (1, vec![1]));
        assert_eq!(of("C"), (1, vec![3]));
    }

    /// 5.1 as 1.1 + 4.0: the 1.1 adapter's broadcast, then the other's,
    /// each with its adapter's address; up when both are
    #[test]
    fn both_adapters_broadcasts_are_one_list() {
        struct Side(Vec<BroadcastGroup>, [u8; 6]);
        impl BroadcastSide for Side {
            fn groups(&self) -> Vec<BroadcastGroup> {
                self.0.clone()
            }
            fn public(&self) -> [u8; 6] {
                self.1
            }
            fn set_up_within(&self, _: Duration) -> bool {
                false
            }
        }
        let group = |name: &str| BroadcastGroup {
            big_handle: 0,
            sid: 1,
            name: name.into(),
            broadcast_id: 1,
            bis: 0..2,
            subgroup_size: 1,
            lead: 1,
        };
        let both = Both {
            own: Arc::new(Side(vec![group("Sub")], [1; 6])),
            other: Arc::new(Side(vec![group("Quad")], [2; 6])),
        };
        let names: Vec<_> = both.groups().into_iter().map(|g| g.name).collect();
        assert_eq!(names, ["Sub", "Quad"]);
        assert_eq!((both.public_of(0), both.public_of(1)), ([1; 6], [2; 6]));
        let half = Both { own: Arc::new(Side(vec![group("Sub")], [1; 6])), other: Arc::new(Side(Vec::new(), [0; 6])) };
        assert!(half.groups().is_empty());
    }

    /// The receivers of another process's assistants are listed beside
    /// these, and the asks for them go there
    #[test]
    fn receivers_apart_are_listed_and_asked_there() {
        struct Other;
        impl Remote for Other {
            fn signal_stop(&self) {}
            fn stop(self: Box<Self>) {}
        }
        let a = Assistants::start(|| None, Vec::new(), Arc::new(|_: &str| {}));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let ask: AskElsewhere = {
            let asked = asked.clone();
            Arc::new(move |x: &Ask| {
                asked.lock().unwrap().push(x.clone());
                true
            })
        };
        let rear = job_for(
            BroadcastLayout::Single(le_audio::broadcast::SingleMode::SurroundRear),
            "AA:BB:CC:DD:EE:01",
            "Rear L",
            &ch(&["RL"]),
            None,
        )
        .unwrap();
        begin_apart(a.run(), std::slice::from_ref(&rear), ask);
        assert!(receivers().iter().any(|r| r.address == rear.address && r.phase == Phase::Waiting));
        assert!(mute("aa:bb:cc:dd:ee:01", true));
        assert_eq!(*asked.lock().unwrap(), [Ask::Mute("aa:bb:cc:dd:ee:01".into(), true)]);
        assert!(!mute("AA:BB:CC:DD:EE:02", true));
        let playing = Receiver { phase: Phase::Playing, ..waiting(&rear) };
        show_apart(a.run(), vec![playing.clone()]);
        assert!(receivers().contains(&playing));
        let a = a.with_apart(Box::new(Other));
        assert!(a.is_remote());
        a.stop();
        assert!(receivers().iter().all(|r| r.address != rear.address));
    }
}
