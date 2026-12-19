//! ISO SDU sending on the BTstack thread (v1 Stream's sending half,
//! le_audio_stream.cpp).
//!
//! Unicast (CIS) sending is paced by the SDU interval on the run loop's
//! timer ([`TIMER_ISO`]). Each interval the sender takes the next SDU set
//! from the shared jitter buffer ([`le_audio::sdu_queue::SduQueue`],
//! silence on an underrun) and hands every CIS its SDU with that interval's
//! sequence number. Each CIS then sends on its own: an SDU goes to the
//! controller as one HCI ISO data packet (complete SDU, never fragmented:
//! plan_stream only takes SDUs that fit; no time stamp) while that CIS has
//! fewer than `depth` SDUs in the controller, counted from our sends and
//! HCI Number Of Completed Packets. The sender runs [`LEAD_SETS`] intervals
//! ahead of real time, so a late timer does not leave the controller
//! without an SDU.
//!
//! BTstack's CIS can-send-now is not used for sending: it grants the CIS of
//! a CIG in lockstep and stops at the first CIS whose queue is full, so a
//! CIS whose completions came late (a flush timeout of 10 ISO intervals) or
//! never held up every other CIS too. A CIS whose controller queue is full
//! keeps its SDUs waiting and sends them as soon as completions make room.
//! An SDU is dropped ("late") only once it can no longer be played in time:
//! its interval plus the wait budget, the CIG's max transport latency (at
//! least [`MIN_WAIT_BUDGET_MS`]), has passed. That also bounds the backlog
//! of a CIS that never completes. An SDU another CIS sent already is not
//! dropped but goes late, for another budget at most, so every CIS keeps
//! the same SDUs and stays in line ([`CisOut::droppable`]). Sequence
//! numbers count SDU intervals, so a
//! dropped SDU leaves a gap in the numbers (Core Vol 6 Part G 2: the
//! controller uses them to place SDUs in their intervals).
//!
//! BTstack has one outgoing HCI packet buffer for ACL and ISO. While it is
//! taken (an ISO packet or a GATT write still on its way to the controller)
//! a send is refused with BTSTACK_ACL_BUFFERS_FULL; the same SDU goes again,
//! with the same sequence number, on HCI_EVENT_TRANSPORT_PACKET_SENT (or the
//! next completion or interval).
//!
//! Depth per CIS: the CIS's share of the controller's ISO buffers
//! ([`cis_queue_share`]), within what the flush timeout of LE CIS
//! Established says the controller may hold ([`depth_for_flush`]).
//! MediaTek controllers keep [`MEDIATEK_QUEUE_DEPTH`] or the Developer >
//! Debug setting.
//!
//! Alignment: SDUs go without a time stamp, so the controller puts each
//! one in the next event of its CIS. When one CIS's first SDUs (or those
//! after an underrun) reach the controller just after its event while the
//! others' make theirs, that CIS plays a frame later than the others for
//! the rest of the stream: the sound of a set of earbuds moves to the other
//! side. Every 2 s (500 ms with fast realignment) the low completion delay (the
//! [`ALIGN_PERCENTILE`]th percentile: SDUs through at the first try, so
//! retransmissions, which move the median by up to an interval, do not
//! count) of each CIS is compared. In line, a CIS completes later than
//! another by the difference of their places in the CIG event
//! (CIG_Sync_Delay - CIS_Sync_Delay of LE CIS Established; seen on a
//! WF-1000XM6: 3.1 ms, and the CIS that comes first a frame behind
//! completing 7 ms after the other), so each low is taken from its place
//! first. A CIS then more than [`ALIGN_THRESHOLD_PCT`] % of a frame later
//! than the earliest one in [`ALIGN_CONFIRM`] windows in a row gets one SDU
//! left out for every frame it is behind (it holds that many more in the
//! controller than the others; [`ALIGN_FRAMES_MAX`] at most), which brings
//! it back in line. Completions less than the rest of a frame apart are
//! left alone whatever the places say: a controller that reports all CIS
//! together shows no gap while in line. Developer > Debug turns the
//! realignment off. Until three consecutive in-line windows, only correct a
//! confirmed residual or a larger lag on the same CIS. This avoids
//! repeated skips for a fixed difference in controller reporting delays.
//!
//! Standing queue: a controller that starts sending late finds the queue
//! full and, completing one SDU per interval as we send one, keeps it full
//! for the rest of the stream (a delay of the whole queue). Every window
//! each CIS's fewest SDUs ahead after a completion (in the controller and
//! waiting for room there) are compared with what the stream needs (the
//! lead, one ISO event's SDUs and one more); [`TRIM_MARGIN`] or more above
//! it on every CIS in [`TRIM_CONFIRM`] windows in a row, every CIS leaves
//! out the excess from the next SDU on, by sequence number (the same SDUs,
//! so they stay in line): waiting ones first, then ones not made yet.
//! A drained queue or sustained saturation after loss renews the trim budget.
//!
//! Health: counters are published about once a second
//! ([`BtHost::le_stream_stats`](crate::BtHost)); every 10 s an "LE stream
//! health" line per CIS (SDUs per second, late SDUs, completion delay,
//! queue peak). A CIS without a completion for [`STALL_MS`] while SDUs wait
//! (before its first one on a MediaTek controller: [`STALL_FIRST_MS_MEDIATEK`])
//! in the controller is stalled; when every CIS is, the stream is reported
//! lost ([`IsoSender::take_stall`]), else the others play on and
//! `LeStreamStats::cis_stalled` says how many do not.
//!
//! A broadcast (BIG) is sent in rounds on HCI_EVENT_BIS_CAN_SEND_NOW, which
//! BTstack gives for every BIS of the BIG in BIS order once all of them
//! have room. Several BIGs (broadcasts of their own, e.g. left and right)
//! share one round: each BIG is asked, and the round ends once every BIS
//! of all of them got its SDU, so all carry the same set and sequence
//! number. A BIS send refused while BTstack's packet buffer is taken is
//! neither sent nor failed: the same SDU goes again with the same sequence
//! number on HCI_EVENT_TRANSPORT_PACKET_SENT (or 1 ms later), and the round
//! waits for it. The [`le_audio::sdu_queue::SendGuard`] keeps those rounds
//! at most queue + 2 intervals ahead of real time. A stop in the middle of
//! a round lets that round finish first ([`IsoSender::finish_round`], for
//! [`FINISH_ROUND_INTERVALS`] at most), so every BIS ends on the same SDU.
//!
//! BTstack (1.8.3) refuses the CIS can-send-now request with Command
//! Disallowed until the CIG is active, which is only after the ISO data
//! paths are set up; the stream can start before that (the ASE reaches
//! Streaming in the same moment as the CIS), so the sender asks again every
//! 1 ms and starts once it is accepted.
//!
//! No allocation per interval: a set goes back to the queue's pool
//! ([`le_audio::sdu_queue::SduQueue::recycle`]) once its SDUs are copied to
//! the CIS, whose SDU buffers are reused.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use btstack_sys::consts::{
    BTSTACK_ACL_BUFFERS_FULL, ERROR_CODE_COMMAND_DISALLOWED, ERROR_CODE_SUCCESS, HCI_EVENT_COMMAND_COMPLETE,
    HCI_EVENT_COMMAND_STATUS, HCI_EVENT_NUMBER_OF_COMPLETED_PACKETS, HCI_EVENT_TRANSPORT_PACKET_SENT,
};
use btstack_sys::events::{self, LeCisEstablished};
use btstack_sys::{HighTimerResolution, Stack};
use le_audio::sdu_queue::{QueueStats, SduSet, SendCounters, SendGuard};

use super::LeStreamStats;
use super::core::SharedSduQueue;

/// SDUs queued per BIS in the controller (at most), and the jitter
/// buffer's prefill base
pub const QUEUE_DEPTH: u8 = 2;

/// SDUs queued per CIS at most (within the controller's ISO buffers)
pub const MAX_CIS_QUEUE_DEPTH: u8 = 16;

/// SDUs queued per CIS at least when the buffers allow: the lead, the one
/// on air and one more
const MIN_CIS_QUEUE_DEPTH: u8 = 4;

/// SDU sets the CIS sender runs ahead of real time, unless Developer >
/// Debug set another number ([`lead_sets`])
pub const LEAD_SETS: u64 = 2;

/// The SDU sets the CIS sender runs ahead of real time now
pub(crate) fn lead_sets() -> u64 {
    super::bap::send_lead().map_or(LEAD_SETS, u64::from)
}

/// Intervals a stopping broadcast waits at most for the rest of its round:
/// each BIS gets room once an interval, so one is enough unless the
/// controller is held up
const FINISH_ROUND_INTERVALS: u32 = 2;

/// The least time an SDU may wait for room in the controller past its
/// interval: a few intervals of completions held up (a busy controller, a
/// GATT exchange) must not cost audio
pub const MIN_WAIT_BUDGET_MS: u32 = 40;

/// The wait budget when the CIG's max transport latency is not known
const DEFAULT_WAIT_BUDGET_MS: u32 = 100;

/// The most time an SDU may wait past its interval
const MAX_WAIT_BUDGET_MS: u32 = 200;

/// How long an SDU may wait for room in the controller past its interval:
/// the CIG's max transport latency (the time the stream allows for an SDU
/// to get through), within [`MIN_WAIT_BUDGET_MS`]..[`MAX_WAIT_BUDGET_MS`]
pub(crate) fn wait_budget_ms(max_transport_latency_ms: u16) -> u32 {
    if max_transport_latency_ms == 0 {
        return DEFAULT_WAIT_BUDGET_MS;
    }
    u32::from(max_transport_latency_ms).clamp(MIN_WAIT_BUDGET_MS, MAX_WAIT_BUDGET_MS)
}

/// SDUs a CIS may keep waiting: those of the lead and the wait budget, and
/// the one of the interval going on
fn pending_max(budget_ms: u32, frame_us: u32) -> usize {
    (budget_ms * 1000).div_ceil(frame_us.max(1)) as usize + lead_sets() as usize + 1
}

/// No SDU completed on a CIS for this long while SDUs wait in the
/// controller: the CIS is stalled
pub const STALL_MS: u32 = 2000;

/// On a MediaTek controller, before a CIS's first completion: how long it
/// may wait for one (issue #86: an MT7925 completed the first SDU of a
/// stream without a microphone 0.1 to 2 s after the first send, spread up
/// to the 2 s limit; the starts that reached it were set up again, which
/// cost more than the wait. Later, on the same adapter, 7 of 16 such starts
/// took 0.7 to 7.8 s, and the three given up at 6 s completed 0.9 to 1.8 s
/// after that. Streams with a microphone always completed at once.)
pub const STALL_FIRST_MS_MEDIATEK: u32 = 10_000;

/// How long a CIS may go without a completion: [`STALL_MS`], or
/// [`STALL_FIRST_MS_MEDIATEK`] before the first one on a MediaTek controller
fn stall_ms(mediatek: bool, completed: u64) -> u32 {
    if mediatek && completed == 0 { STALL_FIRST_MS_MEDIATEK } else { STALL_MS }
}

/// Counters published this often
const STATS_MS: u32 = 1000;

/// The "LE stream health" line this often
const HEALTH_MS: u32 = 10_000;

/// Completion delays kept per CIS for one health line
const DELAY_SAMPLES_MAX: usize = 4096;

/// The window over which the CIS's completion delays are compared
const ALIGN_WINDOW_MS: u32 = 2000;
const FAST_ALIGN_WINDOW_MS: u32 = 500;
/// Keep backlog trimming on its own cadence regardless of alignment speed.
const TRIM_WINDOW_MS: u32 = 2000;
/// Completions a CIS needs in a window to be compared
const ALIGN_MIN_SAMPLES: usize = 50;
/// Half a window of completions at 10 ms per SDU.
const FAST_ALIGN_MIN_SAMPLES: usize = 25;
/// The percentile of a window's completion delays compared
const ALIGN_PERCENTILE: usize = 10;
/// A CIS whose low completion delay is this share of a frame (%) later
/// than the earliest CIS's is a frame behind
const ALIGN_THRESHOLD_PCT: u32 = 80;
/// Windows in a row a CIS must be behind in
const ALIGN_CONFIRM: u8 = 3;
/// SDUs one realignment leaves out at most (frames a CIS is behind)
const ALIGN_FRAMES_MAX: u8 = 3;

/// A standing queue is trimmed once the fewest SDUs left in the controller
/// after a completion stay at least this many above what the stream needs
const TRIM_MARGIN: usize = 3;
/// Windows in a row a standing queue must be seen in
const TRIM_CONFIRM: u8 = 2;
/// Trims per backlog episode
const TRIM_MAX: u32 = 3;
/// Full windows after loss before spending another trim budget.
const SATURATED_WINDOWS: u8 = 3;
/// Require substantial loss across both CIS before interrupting playback.
const RESYNC_MIN_LOSS: u64 = 50;
const RESYNC_GAP_FRAMES: u16 = 3;

/// BIG rounds are counted over windows this long
const RATE_WINDOW_MS: u32 = 1000;
/// A window with fewer rounds than this share of its intervals (%) is slow
const RATE_SLOW_PCT: u64 = 75;
/// Slow windows in a row that count as slow sending (reported once)
const RATE_SLOW_WINDOWS: u8 = 5;

/// LE CIS Established parameters kept (the latest per handle)
const LINKS_MAX: usize = 8;

/// The run loop timer of the sender
pub(crate) const TIMER_ISO: u32 = 4;

/// A CIS request refused while the CIG is not active yet is asked again
/// after this many ms
const CIG_NOT_ACTIVE_RETRY_MS: u32 = 1;

/// SDUs queued per CIS on a MediaTek controller (issue #86, measured on an
/// MT7925: with 2 it completed the first three ISO packets and then none;
/// with 12 it played; hci_transport's iso_intr has the rest)
pub const MEDIATEK_QUEUE_DEPTH: u8 = 12;

/// Developer > Debug: SDUs queued per CIS on a MediaTek controller instead
/// of [`MEDIATEK_QUEUE_DEPTH`]; 0: that default
static DEBUG_DEPTH: AtomicU8 = AtomicU8::new(0);
/// Whether the open controller is MediaTek's (set after HCI init)
static MEDIATEK: AtomicBool = AtomicBool::new(false);

/// The setting, for the next streams; 0: the default
pub fn set_debug_depth(depth: u8) {
    DEBUG_DEPTH.store(depth, Ordering::Relaxed);
}

/// After HCI init: whether the controller is MediaTek's
pub(crate) fn depth_for_controller(mediatek: bool) {
    MEDIATEK.store(mediatek, Ordering::Relaxed);
    let depth = DEBUG_DEPTH.load(Ordering::Relaxed);
    if mediatek && depth > 0 {
        tracing::info!("LE Audio: Developer > Debug: up to {depth} SDUs queued per CIS");
    }
}

fn depth_limit() -> u8 {
    depth_limit_for(MEDIATEK.load(Ordering::Relaxed), DEBUG_DEPTH.load(Ordering::Relaxed))
}

fn depth_limit_for(mediatek: bool, debug: u8) -> u8 {
    match (mediatek, debug) {
        (false, _) => QUEUE_DEPTH,
        (true, 0) => MEDIATEK_QUEUE_DEPTH,
        (true, d) => d,
    }
}

/// SDUs queued per BIS (and the jitter buffer's prefill base):
/// [`QUEUE_DEPTH`] ([`MEDIATEK_QUEUE_DEPTH`] or the Debug setting on
/// MediaTek's), fewer when the controller has fewer ISO buffers than that
/// for every stream (queue x streams must stay within
/// Total_Num_ISO_Data_Packets, which Number Of Completed Packets frees
/// again); 0: not even one per stream
pub(crate) fn queue_depth(iso_packets: u8, cis: usize) -> u8 {
    queue_depth_within(iso_packets, cis, depth_limit())
}

/// The unicast jitter buffer's prefill base: the SDU sets the CIS sender
/// hands over ahead of real time ([`lead_sets`]), fewer when the controller
/// queues fewer per CIS; 1 at least
pub(crate) fn cis_prefill_base(iso_packets: u8, cis: usize) -> u8 {
    prefill_base(queue_depth(iso_packets, cis), lead_sets())
}

/// [`cis_prefill_base`] of a controller queue of `depth` SDUs per CIS and a
/// sender `lead` sets ahead
fn prefill_base(depth: u8, lead: u64) -> u8 {
    depth.max(1).min(u8::try_from(lead).unwrap_or(u8::MAX))
}

/// The most SDUs one of `cis` CIS may have queued in the controller: its
/// share of the ISO buffers, at most [`MAX_CIS_QUEUE_DEPTH`] (on MediaTek's:
/// [`MEDIATEK_QUEUE_DEPTH`] or the Debug setting); 0: not even one per CIS
pub(crate) fn cis_queue_share(iso_packets: u8, cis: usize) -> u8 {
    let limit = if MEDIATEK.load(Ordering::Relaxed) { depth_limit() } else { MAX_CIS_QUEUE_DEPTH };
    queue_depth_within(iso_packets, cis, limit)
}

fn queue_depth_within(iso_packets: u8, cis: usize, limit: u8) -> u8 {
    if cis == 0 {
        return 0;
    }
    (iso_packets as usize / cis).min(limit as usize) as u8
}

/// SDUs a CIS needs queued with this flush timeout: the controller may
/// hold an SDU until FT ISO intervals after its first event (a PDU the
/// peer does not acknowledge completes only then), plus the lead, the one
/// on air and two for timer and completion jitter; within
/// [`MIN_CIS_QUEUE_DEPTH`]..[`MAX_CIS_QUEUE_DEPTH`]
pub(crate) fn depth_for_flush(ft: u8, iso_interval_us: u32, sdu_interval_us: u32) -> u8 {
    let held = (u32::from(ft) * iso_interval_us).div_ceil(sdu_interval_us.max(1));
    (held + lead_sets() as u32 + 3).clamp(u32::from(MIN_CIS_QUEUE_DEPTH), u32::from(MAX_CIS_QUEUE_DEPTH)) as u8
}

/// Whether sequence number `a` comes no later than `b` (wrapping)
fn seq_not_after(a: u16, b: u16) -> bool {
    (b.wrapping_sub(a) as i16) >= 0
}

/// SDUs to leave out when at least `low` stood in the controller and the
/// stream needs `keep`: all above `keep` once that is [`TRIM_MARGIN`] or
/// more; 0: no trim
fn backlog_trim(low: usize, keep: usize) -> u8 {
    if low >= keep + TRIM_MARGIN { (low - keep).min(usize::from(MAX_CIS_QUEUE_DEPTH)) as u8 } else { 0 }
}

/// The depth a CIS stream uses: the share of the buffers, within the need
/// of the flush timeout when known (MediaTek's: the share as it is)
fn cis_depth(share: u8, mediatek: bool, flush_need: Option<u8>) -> u8 {
    match flush_need {
        Some(need) if !mediatek => share.min(need),
        _ => share,
    }
}

fn phy_name(phy: u8) -> &'static str {
    match phy {
        1 => "1M",
        2 => "2M",
        3 => "Coded",
        _ => "?",
    }
}

/// What the sender needs of BTstack (the Stack; a fake in the tests)
pub(crate) trait IsoOut {
    fn time_ms(&self) -> u32;
    fn set_queue(&self, packets: u8);
    /// CIS can-send-now for every CIS of the CIG of `cis`: BTstack's status
    /// (Command Disallowed while the CIG is not active)
    fn request_can_send(&self, cis: u16) -> u8;
    /// BIS can-send-now for every BIS of the BIG
    fn request_bis_can_send(&self, _big: u8) {}
    fn send(&self, cis: u16, sequence_number: u16, sdu: &[u8]) -> u8;
    fn timer_start(&self, ms: u32);
    fn timer_stop(&self);
    /// LE Read ISO Link Quality of a CIS: BTstack's status
    fn read_iso_link_quality(&self, _cis: u16) -> u8 {
        0
    }
    /// BTstack can send a command now (its packet buffer is free)
    fn can_send_command(&self) -> bool {
        true
    }
}

impl IsoOut for Stack {
    fn time_ms(&self) -> u32 {
        Stack::time_ms(self)
    }

    fn set_queue(&self, packets: u8) {
        self.set_num_iso_packets_to_queue(packets);
    }

    fn request_can_send(&self, cis: u16) -> u8 {
        self.request_cis_can_send_now(cis)
    }

    fn request_bis_can_send(&self, big: u8) {
        self.request_bis_can_send_now(big);
    }

    fn send(&self, cis: u16, sequence_number: u16, sdu: &[u8]) -> u8 {
        self.iso_send(cis, sequence_number, sdu)
    }

    fn timer_start(&self, ms: u32) {
        Stack::timer_start(self, TIMER_ISO, ms);
    }

    fn timer_stop(&self) {
        Stack::timer_stop(self, TIMER_ISO);
    }

    fn read_iso_link_quality(&self, cis: u16) -> u8 {
        self.cmd_le_read_iso_link_quality(cis)
    }

    fn can_send_command(&self) -> bool {
        self.can_send_command_now()
    }
}

/// Tries of an ISO link quality read (ticks and packets sent: about a
/// second)
const QUALITY_TRIES: u32 = 600;

/// LE Read ISO Link Quality's opcode
const LE_READ_ISO_LINK_QUALITY: u16 = 0x2075;

/// The counters of LE Read ISO Link Quality, in its order: Tx UnACKed,
/// Tx Flushed, Tx Last Subevent, Retransmitted, CRC Error, Rx Unreceived,
/// Duplicate packets
type IsoQuality = [u32; 7];

/// The reply: CIS handle and counters (None: another command, or short)
fn iso_link_quality(packet: &[u8]) -> Option<(u8, u16, IsoQuality)> {
    // A refusal may come as Command Status (Unknown HCI Command)
    if packet.first() == Some(&HCI_EVENT_COMMAND_STATUS) && packet.len() >= 6 {
        if u16::from_le_bytes([packet[4], packet[5]]) != LE_READ_ISO_LINK_QUALITY {
            return None;
        }
        return Some((packet[2].max(1), 0, [0; 7]));
    }
    if packet.first() != Some(&HCI_EVENT_COMMAND_COMPLETE) || packet.len() < 6 {
        return None;
    }
    if u16::from_le_bytes([packet[3], packet[4]]) != LE_READ_ISO_LINK_QUALITY {
        return None;
    }
    let status = packet[5];
    if status != 0 || packet.len() < 36 {
        let handle = packet.get(6..8).map_or(0, |h| u16::from_le_bytes([h[0], h[1]]));
        return Some((status.max(1), handle, [0; 7]));
    }
    let handle = u16::from_le_bytes([packet[6], packet[7]]);
    let mut q = [0u32; 7];
    for (i, v) in q.iter_mut().enumerate() {
        let o = 8 + i * 4;
        *v = u32::from_le_bytes([packet[o], packet[o + 1], packet[o + 2], packet[o + 3]]);
    }
    Some((0, handle, q))
}

/// "12 unacked, 3 flushed, 40 sent in the last subevent, 520 retransmitted,
/// 7 CRC errors, 0 unreceived, 0 duplicates" (the change since `prev`)
fn iso_quality_line(now: &IsoQuality, prev: Option<&IsoQuality>) -> String {
    let d = |i: usize| now[i].wrapping_sub(prev.map_or(0, |p| p[i]));
    format!(
        "{} unacked, {} flushed, {} sent in the last subevent, {} retransmitted, {} CRC errors, {} unreceived, {} duplicates",
        d(0),
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6)
    )
}

/// An SDU waiting for room in the controller
struct Pending {
    seq: u16,
    sdu: Vec<u8>,
    /// Run loop time after which it can no longer be played in time
    deadline_ms: u32,
}

/// Whether run loop time `t` is past `deadline` (wrapping)
fn past(t: u32, deadline: u32) -> bool {
    (t.wrapping_sub(deadline) as i32) > 0
}

/// What keeps the CIS on the same SDUs ([`CisOut::droppable`]): the newest
/// sequence number any CIS sent, and how long past its deadline an SDU
/// another CIS sent may still go
#[derive(Clone, Copy)]
struct Lockstep {
    sent_through: Option<u16>,
    grace_ms: u32,
}

/// One CIS of the running stream
struct CisOut {
    handle: u16,
    /// Not reported down
    alive: bool,
    pending: VecDeque<Pending>,
    /// SDU buffers to reuse
    free: Vec<Vec<u8>>,
    /// Submission time and audio sequence of each SDU, oldest first.
    in_flight: VecDeque<(u32, u16)>,
    completed_seq: Option<u16>,
    /// Last completion, or the send that found the controller queue empty
    progress_ms: u32,
    stalled: bool,
    sent: u64,
    completed: u64,
    /// Dropped without being sent (late, or the send failed)
    late: u64,
    /// For the health line: since the last one
    window_sent: u64,
    window_late: u64,
    window_peak: usize,
    delays_ms: Vec<u32>,
    pacing_median_ms: Option<u32>,
    /// Completion delays of the alignment window
    align_ms: Vec<u32>,
    /// Drops during a window make its completion delays unreliable.
    align_late: u64,
    /// The controller's ISO link counters at the last read
    quality: Option<IsoQuality>,
    /// The next SDUs left out to bring the CIS back in line (or to trim a
    /// standing queue)
    skip: u8,
    /// The fewest SDUs left in the controller after a completion in the
    /// trim window (None: no completion)
    low: Option<usize>,
}

impl CisOut {
    fn new(handle: u16, now: u32) -> CisOut {
        CisOut {
            handle,
            alive: true,
            pending: VecDeque::with_capacity(16),
            free: Vec::with_capacity(16),
            in_flight: VecDeque::with_capacity(usize::from(MAX_CIS_QUEUE_DEPTH)),
            completed_seq: None,
            progress_ms: now,
            stalled: false,
            sent: 0,
            completed: 0,
            late: 0,
            window_sent: 0,
            window_late: 0,
            window_peak: 0,
            delays_ms: Vec::with_capacity(256),
            pacing_median_ms: None,
            align_ms: Vec::with_capacity(512),
            align_late: 0,
            quality: None,
            skip: 0,
            low: None,
        }
    }

    /// The SDU of the next interval: waits for room in the controller
    /// until `deadline_ms`; at most `max` wait (the oldest dropped beyond,
    /// see [`CisOut::droppable`])
    fn give(&mut self, seq: u16, sdu: &[u8], deadline_ms: u32, now: u32, max: usize, lockstep: Lockstep) {
        self.drop_expired(now, max, lockstep);
        if self.pending.len() >= max.max(1) && self.droppable(now, max, lockstep) {
            self.drop_oldest();
        }
        let mut buf = self.free.pop().unwrap_or_default();
        buf.clear();
        buf.extend_from_slice(sdu);
        self.pending.push_back(Pending { seq, sdu: buf, deadline_ms });
    }

    /// Drops the waiting SDUs that can no longer be played in time (see
    /// [`CisOut::droppable`])
    fn drop_expired(&mut self, now: u32, max: usize, lockstep: Lockstep) {
        while self.pending.front().is_some_and(|p| past(now, p.deadline_ms)) && self.droppable(now, max, lockstep) {
            self.drop_oldest();
        }
    }

    /// Whether the oldest waiting SDU may be dropped. Not while another CIS
    /// sent it already: the controller plays SDUs as they come, so a CIS
    /// that drops an SDU the others played moves a frame ahead of them for
    /// the rest of the stream (issue #86: left and right 3 to 4 frames apart
    /// after a late start). It goes late instead, for another wait budget
    /// at most, and while fewer than twice `max` wait.
    fn droppable(&self, now: u32, max: usize, lockstep: Lockstep) -> bool {
        let Some(front) = self.pending.front() else { return false };
        let sent_elsewhere = lockstep.sent_through.is_some_and(|s| (s.wrapping_sub(front.seq) as i16) >= 0);
        !sent_elsewhere
            || past(now, front.deadline_ms.wrapping_add(lockstep.grace_ms))
            || self.pending.len() >= 2 * max.max(1)
    }

    fn drop_oldest(&mut self) {
        if let Some(old) = self.pending.pop_front() {
            self.late += 1;
            self.window_late += 1;
            self.free.push(old.sdu);
        }
    }

    /// Number Of Completed Packets: `n` of its SDUs left the controller
    fn on_completed(&mut self, n: u16, now: u32) {
        for _ in 0..n {
            let Some((at, seq)) = self.in_flight.pop_front() else { break };
            self.completed_seq = Some(seq);
            let delay = now.wrapping_sub(at);
            if self.delays_ms.len() < DELAY_SAMPLES_MAX {
                self.delays_ms.push(delay);
            }
            if self.align_ms.len() < DELAY_SAMPLES_MAX {
                self.align_ms.push(delay);
            }
            self.completed += 1;
        }
        // The delay ahead of the next SDU: those in the controller and those
        // waiting for room there
        let left = self.in_flight.len() + self.pending.len();
        self.low = Some(self.low.map_or(left, |l| l.min(left)));
        self.progress_ms = now;
        if self.stalled {
            self.stalled = false;
            tracing::info!("LE Audio: CIS 0x{:04X}: SDUs complete again", self.handle);
        }
    }

    /// Time since the last progress; 0 when that is later than `now` (a
    /// clock read before it), not a wrapped 49 days
    fn idle_ms(&self, now: u32) -> u32 {
        let idle = now.wrapping_sub(self.progress_ms);
        if idle > i32::MAX as u32 { 0 } else { idle }
    }

    /// The low completion delay of the alignment window (None with too few
    /// completions); starts the next window
    fn take_align_delays(&mut self, min_samples: usize) -> Option<(u32, u32)> {
        let late = self.late != self.align_late;
        self.align_late = self.late;
        let mut d = std::mem::take(&mut self.align_ms);
        let low = (!late && d.len() >= min_samples).then(|| {
            d.sort_unstable();
            (d[d.len() * ALIGN_PERCENTILE / 100], d[d.len() / 2])
        });
        d.clear();
        self.align_ms = d;
        low
    }

    fn down(&mut self) {
        self.alive = false;
        self.stalled = false;
        self.skip = 0;
        self.low = None;
        self.align_ms.clear();
        self.in_flight.clear();
        self.completed_seq = None;
        while let Some(p) = self.pending.pop_front() {
            self.free.push(p.sdu);
        }
    }

    /// "CIS 0x0060: 100.0 SDUs/s, 0 late, completion p50 12 ms p90 20 ms,
    /// queue peak 3 of 10"; starts the next window
    fn health(&mut self, secs: f64, depth: u8) -> String {
        self.pacing_median_ms = None;
        let delays = if self.delays_ms.is_empty() {
            "no completion".to_string()
        } else {
            self.delays_ms.sort_unstable();
            let at = |pct: usize| self.delays_ms[(self.delays_ms.len() * pct / 100).min(self.delays_ms.len() - 1)];
            if self.alive && !self.stalled && self.window_late == 0 && self.delays_ms.len() >= ALIGN_MIN_SAMPLES {
                self.pacing_median_ms = Some(at(50));
            }
            format!("completion p50 {} ms p90 {} ms", at(50), at(90))
        };
        let line = format!(
            "CIS 0x{:04X}{}: {:.1} SDUs/s, {} late, {delays}, queue peak {} of {depth}",
            self.handle,
            if !self.alive {
                " (down)"
            } else if self.stalled {
                " (stalled)"
            } else {
                ""
            },
            self.window_sent as f64 / secs.max(0.001),
            self.window_late,
            self.window_peak
        );
        self.window_sent = 0;
        self.window_late = 0;
        self.window_peak = self.in_flight.len();
        self.delays_ms.clear();
        line
    }
}

/// At full depth both CIS can report the same delay while completing
/// different audio frames. Compare fresh completions at the same instant.
#[derive(Default)]
struct Saturation {
    late: u64,
    direction: i16,
    windows: u8,
}

impl Saturation {
    fn observe(&mut self, late: u64, sequences: &[Option<u16>], full_after_loss: bool) {
        let clean = self.late == late;
        self.late = late;
        let delta = match sequences {
            [Some(a), Some(b)] if full_after_loss && clean => a.wrapping_sub(*b) as i16,
            _ => 0,
        };
        // One completion can fall on either side of the sampling instant.
        if delta.unsigned_abs() < RESYNC_GAP_FRAMES || delta.signum() != self.direction {
            self.windows = 0;
        }
        self.direction = delta.signum();
        if delta.unsigned_abs() >= RESYNC_GAP_FRAMES {
            self.windows = self.windows.saturating_add(1);
            tracing::info!(
                "LE Audio: saturated CIS completion sequences {sequences:?}, gap {delta}, window {}",
                self.windows
            );
        }
    }
}

/// Keep a small reserve as the host and controller clocks drift apart.
/// One ppm accumulated over one millisecond is one nanosecond.
///
/// The delay held is the stream's own: the first median after a start (or
/// after an underrun, a realignment or a trim, which change it on purpose).
/// How long a completion takes differs by controller and follows the send
/// lead, so no fixed delay is right for all. Only a delay shorter than
/// `floor_frames` frames (the lead, one ISO event's SDUs) is not taken as
/// it is: the controller holds less than the stream needs.
#[derive(Default)]
struct Pacing {
    last_ms: Option<u32>,
    phase_ns: i64,
    ppm: i32,
    target_us: Option<i64>,
    /// Reports left out before the delay to hold is taken
    settle: u8,
}

impl Pacing {
    /// The delay to hold is taken again, from the report after the next
    /// one (the next one has both the old and the new delay in it)
    fn rebase(&mut self) {
        self.target_us = None;
        self.settle = 1;
    }

    fn update(&mut self, median_ms: Option<u32>, frame_us: u32, floor_frames: u32) -> i32 {
        if self.settle > 0 {
            self.settle -= 1;
            self.ppm = 0;
            return 0;
        }
        self.ppm = median_ms.map_or(0, |ms| {
            let frame = i64::from(frame_us);
            let delay = i64::from(ms) * 1000;
            let target = *self.target_us.get_or_insert(delay.max(frame * i64::from(floor_frames)));
            let error = target - delay;
            // Ignore sub-frame jitter. At most 2 ms of phase change per
            // ten-second report, shared by every CIS and the encoder.
            let excess = error - error.clamp(-frame / 2, frame / 2);
            (excess * 30 / 1000).clamp(-200, 200) as i32
        });
        self.ppm
    }

    fn advance(&mut self, now: u32) -> i32 {
        let Some(last) = self.last_ms.replace(now) else { return 0 };
        self.phase_ns += i64::from(now.wrapping_sub(last)) * i64::from(self.ppm);
        let ms = self.phase_ns / 1_000_000;
        self.phase_ns %= 1_000_000;
        ms as i32
    }
}

/// The sender of the running stream
#[derive(Default)]
pub struct IsoSender {
    sending: bool,
    /// 1 ms system timer resolution while sending (as v1), so that the
    /// timer and time_ms() don't move in 15.6 ms steps
    timer_resolution: Option<HighTimerResolution>,
    /// Sending to BIGs (broadcasts): each handle with the index of its
    /// first BIS in `cis_handles`; empty: a CIG
    bigs: Vec<(u8, usize)>,
    queue: Option<SharedSduQueue>,
    frame_us: u32,
    /// Run loop time of the first interval (CIS: once the CIG is active)
    t0_ms: Option<u32>,
    pacing: Pacing,
    /// sets_sent, sdus_sent, send_errors (the rest is the queue's)
    counters: SendCounters,
    /// Bytes of the SDUs sent
    bytes_sent: u64,
    queue_stats: QueueStats,
    /// The jitter buffer's prefill (sets)
    prefill: usize,
    /// CIS requests asked again because the CIG was not active yet
    cig_retries: u32,
    /// Published for BtHost::le_stream_stats
    stats_out: Arc<Mutex<LeStreamStats>>,

    // ---- CIS ----
    cis: Vec<CisOut>,
    /// SDUs queued per CIS in the controller at most
    depth: u8,
    /// How long an SDU may wait for room past its interval
    budget_ms: u32,
    /// SDUs a CIS may keep waiting at most
    pending_max: usize,
    /// The CIG is active: pacing runs
    active: bool,
    /// SDU sets taken so far (the next one's sequence number)
    produced: u64,
    /// Intervals skipped after the run loop was held up
    skipped: u64,
    /// Sends refused while BTstack's packet buffer was taken (sent again)
    busy: u64,
    /// The CIS that sends first next time
    next_cis: usize,
    last_stats_ms: u32,
    last_health_ms: u32,
    /// CIS whose ISO link counters are still to be read (one command at a
    /// time), the one being read, and whether the controller refused them
    quality_todo: VecDeque<u16>,
    quality_reading: Option<u16>,
    quality_off: bool,
    /// A read was sent in this stream (logged once)
    quality_asked: bool,
    /// Tries in a row the read could not be sent
    quality_busy: u32,
    /// Every CIS stalled: why, until taken
    stall: Option<String>,
    stall_reported: bool,
    /// Alignment: the last window's end, the CIS behind and in how many
    /// windows in a row, whether another correction is allowed,
    /// the windows still left out, the realignments of this stream
    last_align_ms: u32,
    fast_realign: bool,
    align_suspect: Option<(u16, u8)>,
    align_min_frames: u32,
    /// CIS and minimum confirmed lag before the last correction.
    align_previous: Option<(u16, u32)>,
    align_armed: bool,
    align_in_line: u8,
    /// Losses since the last confirmed in-line run, and clean windows
    /// still showing a multi-frame lag after a correction.
    align_late_base: u64,
    unresolved_windows: u8,
    align_settle: u8,
    realigns: u32,
    /// The newest sequence number any CIS sent (expired SDUs are dropped
    /// on every CIS alike, [`CisOut::droppable`])
    sent_through: Option<u16>,
    /// Standing queue: the windows in a row it was seen in, the windows
    /// still left out, the trims of this stream
    last_trim_ms: u32,
    trim_windows: u8,
    trim_settle: u8,
    trims: u32,
    trim_burst: u32,
    drained_windows: u8,
    trim_late_base: u64,
    saturation: Saturation,
    /// A trim: the last sequence number left out on every CIS (those not
    /// made yet are left out as they come)
    trim_through: Option<u16>,
    /// LE CIS Established of the recent CIS (any stream)
    links: Vec<LeCisEstablished>,

    // ---- BIG (rounds) ----
    /// The BIS handles in plan order
    cis_handles: Vec<u16>,
    seq: Vec<u16>,
    /// Per BIS: has its SDU of the current round
    served: Vec<bool>,
    /// BIS whose send of the current round was refused while BTstack's
    /// packet buffer was taken: sent again, same SDU and sequence number
    bis_retry: Vec<usize>,
    round_open: bool,
    /// Stopping: no further round
    stopping: bool,
    /// Stopping: the round going on finishes first, until this run loop
    /// time at most
    finish_by_ms: Option<u32>,
    /// That round is out (or its time ran out): the stop goes on, until
    /// taken
    round_finished: bool,
    current: SduSet,
    guard: SendGuard,
    /// Send guard waits: how many, the run loop time the current one is
    /// due, and how late the timer fired at most (ms)
    guard_waits: u64,
    guard_due_ms: Option<u32>,
    guard_late_ms: u32,
    /// Round rate: the current window's start and its rounds, the slow
    /// windows in a row, slow sending (why, until taken) and whether it
    /// was reported for this start
    rate_start_ms: Option<u32>,
    rate_rounds: u64,
    slow_windows: u8,
    slow: Option<String>,
    slow_reported: bool,
}

impl IsoSender {
    pub(crate) fn new(stats_out: Arc<Mutex<LeStreamStats>>) -> IsoSender {
        IsoSender { stats_out, ..IsoSender::default() }
    }

    /// Starts sending on these CIS (plan order) from `queue`, one set per
    /// `frame_us`; `share`: [`cis_queue_share`]; `max_latency_ms`: the
    /// CIG's max transport latency C->P ([`wait_budget_ms`])
    pub(crate) fn start(
        &mut self,
        out: &dyn IsoOut,
        cis_handles: &[u16],
        queue: SharedSduQueue,
        frame_us: u32,
        share: u8,
        max_latency_ms: u16,
    ) {
        self.bigs.clear();
        self.reset(queue, frame_us);
        self.budget_ms = wait_budget_ms(max_latency_ms);
        self.pending_max = pending_max(self.budget_ms, self.frame_us);
        let need = self.flush_need(cis_handles, frame_us);
        let mediatek = MEDIATEK.load(Ordering::Relaxed);
        self.depth = cis_depth(share, mediatek, need).max(1);
        let now = out.time_ms();
        self.cis = cis_handles.iter().map(|&h| CisOut::new(h, now)).collect();
        self.cis_handles = cis_handles.to_vec();
        self.publish();
        out.set_queue(self.depth);
        self.timer_resolution = Some(HighTimerResolution::new());
        self.sending = true;
        tracing::info!("LE Audio: sending ISO SDUs on {} CIS (queue {})", cis_handles.len(), self.depth);
        tracing::debug!(
            "LE Audio: ISO sender: CIS {cis_handles:04X?}, frame {} us, prefill {} set(s), {share} buffer(s) per \
             CIS, flush timeout needs {}, lead {} set(s), SDUs wait up to {} ms past their interval              ({} at most)",
            self.frame_us,
            self.prefill,
            need.map_or("?".to_string(), |n| n.to_string()),
            lead_sets(),
            self.budget_ms,
            self.pending_max
        );
        self.activate(out);
    }

    /// As [`IsoSender::start_bigs`] for one BIG
    #[cfg(test)]
    pub(crate) fn start_big(
        &mut self,
        out: &dyn IsoOut,
        big: u8,
        bis_handles: &[u16],
        queue: SharedSduQueue,
        frame_us: u32,
        queue_depth: u8,
    ) {
        self.start_bigs(out, &[(big, bis_handles.to_vec())], queue, frame_us, queue_depth);
    }

    /// Starts sending on the BIS of several BIGs (each in BIS order; the
    /// SDU set has one SDU per BIS in this order), in rounds of BTstack's
    /// BIS can-send-now: each BIG is asked, and the round ends once every
    /// BIS of all of them got its SDU (one set per interval for all)
    pub(crate) fn start_bigs(
        &mut self,
        out: &dyn IsoOut,
        bigs: &[(u8, Vec<u16>)],
        queue: SharedSduQueue,
        frame_us: u32,
        queue_depth: u8,
    ) {
        let mut bis_handles = Vec::new();
        self.bigs.clear();
        for (big, bis) in bigs {
            self.bigs.push((*big, bis_handles.len()));
            bis_handles.extend_from_slice(bis);
        }
        let bis_handles = &bis_handles[..];
        self.reset(queue, frame_us);
        self.cis.clear();
        self.cis_handles = bis_handles.to_vec();
        self.seq = vec![0; bis_handles.len()];
        self.served = vec![false; bis_handles.len()];
        self.bis_retry.clear();
        self.round_open = false;
        self.stopping = false;
        self.finish_by_ms = None;
        self.round_finished = false;
        self.current = SduSet::new();
        self.guard = SendGuard::new(self.frame_us, u64::from(queue_depth) + 2);
        self.guard_waits = 0;
        self.guard_due_ms = None;
        self.guard_late_ms = 0;
        self.rate_start_ms = None;
        self.rate_rounds = 0;
        self.slow_windows = 0;
        self.slow = None;
        self.slow_reported = false;
        self.publish();
        out.set_queue(queue_depth);
        self.timer_resolution = Some(HighTimerResolution::new());
        self.sending = true;
        tracing::info!("LE Audio: sending ISO SDUs on {} BIS (queue {queue_depth})", bis_handles.len());
        tracing::debug!(
            "LE Audio: ISO sender: BIS {bis_handles:04X?}, frame {} us, prefill {} set(s), guard lead {} set(s)",
            self.frame_us,
            self.prefill,
            u64::from(queue_depth) + 2
        );
        self.request_next(out);
    }

    fn reset(&mut self, queue: SharedSduQueue, frame_us: u32) {
        self.prefill = {
            let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
            q.set_pacing_ppm(0);
            q.prefill()
        };
        self.queue = Some(queue);
        self.frame_us = frame_us.max(1);
        self.t0_ms = None;
        self.pacing = Pacing::default();
        self.counters = SendCounters::default();
        self.bytes_sent = 0;
        self.queue_stats = QueueStats::default();
        self.cig_retries = 0;
        self.active = false;
        self.produced = 0;
        self.skipped = 0;
        self.busy = 0;
        self.next_cis = 0;
        self.stall = None;
        self.stall_reported = false;
        self.align_suspect = None;
        self.align_armed = false;
        self.align_in_line = 0;
        self.align_late_base = 0;
        self.unresolved_windows = 0;
        self.align_previous = None;
        self.align_settle = 0;
        self.realigns = 0;
        self.sent_through = None;
        self.trim_windows = 0;
        // The first window is the stream settling
        self.trim_settle = 1;
        self.trims = 0;
        self.trim_burst = 0;
        self.drained_windows = 0;
        self.trim_late_base = 0;
        self.saturation = Saturation::default();
        self.trim_through = None;
        self.quality_todo.clear();
        self.quality_reading = None;
        self.quality_off = false;
        self.quality_busy = 0;
        self.quality_asked = false;
    }

    /// A start, an underrun or a sender held up past its lead: a CIS may
    /// have fallen a frame behind
    fn arm_alignment(&mut self) {
        self.unresolved_windows = 0;
        self.align_armed = true;
        self.align_in_line = 0;
        self.align_previous = None;
        self.align_settle = 1;
        self.align_suspect = None;
        self.pacing.rebase();
    }

    /// Broadcast stop, first step: a round that only some BIS got goes on
    /// until every BIS has its SDU, for [`FINISH_ROUND_INTERVALS`] at most,
    /// and no further round starts. True while it does: the caller stops
    /// once [`IsoSender::take_round_finished`] says so. False: no round to
    /// finish, the caller stops now.
    pub(crate) fn finish_round(&mut self, out: &dyn IsoOut) -> bool {
        if self.finish_by_ms.is_some() {
            return true;
        }
        if self.stopping || !self.sending || self.bigs.is_empty() || !self.round_open || self.served.iter().all(|&s| s)
        {
            return false;
        }
        self.stopping = true;
        let wait = (FINISH_ROUND_INTERVALS * self.frame_us).div_ceil(1000).max(1);
        self.finish_by_ms = Some(out.time_ms().wrapping_add(wait));
        if self.bis_retry.is_empty() {
            // With a BIS waiting to go again, its 1 ms timer runs already
            out.timer_start(wait);
        }
        tracing::debug!(
            "LE Audio: stopping after the round going on ({} of {} BIS still to send, {wait} ms at most)",
            self.served.iter().filter(|&&s| !s).count(),
            self.served.len()
        );
        true
    }

    /// The round of [`IsoSender::finish_round`] is out or its time ran out:
    /// true once
    pub(crate) fn take_round_finished(&mut self) -> bool {
        std::mem::take(&mut self.round_finished)
    }

    /// Stops sending (logs the totals)
    pub(crate) fn stop(&mut self, out: &dyn IsoOut) {
        self.stopping = false;
        self.finish_by_ms = None;
        self.round_finished = false;
        if !self.sending {
            return;
        }
        self.sending = false;
        self.active = false;
        self.timer_resolution = None;
        out.timer_stop();
        if let Some(q) = &self.queue {
            let mut q = q.lock().unwrap_or_else(|e| e.into_inner());
            self.queue_stats = q.stats();
            self.prefill = q.prefill();
            let current = std::mem::take(&mut self.current);
            if !current.is_empty() {
                q.recycle(current);
            }
        }
        for c in &self.cis {
            tracing::info!(
                "LE Audio: CIS 0x{:04X}: {} SDUs sent, {} completed, {} late, {} in the controller at the end",
                c.handle,
                c.sent,
                c.completed,
                c.late,
                c.in_flight.len()
            );
        }
        for c in &mut self.cis {
            c.down();
        }
        self.publish();
        tracing::info!("{}", self.send_counters().stopped_message());
        if self.busy > 0 || self.skipped > 0 {
            tracing::debug!(
                "LE Audio: {} send(s) waited for BTstack's packet buffer, {} interval(s) skipped",
                self.busy,
                self.skipped
            );
        }
        if self.guard_waits > 0 {
            // The run loop's timer follows the system timer resolution
            // (v1 raised it to 1 ms while sending)
            tracing::info!(
                "LE Audio: send guard waited {} time(s), its timer at most {} ms late",
                self.guard_waits,
                self.guard_late_ms
            );
        }
        if self.cig_retries > 0 {
            tracing::info!("LE Audio: asked {} time(s) again for the CIG to become active", self.cig_retries);
        }
    }

    /// Every CIS stalled (no SDU completed for [`STALL_MS`]): why, once;
    /// the caller reports the stream lost
    pub(crate) fn take_stall(&mut self) -> Option<String> {
        self.stall.take()
    }

    /// BIG rounds well below the frame rate for [`RATE_SLOW_WINDOWS`]
    /// windows in a row (the controller takes only some of the SDUs, the
    /// jitter buffer drops the rest): why, once per start
    pub(crate) fn take_slow(&mut self) -> Option<String> {
        self.slow.take()
    }

    /// A round started at `now`: counted in the rate window
    fn count_round(&mut self, now: u32) {
        let Some(start) = self.rate_start_ms else {
            self.rate_start_ms = Some(now);
            self.rate_rounds = 0;
            return;
        };
        self.rate_rounds += 1;
        let span = now.wrapping_sub(start);
        if span < RATE_WINDOW_MS {
            return;
        }
        let intervals = u64::from(span) * 1000 / u64::from(self.frame_us.max(1));
        let pct = self.rate_rounds * 100 / intervals.max(1);
        if pct < RATE_SLOW_PCT {
            self.slow_windows = self.slow_windows.saturating_add(1);
            // Each dip in the log with its time, also one too short to set
            // the BIG up again: what else happened then (a link, a GATT
            // write) shows beside it
            if self.slow_windows == 1 && !self.stopping {
                tracing::info!("LE Audio: BIG rounds dipped to {pct} % of the frame rate ({span} ms)");
            }
            // Receivers may drop their BIS now: the assistants tell them
            // again rather than take it for their own pause
            crate::le::broadcast::note_big_slow();
            tracing::debug!(
                "LE Audio: {} BIG round(s) in {span} ms ({pct} % of the intervals), {} slow window(s) in a row",
                self.rate_rounds,
                self.slow_windows
            );
        } else {
            self.slow_windows = 0;
        }
        self.rate_start_ms = Some(now);
        self.rate_rounds = 0;
        if self.slow_windows >= RATE_SLOW_WINDOWS && !self.slow_reported && !self.stopping {
            self.slow_reported = true;
            let why = format!(
                "BIG rounds at {pct} % of the frame rate for {} s",
                u32::from(self.slow_windows) * RATE_WINDOW_MS / 1000
            );
            tracing::warn!("LE Audio: ISO sending slow: {why}");
            self.slow = Some(why);
        }
    }

    /// HCI events (all of them): LE CIS Established (logged and kept for
    /// the depth), Number Of Completed Packets and the transport's packet
    /// sent (room again: send)
    pub(crate) fn on_hci_event(&mut self, out: &dyn IsoOut, packet: &[u8]) {
        if let Some(e) = events::le_cis_established(packet) {
            self.on_cis_established(e);
            return;
        }
        if let Some((status, handle, q)) = iso_link_quality(packet) {
            self.on_iso_quality(out, status, handle, q);
            return;
        }
        if self.sending && !self.bigs.is_empty() {
            // A BIS send refused while the packet buffer was taken
            if packet.first() == Some(&HCI_EVENT_TRANSPORT_PACKET_SENT) && !self.bis_retry.is_empty() {
                self.retry_bis(out);
            }
            return;
        }
        if !self.sending || !self.active {
            return;
        }
        match packet.first() {
            Some(&HCI_EVENT_NUMBER_OF_COMPLETED_PACKETS) => {
                let now = out.time_ms();
                let mut ours = false;
                for (handle, n) in events::completed_packets(packet) {
                    if let Some(c) = self.cis.iter_mut().find(|c| c.handle == handle && c.alive) {
                        c.on_completed(n, now);
                        ours = true;
                    }
                }
                if ours {
                    self.flush(out);
                }
            }
            Some(&HCI_EVENT_TRANSPORT_PACKET_SENT) => {
                // The packet buffer is free here, before the next SDU takes it
                self.read_next_quality(out);
                self.flush(out);
            }
            _ => {}
        }
    }

    /// A reply to LE Read ISO Link Quality: the change since the last one
    /// logged, the next CIS read
    fn on_iso_quality(&mut self, out: &dyn IsoOut, status: u8, handle: u16, q: IsoQuality) {
        let Some(reading) = self.quality_reading else {
            return;
        };
        // A refusal may come without the handle (Unknown Command)
        if status == 0 && reading != handle {
            return;
        }
        self.quality_reading = None;
        if status != 0 {
            self.quality_off = true;
            self.quality_todo.clear();
            tracing::info!("LE Audio: CIS 0x{reading:04X}: ISO link quality not read (status 0x{status:02X})");
            return;
        }
        if let Some(c) = self.cis.iter_mut().find(|c| c.handle == handle) {
            let since = if c.quality.is_some() {
                "since the last line"
            } else {
                "the controller's totals, earlier links included"
            };
            tracing::info!(
                "LE ISO link quality: CIS 0x{handle:04X} ({since}): {}",
                iso_quality_line(&q, c.quality.as_ref())
            );
            c.quality = Some(q);
        }
        self.read_next_quality(out);
    }

    /// LE Read ISO Link Quality for the next CIS waiting
    fn read_next_quality(&mut self, out: &dyn IsoOut) {
        if self.quality_reading.is_some() || self.quality_off {
            return;
        }
        let Some(&handle) = self.quality_todo.front() else {
            return;
        };
        // The packet buffer is BTstack's until an ISO packet is out: tried
        // again when the transport reports one sent
        let status = if out.can_send_command() { out.read_iso_link_quality(handle) } else { BTSTACK_ACL_BUFFERS_FULL };
        if status == 0 {
            self.quality_todo.pop_front();
            self.quality_reading = Some(handle);
            self.quality_busy = 0;
            if !self.quality_asked {
                self.quality_asked = true;
                tracing::info!("LE Audio: CIS 0x{handle:04X}: reading the controller's ISO link quality");
            }
            return;
        }
        // BTstack had no room for a command: again at the next tick, for
        // a second at most
        self.quality_busy += 1;
        if self.quality_busy >= QUALITY_TRIES {
            tracing::info!(
                "LE Audio: CIS 0x{handle:04X}: ISO link quality read not sent in {} tries (0x{status:02X})",
                self.quality_busy
            );
            self.quality_todo.pop_front();
            self.quality_busy = 0;
        }
    }

    fn on_cis_established(&mut self, e: LeCisEstablished) {
        if e.status != ERROR_CODE_SUCCESS {
            return;
        }
        tracing::info!(
            "LE Audio: CIS 0x{:04X} parameters: NSE {}, BN {} / {}, FT {} / {}, max PDU {} / {}, ISO interval \
             {:.2} ms, transport latency {:.1} / {:.1} ms, PHY {} / {} (C->P / P->C)",
            e.cis_handle,
            e.nse,
            e.bn_c_to_p,
            e.bn_p_to_c,
            e.ft_c_to_p,
            e.ft_p_to_c,
            e.max_pdu_c_to_p,
            e.max_pdu_p_to_c,
            f64::from(e.iso_interval) * 1.25,
            f64::from(e.transport_latency_c_to_p) / 1000.0,
            f64::from(e.transport_latency_p_to_c) / 1000.0,
            phy_name(e.phy_c_to_p),
            phy_name(e.phy_p_to_c)
        );
        self.links.retain(|l| l.cis_handle != e.cis_handle);
        if self.links.len() >= LINKS_MAX {
            self.links.remove(0);
        }
        self.links.push(e);
    }

    /// The most SDUs the flush timeouts of these CIS need queued; None when
    /// none of them is known
    fn flush_need(&self, handles: &[u16], frame_us: u32) -> Option<u8> {
        handles
            .iter()
            .filter_map(|h| self.links.iter().find(|l| l.cis_handle == *h))
            .filter(|l| l.bn_c_to_p > 0 && l.iso_interval > 0)
            .map(|l| depth_for_flush(l.ft_c_to_p, u32::from(l.iso_interval) * 1250, frame_us))
            .max()
    }

    /// HCI_EVENT_BIS_CAN_SEND_NOW: the last BIS of all BIGs completes the
    /// round
    pub(crate) fn on_bis_can_send_now(&mut self, out: &dyn IsoOut, packet: &[u8]) {
        if !self.sending {
            return;
        }
        let Some(ev) = events::bis_can_send_now(packet) else { return };
        let Some(k) = self.bigs.iter().position(|&(big, _)| big == ev.big_handle) else { return };
        // By index: BTstack's event lacks the handle
        let first = self.bigs[k].1;
        let end = self.bigs.get(k + 1).map_or(self.cis_handles.len(), |&(_, next)| next);
        let index = first + usize::from(ev.bis_index);
        if index >= end {
            return;
        }
        let handle = self.cis_handles[index];
        self.on_bis_can_send(out, handle);
    }

    fn on_bis_can_send(&mut self, out: &dyn IsoOut, handle: u16) {
        let Some(index) = self.cis_handles.iter().position(|&h| h == handle) else { return };
        if !self.round_open || self.served[index] {
            if self.stopping {
                // Stopping: no further round
                return;
            }
            // First BIS of a round: the next frame interval for all BIS
            self.start_round();
            self.count_round(out.time_ms());
        }
        self.bis_retry.retain(|&i| i != index);
        if !self.send_bis(out, index) {
            // Refused while BTstack's packet buffer is taken: again once it
            // is free (transport packet sent; the timer if that is missed)
            self.bis_retry.push(index);
            out.timer_start(1);
            return;
        }
        self.end_round_if_done(out);
    }

    /// Sends the BIS its SDU of the current round; false: refused while
    /// BTstack's packet buffer was taken (nothing sent, nothing counted:
    /// the same SDU goes again with the same sequence number)
    fn send_bis(&mut self, out: &dyn IsoOut, index: usize) -> bool {
        let handle = self.cis_handles[index];
        if self.current.len() == self.cis_handles.len() {
            let status = out.send(handle, self.seq[index], &self.current[index]);
            tracing::trace!(
                "LE Audio: ISO SDU on 0x{:04X}: seq {}, {} bytes, status 0x{status:02X}",
                handle,
                self.seq[index],
                self.current[index].len()
            );
            if status == BTSTACK_ACL_BUFFERS_FULL {
                self.busy += 1;
                return false;
            }
            self.seq[index] = self.seq[index].wrapping_add(1);
            if status == ERROR_CODE_SUCCESS {
                self.counters.sdus_sent += 1;
                self.bytes_sent += self.current[index].len() as u64;
            } else {
                self.send_error(handle, status);
            }
        }
        self.served[index] = true;
        true
    }

    /// The BIS refused before go again (in order) until one is refused
    fn retry_bis(&mut self, out: &dyn IsoOut) {
        while let Some(&index) = self.bis_retry.first() {
            if !self.send_bis(out, index) {
                out.timer_start(1);
                return;
            }
            self.bis_retry.remove(0);
        }
        self.end_round_if_done(out);
    }

    /// Every BIS of every BIG has its SDU: the next round
    fn end_round_if_done(&mut self, out: &dyn IsoOut) {
        if self.round_open && self.served.iter().all(|&s| s) {
            self.round_open = false;
            self.publish();
            if self.finish_by_ms.take().is_some() {
                // Stopping: every BIS ends on this round's SDU
                self.round_finished = true;
                return;
            }
            self.request_next(out);
        }
    }

    fn send_error(&mut self, handle: u16, status: u8) {
        self.counters.send_errors += 1;
        let n = self.counters.send_errors;
        if n <= 10 || n.is_power_of_two() {
            tracing::debug!("LE Audio: ISO send on 0x{handle:04X} failed (0x{status:02X}), {n} send error(s) so far");
        }
    }

    /// The next set of the jitter buffer, or the silence set on an underrun
    fn take_set(&mut self) -> SduSet {
        let Some(q) = &self.queue else { return SduSet::new() };
        let mut q = q.lock().unwrap_or_else(|e| e.into_inner());
        tracing::trace!("LE Audio: SDU set {}, {} set(s) buffered", self.counters.sets_sent + 1, q.len());
        let set = match q.pop() {
            Some(set) => set,
            None => {
                let mut set = q.spare().unwrap_or_default();
                let silence = q.silence();
                let same_shape = set.len() == silence.len() && set.iter().zip(silence).all(|(a, b)| a.len() == b.len());
                if same_shape {
                    for (dst, src) in set.iter_mut().zip(silence) {
                        dst.copy_from_slice(src);
                    }
                } else {
                    set = silence.clone();
                }
                set
            }
        };
        let underrun = q.take_underrun();
        self.queue_stats = q.stats();
        self.prefill = q.prefill();
        drop(q);
        if let Some(u) = underrun {
            tracing::warn!("{u}");
            self.arm_alignment();
        }
        self.counters.sets_sent += 1;
        if self.counters.sets_sent.is_multiple_of(1000) {
            tracing::debug!("{}", self.send_counters().stats_message());
        }
        set
    }

    fn recycle(&self, set: SduSet) {
        if let Some(q) = &self.queue
            && !set.is_empty()
        {
            q.lock().unwrap_or_else(|e| e.into_inner()).recycle(set);
        }
    }

    fn start_round(&mut self) {
        let next = self.take_set();
        let old = std::mem::replace(&mut self.current, next);
        self.recycle(old);
        self.guard.round_started();
        self.round_open = true;
        self.served.fill(false);
        self.bis_retry.clear();
    }

    /// A CIS of the stream disconnected: the others go on
    pub(crate) fn on_cis_down(&mut self, out: &dyn IsoOut, handle: u16) {
        if !self.sending {
            return;
        }
        for c in self.cis.iter_mut().filter(|c| c.handle == handle) {
            c.down();
        }
        tracing::debug!(
            "LE Audio: ISO sender: CIS 0x{handle:04X} down, {} of {} still up",
            self.cis.iter().filter(|c| c.alive).count(),
            self.cis.len()
        );
        if self.active {
            self.flush(out);
        }
    }

    /// TIMER_ISO: the next interval (CIS), the CIG asked again, or the
    /// guard's wait is over (BIG)
    pub(crate) fn on_timer(&mut self, out: &dyn IsoOut) {
        let guard_wait = self.guard_due_ms.take();
        if let Some(due) = guard_wait {
            let late = out.time_ms().wrapping_sub(due) as i32;
            tracing::trace!("LE Audio: send guard timer, {late} ms late");
            self.guard_late_ms = self.guard_late_ms.max(late.max(0) as u32);
        }
        if !self.sending {
            return;
        }
        if !self.bigs.is_empty() {
            if !self.bis_retry.is_empty() {
                self.retry_bis(out);
            } else if guard_wait.is_some() && self.finish_by_ms.is_none() {
                self.request_bigs(out);
            }
            if let Some(by) = self.finish_by_ms {
                let now = out.time_ms();
                if !past(by, now) {
                    // Never waits on a controller that gives no room
                    tracing::debug!(
                        "LE Audio: the round going on did not finish in time ({} BIS without its SDU), stopping",
                        self.served.iter().filter(|&&s| !s).count()
                    );
                    self.finish_by_ms = None;
                    self.round_open = false;
                    self.bis_retry.clear();
                    self.round_finished = true;
                } else if self.bis_retry.is_empty() {
                    out.timer_start(by.wrapping_sub(now));
                }
            }
        } else if self.active {
            self.tick(out);
        } else {
            self.activate(out);
        }
    }

    /// Starts pacing once BTstack accepts a CIS request (the CIG is active)
    fn activate(&mut self, out: &dyn IsoOut) {
        let Some(handle) = self.cis.iter().find(|c| c.alive).map(|c| c.handle) else { return };
        let status = out.request_can_send(handle);
        if status == ERROR_CODE_COMMAND_DISALLOWED {
            // The CIG is not active yet (ISO data paths being set up)
            self.cig_retries += 1;
            tracing::debug!("LE Audio: CIG not active yet, asking again in {CIG_NOT_ACTIVE_RETRY_MS} ms");
            out.timer_start(CIG_NOT_ACTIVE_RETRY_MS);
            return;
        }
        let now = out.time_ms();
        self.active = true;
        self.t0_ms = Some(now);
        self.last_stats_ms = now;
        self.last_health_ms = now;
        self.last_align_ms = now;
        self.last_trim_ms = now;
        self.fast_realign = super::bap::fast_realign();
        self.arm_alignment();
        for c in &mut self.cis {
            c.progress_ms = now;
        }
        self.tick(out);
    }

    /// One interval (or more after a late timer): the due SDU sets to the
    /// CIS, sending, the health checks, the timer for the next one
    fn tick(&mut self, out: &dyn IsoOut) {
        let now = out.time_ms();
        let advance = self.pacing.advance(now);
        if let Some(t0) = &mut self.t0_ms {
            *t0 = t0.wrapping_sub_signed(advance);
        }
        let t0 = *self.t0_ms.get_or_insert(now);
        let elapsed_ms = u64::from(now.wrapping_sub(t0));
        let frame = u64::from(self.frame_us);
        let lead = lead_sets();
        let due = elapsed_ms * 1000 / frame + lead;
        // Held up past the lead (issue #841): a whole interval went by
        // without its SDU, so the controllers ran dry like after an
        // underrun, and one CIS may have come back a frame behind
        let ran_dry = due - lead > self.produced;
        // After the run loop was held up: the intervals whose SDUs could no
        // longer be played in time are skipped, the others made at once
        let catch_up = self.pending_max.max(1) as u64;
        if due > self.produced + catch_up {
            let skip = due - catch_up - self.produced;
            tracing::debug!("LE Audio: ISO sender held up {elapsed_ms} ms in: {skip} interval(s) skipped");
            self.skipped += skip;
            self.produced += skip;
        }
        if ran_dry {
            tracing::debug!("LE Audio: ISO sender held up past its lead: checking the CIS alignment again");
            self.arm_alignment();
        }
        while self.produced < due {
            self.produce(now);
        }
        // Before the SDUs take BTstack's packet buffer again (the last one
        // is out by now)
        self.read_next_quality(out);
        self.flush(out);
        // flush() reads the clock again and may set a CIS's progress later
        // than `now`
        self.check(out.time_ms());
        let next_ms = ((self.produced + 1).saturating_sub(lead) * frame).div_ceil(1000);
        let wait = next_ms.saturating_sub(elapsed_ms).clamp(1, 1000) as u32;
        out.timer_start(wait);
    }

    /// The next SDU set to every CIS that is up, with its interval's
    /// sequence number
    fn produce(&mut self, now: u32) {
        let seq = self.produced as u16;
        // Its interval (the lead ahead of when it is made), plus the budget
        let t0 = self.t0_ms.unwrap_or(now);
        let interval_end_ms = ((self.produced + 1) * u64::from(self.frame_us) / 1000) as u32;
        let deadline = t0.wrapping_add(interval_end_ms).wrapping_add(self.budget_ms);
        self.produced += 1;
        let set = self.take_set();
        if let Some(through) = self.trim_through {
            if seq_not_after(seq, through) {
                // Trimmed: left out on every CIS
                if seq == through {
                    self.trim_through = None;
                }
                self.recycle(set);
                return;
            }
            self.trim_through = None;
        }
        if set.len() == self.cis.len() {
            let max = self.pending_max;
            let lockstep = self.lockstep();
            for (c, sdu) in self.cis.iter_mut().zip(&set) {
                if c.skip > 0 {
                    // Left out: the CIS holds one SDU less from now on
                    c.skip -= 1;
                    continue;
                }
                if c.alive {
                    c.give(seq, sdu, deadline, now, max, lockstep);
                }
            }
        } else {
            tracing::trace!("LE Audio: SDU set has {} SDUs for {} CIS, nothing sent", set.len(), self.cis.len());
        }
        self.recycle(set);
    }

    /// Sends what waits, one SDU per CIS in turn, while each has room in
    /// the controller; stops while BTstack's packet buffer is taken
    fn flush(&mut self, out: &dyn IsoOut) {
        let n = self.cis.len();
        if !self.active || n == 0 {
            return;
        }
        let depth = usize::from(self.depth);
        let now = out.time_ms();
        let mut sent = false;
        let mut lockstep = self.lockstep();
        loop {
            let mut any = false;
            for k in 0..n {
                let i = (self.next_cis + k) % n;
                let c = &mut self.cis[i];
                if !c.alive || c.in_flight.len() >= depth {
                    continue;
                }
                c.drop_expired(now, self.pending_max, lockstep);
                let Some(p) = c.pending.front() else { continue };
                let status = out.send(c.handle, p.seq, &p.sdu);
                tracing::trace!(
                    "LE Audio: ISO SDU on 0x{:04X}: seq {}, {} bytes, status 0x{status:02X}",
                    c.handle,
                    p.seq,
                    p.sdu.len()
                );
                if status == BTSTACK_ACL_BUFFERS_FULL {
                    // Sent again (same SDU, same number) once the buffer
                    // is free; this CIS first
                    self.busy += 1;
                    self.next_cis = i;
                    return;
                }
                let Some(p) = c.pending.pop_front() else { continue };
                if status == ERROR_CODE_SUCCESS {
                    if c.in_flight.is_empty() {
                        c.progress_ms = now;
                    }
                    c.in_flight.push_back((now, p.seq));
                    c.window_peak = c.window_peak.max(c.in_flight.len());
                    c.sent += 1;
                    c.window_sent += 1;
                    self.counters.sdus_sent += 1;
                    self.bytes_sent += p.sdu.len() as u64;
                    if self.sent_through.is_none_or(|s| (p.seq.wrapping_sub(s) as i16) > 0) {
                        self.sent_through = Some(p.seq);
                        lockstep.sent_through = self.sent_through;
                    }
                } else {
                    c.late += 1;
                    c.window_late += 1;
                    let handle = c.handle;
                    self.send_error(handle, status);
                }
                self.cis[i].free.push(p.sdu);
                any = true;
            }
            if !any {
                break;
            }
            sent = true;
        }
        // The next CIS goes first next time
        if sent {
            self.next_cis = (self.next_cis + 1) % n;
        }
    }

    fn lockstep(&self) -> Lockstep {
        Lockstep { sent_through: self.sent_through, grace_ms: self.budget_ms }
    }

    /// Stall watchdog, counters once a second, the health line every 10 s
    fn check(&mut self, now: u32) {
        let mut up = 0;
        let mut stalled = 0;
        let mediatek = MEDIATEK.load(Ordering::Relaxed);
        let mut limit_ms = 0;
        for c in self.cis.iter_mut().filter(|c| c.alive) {
            up += 1;
            let idle = c.idle_ms(now);
            let limit = stall_ms(mediatek, c.completed);
            limit_ms = limit_ms.max(limit);
            if !c.stalled && !c.in_flight.is_empty() && idle >= limit {
                c.stalled = true;
                tracing::warn!(
                    "LE Audio: CIS 0x{:04X}: no SDU completed for {} s ({} SDU(s) in the controller)",
                    c.handle,
                    idle / 1000,
                    c.in_flight.len()
                );
            }
            stalled += usize::from(c.stalled);
        }
        if up > 0 && stalled == up && !self.stall_reported {
            self.stall_reported = true;
            let why = format!("no SDU completed on any CIS for {} s", limit_ms / 1000);
            tracing::warn!("LE Audio: ISO sending stalled: {why}");
            self.stall = Some(why);
        } else if stalled > 0 && stalled < up && self.stall.is_none() {
            tracing::trace!("LE Audio: {stalled} of {up} CIS stalled, the others play on");
        }
        self.check_windows(now, super::bap::fast_realign());
        if now.wrapping_sub(self.last_stats_ms) >= STATS_MS {
            self.last_stats_ms = now;
            self.refresh_queue_stats();
            self.publish();
        }
        let since = now.wrapping_sub(self.last_health_ms);
        if since >= HEALTH_MS {
            self.last_health_ms = now;
            let secs = f64::from(since) / 1000.0;
            let depth = self.depth;
            let per_cis: Vec<String> = self.cis.iter_mut().map(|c| c.health(secs, depth)).collect();
            self.update_pacing();
            let s = self.stats();
            tracing::info!(
                "LE stream health: {} | {} silence set(s), {} underrun(s), {} jitter buffer overflow(s), {} send \
                 error(s)",
                per_cis.join(" | "),
                s.silence_sets,
                s.underruns,
                s.overflows,
                s.send_errors
            );
            // The controller's view of the same CIS: read one at a time
            // (a reply that never came is given up here). Only while Game
            // Mode is allowed (its Developer setting, --le-game-mode or a
            // replay): other streams send no extra command
            if let Some(h) = self.quality_reading.take() {
                tracing::info!("LE Audio: CIS 0x{h:04X}: no answer to the ISO link quality read in 10 s");
            }
            if !self.quality_off && super::bap::game_mode() {
                self.quality_todo = self.cis.iter().filter(|c| c.alive).map(|c| c.handle).collect();
            }
        }
    }

    fn update_pacing(&mut self) {
        let mut low = u32::MAX;
        let mut high = 0;
        let mut count = 0;
        for cis in self.cis.iter().filter(|c| c.alive) {
            let Some(ms) = cis.pacing_median_ms else {
                count = 0;
                break;
            };
            low = low.min(ms);
            high = high.max(ms);
            count += 1;
        }
        // A one-sided delay belongs to the alignment check. Do not steer
        // the common clock from a stalled or asymmetric pair.
        let median = (count >= 2 && (high - low).saturating_mul(1000) < self.frame_us).then_some(low);
        let floor = self.burst_number().max(lead_sets() as usize);
        let old = self.pacing.ppm;
        let ppm = self.pacing.update(median, self.frame_us, floor as u32);
        if old != ppm {
            if let Some(queue) = &self.queue {
                queue.lock().unwrap_or_else(|e| e.into_inner()).set_pacing_ppm(ppm);
            }
            tracing::info!(
                "LE Audio: CIS pacing {ppm} ppm (median {median:?} ms, held at {:?} ms)",
                self.pacing.target_us.map(|us| us / 1000)
            );
        }
    }

    fn check_windows(&mut self, now: u32, fast: bool) {
        if self.fast_realign != fast {
            self.fast_realign = fast;
            self.unresolved_windows = 0;
            self.align_in_line = 0;
            self.last_align_ms = now;
            self.align_suspect = None;
            for cis in &mut self.cis {
                cis.align_ms.clear();
                cis.align_late = cis.late;
            }
        }
        let interval = if fast { FAST_ALIGN_WINDOW_MS } else { ALIGN_WINDOW_MS };
        if now.wrapping_sub(self.last_align_ms) >= interval {
            self.last_align_ms = now;
            self.check_alignment();
        }
        if now.wrapping_sub(self.last_trim_ms) >= TRIM_WINDOW_MS {
            self.last_trim_ms = now;
            self.check_backlog();
        }
    }

    /// Alignment window over: a CIS a frame behind the earliest one in
    /// [`ALIGN_CONFIRM`] windows in a row gets one SDU left out
    fn check_alignment(&mut self) {
        // Every missing, lossy or out-of-line window breaks the run.
        let in_line = std::mem::take(&mut self.align_in_line);
        let unresolved = std::mem::take(&mut self.unresolved_windows);
        let min_samples = if self.fast_realign { FAST_ALIGN_MIN_SAMPLES } else { ALIGN_MIN_SAMPLES };
        let delays: Vec<_> = self
            .cis
            .iter_mut()
            .enumerate()
            .filter(|(_, c)| c.alive)
            .filter_map(|(i, c)| c.take_align_delays(min_samples).map(|(low, median)| (i, low, median)))
            .collect();
        if delays.len() < 2 || super::bap::realign_off() {
            self.align_suspect = None;
            return;
        }
        if self.align_settle > 0 {
            self.align_settle -= 1;
            return;
        }
        // In line, a CIS completes later than another by the difference of
        // their places in the CIG event: each low is taken from its place
        let frame_us = i64::from(self.frame_us);
        let adjusted = |i: usize, ms: u32| i64::from(ms) * 1000 - i64::from(self.anchor_offset_us(self.cis[i].handle));
        let ordered = delays.iter().copied();
        let Some((first, earliest, first_median)) = ordered.clone().min_by_key(|&(i, low, _)| adjusted(i, low)) else {
            return;
        };
        let Some((late, latest, last_median)) = ordered.max_by_key(|&(i, low, _)| adjusted(i, low)) else {
            return;
        };
        let threshold_us = (frame_us * i64::from(ALIGN_THRESHOLD_PCT) / 100).max(1000);
        let handle = self.cis[late].handle;
        let skew_us = adjusted(late, latest) - adjusted(first, earliest);
        let median_skew = adjusted(late, last_median) - adjusted(first, first_median);
        // A controller that reports the completions of all CIS together
        // shows no gap while in line, whatever their places: completions
        // that close together are left alone
        let together = i64::from(latest.abs_diff(earliest)) * 1000 < frame_us - threshold_us;
        if skew_us < frame_us / 2 || together {
            if !self.fast_realign || median_skew.abs() < frame_us / 2 || together {
                self.align_in_line = in_line.saturating_add(1);
                if self.align_in_line >= ALIGN_CONFIRM {
                    self.align_late_base = self.cis.iter().map(|c| c.late).sum();
                    self.align_armed = true;
                    self.align_previous = None;
                }
            }
            self.align_suspect = None;
            return;
        }
        let frames_behind = |us: i64| ((us + frame_us / 2) / frame_us) as u32;
        let mut measured = frames_behind(skew_us);
        if !self.align_armed {
            let Some((_, confirmed)) = self.align_previous.filter(|&(previous, _)| previous == handle) else {
                self.align_suspect = None;
                return;
            };
            let remaining = confirmed.saturating_sub(u32::from(ALIGN_FRAMES_MAX));
            if measured > remaining {
                // The queue can grow during confirmation. Only skip as
                // many additional frames as both percentiles support.
                let common = skew_us.min(median_skew);
                if common < i64::from(confirmed) * frame_us + threshold_us {
                    // A partial correction can leave a stable offset even
                    // when only one controller queue is full. Rebuild once
                    // delivery is clean instead of repeatedly skipping audio.
                    let losses = self.cis.iter().map(|c| c.late).sum::<u64>();
                    if delays.len() == 2
                        && common >= 0
                        && frames_behind(common) >= u32::from(RESYNC_GAP_FRAMES)
                        && losses.saturating_sub(self.align_late_base) >= RESYNC_MIN_LOSS
                        && self.cis[late].skip == 0
                    {
                        self.unresolved_windows = unresolved.saturating_add(1);
                        if self.unresolved_windows == ALIGN_CONFIRM {
                            tracing::warn!("LE Audio: CIS 0x{handle:04X} still lags after correction ({common} us)");
                        }
                    }
                    self.align_suspect = None;
                    return;
                }
                measured = frames_behind(common);
            }
        }
        // In a short window a few early completions can move p10 by a
        // full frame. Require the middle of the distribution to agree.
        if skew_us < threshold_us || (self.fast_realign && median_skew < frame_us / 2) {
            self.align_suspect = None;
            return;
        }
        // Whole frames behind (a CIS may hold more than one SDU too many)
        let windows = match self.align_suspect {
            Some((h, n)) if h == handle => {
                self.align_min_frames = self.align_min_frames.min(measured);
                n + 1
            }
            _ => {
                self.align_min_frames = measured;
                1
            }
        };
        if windows < ALIGN_CONFIRM {
            tracing::debug!(
                "LE Audio: CIS 0x{handle:04X} completes {:.1} ms later than in line with the earliest CIS ({latest} \
                 vs {earliest} ms, p{ALIGN_PERCENTILE}, window {windows} of {ALIGN_CONFIRM})",
                skew_us as f64 / 1000.0
            );
            self.align_suspect = Some((handle, windows));
            return;
        }
        self.align_suspect = None;
        self.align_armed = false;
        let frames = self.align_min_frames.min(u32::from(ALIGN_FRAMES_MAX)) as u8;
        self.align_previous = Some((handle, self.align_min_frames));
        self.pacing.rebase();
        self.realigns += 1;
        self.cis[late].skip = frames;
        tracing::info!(
            "LE Audio: CIS 0x{handle:04X} plays {frames} frame(s) behind the others (completion {latest} vs \
             {earliest} ms, p{ALIGN_PERCENTILE}, {:.1} ms later than in line): {frames} SDU(s) left out to bring it \
             in line (correction #{})",
            skew_us as f64 / 1000.0,
            self.realigns
        );
    }

    /// Trim window over: when every CIS kept at least [`TRIM_MARGIN`] SDUs
    /// more in the controller than the stream needs, at every completion,
    /// in [`TRIM_CONFIRM`] windows in a row, every CIS leaves out as many
    /// (the same ones, so they stay in line). Such a queue builds up when
    /// the controller starts sending late (issue #86: an MT7925 that began
    /// after the queue was full kept 12 SDUs, 100 ms, from then on).
    fn check_backlog(&mut self) {
        let lows: Vec<Option<usize>> = self.cis.iter_mut().filter(|c| c.alive).map(|c| c.low.take()).collect();
        let busy = self.trim_through.is_some() || self.cis.iter().any(|c| c.alive && c.skip > 0);
        let sequences: Vec<_> = self.cis.iter_mut().filter(|c| c.alive).map(|c| c.completed_seq.take()).collect();
        let late = self.cis.iter().map(|c| c.late).sum::<u64>();
        let low = lows.iter().copied().min().flatten().filter(|_| !busy);
        let keep = self.backlog_keep();
        let saturated =
            low.is_some_and(|n| n >= usize::from(self.depth.saturating_sub(1)) && backlog_trim(n, keep) > 0);
        let exhausted = self.trim_burst >= TRIM_MAX;
        let losses = late.saturating_sub(self.trim_late_base);
        let new_loss = late != self.saturation.late;
        self.saturation.observe(
            late,
            &sequences,
            saturated && exhausted && self.trim_settle == 0 && losses >= RESYNC_MIN_LOSS && !super::bap::realign_off(),
        );
        let Some(low) = low else {
            self.drained_windows = 0;
            self.trim_windows = 0;
            return;
        };
        if self.trim_settle > 0 {
            self.trim_settle -= 1;
            return;
        }
        let frames = backlog_trim(low, keep);
        if frames == 0 {
            self.trim_windows = 0;
            if lows.iter().flatten().any(|&n| backlog_trim(n, keep) != 0) {
                self.drained_windows = 0;
                return;
            }
            self.drained_windows = self.drained_windows.saturating_add(1);
            if self.drained_windows >= TRIM_CONFIRM {
                self.trim_burst = 0;
                self.trim_late_base = late;
            }
            return;
        }
        self.drained_windows = 0;
        if exhausted && (!saturated || losses == 0 || new_loss) {
            self.trim_windows = 0;
            return;
        }
        self.trim_windows += 1;
        let required = if exhausted { SATURATED_WINDOWS } else { TRIM_CONFIRM };
        if self.trim_windows < required {
            return;
        }
        // Give the session a full reporting interval to rebuild before
        // falling back to a trim when automatic reconnect is unavailable.
        if self.saturation.windows == SATURATED_WINDOWS {
            return;
        }
        if exhausted {
            self.trim_burst = 0;
            self.trim_late_base = late;
        }
        self.trim_windows = 0;
        // The next window still sees the queue as it was
        self.trim_settle = 1;
        self.trims += 1;
        self.trim_burst += 1;
        self.pacing.rebase();
        // Start at the newest queue head. Earlier SDUs may already have
        // gone to a faster CIS and must still go to the slower one.
        let made = self.produced as u16;
        let next = self
            .cis
            .iter()
            .filter(|c| c.alive)
            .map(|c| c.pending.front().map_or(made, |p| p.seq))
            .min_by_key(|&seq| made.wrapping_sub(seq))
            .unwrap_or(made);
        let through = next.wrapping_add(u16::from(frames) - 1);
        for c in self.cis.iter_mut().filter(|c| c.alive) {
            let start = c.pending.partition_point(|p| !seq_not_after(next, p.seq));
            let end = c.pending.partition_point(|p| seq_not_after(p.seq, through));
            for p in c.pending.drain(start..end) {
                c.free.push(p.sdu);
            }
        }
        self.trim_through = (!seq_not_after(through, made.wrapping_sub(1))).then_some(through);
        tracing::info!(
            "LE Audio: at least {low} SDUs stood in the controller or waited per CIS (the stream needs {keep}): \
             {frames} SDU(s) left out on every CIS, {} ms less delay ({} of {TRIM_MAX})",
            u32::from(frames) * self.frame_us / 1000,
            self.trim_burst
        );
    }

    /// SDUs a CIS needs in the controller: the lead, one ISO event's SDUs
    /// (its burst number) and one more
    fn backlog_keep(&self) -> usize {
        lead_sets() as usize + self.burst_number() + 1
    }

    fn burst_number(&self) -> usize {
        self.cis
            .iter()
            .filter_map(|c| self.links.iter().find(|l| l.cis_handle == c.handle))
            .map(|l| usize::from(l.bn_c_to_p))
            .max()
            .unwrap_or(1)
            .max(1)
    }

    /// How long after the CIG event's start the events of the CIS `handle`
    /// begin (LE CIS Established), us; 0 while not known
    fn anchor_offset_us(&self, handle: u16) -> u32 {
        self.links
            .iter()
            .find(|l| l.cis_handle == handle)
            .map_or(0, |l| l.cig_sync_delay.saturating_sub(l.cis_sync_delay))
    }

    fn refresh_queue_stats(&mut self) {
        if let Some(q) = &self.queue {
            let q = q.lock().unwrap_or_else(|e| e.into_inner());
            self.queue_stats = q.stats();
            self.prefill = q.prefill();
        }
    }

    pub fn stats(&self) -> LeStreamStats {
        let c = self.send_counters();
        LeStreamStats {
            sets_encoded: c.sets_encoded,
            sets_sent: c.sets_sent,
            sdus_sent: c.sdus_sent,
            bytes_sent: self.bytes_sent,
            silence_sets: c.silence_sets,
            underruns: c.underruns,
            overflows: c.overflows,
            send_errors: c.send_errors,
            prefill: self.prefill as u32,
            late_sdus: self.cis.iter().map(|c| c.late).sum(),
            cis_resync_needed: self.saturation.windows >= SATURATED_WINDOWS || self.unresolved_windows >= ALIGN_CONFIRM,
            cis_stalled: self.cis_stalled(),
            transport_latency_us: self
                .cis_handles
                .iter()
                .filter_map(|h| self.links.iter().find(|l| l.cis_handle == *h))
                .map(|l| l.transport_latency_c_to_p)
                .max()
                .unwrap_or(0),
        }
    }

    /// Stalled CIS while others play; 0 when none plays (the stream is
    /// lost then, not partial)
    fn cis_stalled(&self) -> u32 {
        let up = self.cis.iter().filter(|c| c.alive).count();
        let stalled = self.cis.iter().filter(|c| c.alive && c.stalled).count();
        if stalled < up { stalled as u32 } else { 0 }
    }

    fn send_counters(&self) -> SendCounters {
        SendCounters {
            sets_encoded: self.queue_stats.sets_pushed,
            silence_sets: self.queue_stats.silence_sets,
            underruns: self.queue_stats.underruns,
            overflows: self.queue_stats.overflows,
            ..self.counters
        }
    }

    fn publish(&self) {
        *self.stats_out.lock().unwrap_or_else(|e| e.into_inner()) = self.stats();
    }

    /// BIS can-send-now of every BIG (one round for all)
    fn request_bigs(&self, out: &dyn IsoOut) {
        for &(big, _) in &self.bigs {
            out.request_bis_can_send(big);
        }
    }

    /// BIG: the next round now, or once the guard allows it
    fn request_next(&mut self, out: &dyn IsoOut) {
        if self.bigs.is_empty() || !self.sending || self.cis_handles.is_empty() {
            return;
        }
        let now = out.time_ms();
        let t0 = *self.t0_ms.get_or_insert(now);
        let elapsed_ms = u64::from(now.wrapping_sub(t0));
        if self.guard.may_send(elapsed_ms * 1000) {
            self.request_bigs(out);
            return;
        }
        // Ahead of real time (a controller that completes SDUs early): wait
        let due_ms = self.guard.next_due_us() / 1000;
        let wait = if due_ms > elapsed_ms { due_ms - elapsed_ms } else { u64::from(self.frame_us / 1000) };
        let wait = wait.clamp(1, 1000) as u32;
        self.guard_waits += 1;
        tracing::trace!("LE Audio: send guard: {elapsed_ms} ms in, ahead of real time, waiting {wait} ms");
        self.guard_due_ms = Some(now.wrapping_add(wait));
        out.timer_start(wait);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use btstack_sys::consts::HCI_EVENT_BIS_CAN_SEND_NOW;
    use le_audio::sdu_queue::SduQueue;

    use super::*;

    #[derive(Default)]
    struct Fake {
        now: Cell<u32>,
        log: RefCell<Vec<String>>,
        /// CIS requests still refused with Command Disallowed (CIG not active)
        refuse: Cell<u32>,
        /// Sends still refused with BTSTACK_ACL_BUFFERS_FULL
        busy: Cell<u32>,
        /// Added to the clock after each read (a clock that moves on while
        /// the sender works)
        step: Cell<u32>,
    }

    impl Fake {
        fn take(&self) -> Vec<String> {
            self.log.borrow_mut().drain(..).collect()
        }

        /// The sends of the log so far, the rest dropped
        fn sends(&self) -> Vec<String> {
            self.take().into_iter().filter(|l| l.starts_with("send")).collect()
        }
    }

    impl IsoOut for Fake {
        fn time_ms(&self) -> u32 {
            let now = self.now.get();
            self.now.set(now.wrapping_add(self.step.get()));
            now
        }
        fn set_queue(&self, packets: u8) {
            self.log.borrow_mut().push(format!("queue {packets}"));
        }
        fn request_can_send(&self, cis: u16) -> u8 {
            self.log.borrow_mut().push(format!("request {cis:x}"));
            if self.refuse.get() > 0 {
                self.refuse.set(self.refuse.get() - 1);
                return ERROR_CODE_COMMAND_DISALLOWED;
            }
            ERROR_CODE_SUCCESS
        }
        fn request_bis_can_send(&self, big: u8) {
            self.log.borrow_mut().push(format!("request BIG {big}"));
        }
        fn send(&self, cis: u16, seq: u16, sdu: &[u8]) -> u8 {
            if self.busy.get() > 0 {
                self.busy.set(self.busy.get() - 1);
                self.log.borrow_mut().push(format!("busy {cis:x} #{seq}"));
                return BTSTACK_ACL_BUFFERS_FULL;
            }
            self.log.borrow_mut().push(format!("send {cis:x} #{seq} {:x}", sdu[0]));
            0
        }
        fn timer_start(&self, ms: u32) {
            self.log.borrow_mut().push(format!("timer {ms}"));
        }
        fn timer_stop(&self) {
            self.log.borrow_mut().push("timer stop".into());
        }
    }

    /// As BTstack 1.8.1 emits it: without the BIS handle
    fn bis_can_send(big: u8, index: u8, _bis: u16) -> [u8; 4] {
        [HCI_EVENT_BIS_CAN_SEND_NOW, 2, big, index]
    }

    fn completed(handle: u16, n: u16) -> [u8; 7] {
        [HCI_EVENT_NUMBER_OF_COMPLETED_PACKETS, 5, 1, handle as u8, (handle >> 8) as u8, n as u8, (n >> 8) as u8]
    }

    const PACKET_SENT: [u8; 2] = [HCI_EVENT_TRANSPORT_PACKET_SENT, 0];

    fn queue(cis: usize) -> SharedSduQueue {
        let q: SharedSduQueue = Arc::new(Mutex::new(SduQueue::new()));
        q.lock().unwrap().configure(QUEUE_DEPTH, vec![vec![0xEE; 4]; cis]);
        q
    }

    fn set(tag: u8) -> SduSet {
        vec![vec![tag; 4], vec![tag; 4]]
    }

    /// Advances the fake clock to `ms` and fires the timer
    #[test]
    fn iso_link_quality_reply_is_read_and_logged_as_a_change() {
        let mut p = vec![HCI_EVENT_COMMAND_COMPLETE, 34, 1, 0x75, 0x20, 0, 0x17, 0x00];
        for v in [12u32, 3, 40, 520, 7, 0, 0] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        let (status, handle, q) = iso_link_quality(&p).unwrap();
        assert_eq!((status, handle, q), (0, 0x17, [12, 3, 40, 520, 7, 0, 0]));
        let prev = [10, 1, 40, 500, 7, 0, 0];
        assert_eq!(
            iso_quality_line(&q, Some(&prev)),
            "2 unacked, 2 flushed, 0 sent in the last subevent, 20 retransmitted, 0 CRC errors, 0 unreceived, 0 duplicates"
        );
        // Unknown Command: refused, read no more
        let refused = [HCI_EVENT_COMMAND_COMPLETE, 4, 1, 0x75, 0x20, 0x01];
        assert_eq!(iso_link_quality(&refused).map(|r| r.0), Some(1));
        let status = [HCI_EVENT_COMMAND_STATUS, 4, 0x01, 1, 0x75, 0x20];
        assert_eq!(iso_link_quality(&status).map(|r| r.0), Some(1));
        // Another command's Command Complete
        let other = [HCI_EVENT_COMMAND_COMPLETE, 4, 1, 0x05, 0x14, 0x00];
        assert!(iso_link_quality(&other).is_none());
    }

    fn at(s: &mut IsoSender, out: &Fake, ms: u32) {
        out.now.set(ms);
        s.on_timer(out);
    }

    #[test]
    fn big_rounds_end_with_the_last_bis() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        let q = queue(2);
        s.start_big(&out, 0, &[0x10, 0x11], q.clone(), 10_000, 2);
        assert_eq!(out.take(), ["queue 2", "request BIG 0"]);
        // Another BIG's events do not count
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x10));
        assert!(out.take().is_empty());
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert_eq!(out.take(), ["send 10 #0 ee"]);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 1, 0x11));
        assert_eq!(out.take(), ["send 11 #0 ee", "request BIG 0"]);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        s.on_bis_can_send_now(&out, &bis_can_send(0, 1, 0x11));
        assert_eq!(out.take(), ["send 10 #1 ee", "send 11 #1 ee", "request BIG 0"]);
        s.stop(&out);
        assert_eq!(stats.lock().unwrap().sdus_sent, 4);
    }

    #[test]
    fn a_refused_bis_send_goes_again_in_the_same_round() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        s.start_big(&out, 0, &[0x10, 0x11], queue(2), 10_000, 2);
        assert_eq!(out.take(), ["queue 2", "request BIG 0"]);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        // BTstack's packet buffer is still taken for the second BIS
        out.busy.set(1);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 1, 0x11));
        assert_eq!(out.take(), ["send 10 #0 ee", "busy 11 #0", "timer 1"]);
        // Free again: the same SDU with the same number, then the round ends
        s.on_hci_event(&out, &PACKET_SENT);
        assert_eq!(out.take(), ["send 11 #0 ee", "request BIG 0"]);
        // The retry's timer fires late: no extra request
        at(&mut s, &out, 1);
        assert!(out.take().is_empty());
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        s.on_bis_can_send_now(&out, &bis_can_send(0, 1, 0x11));
        assert_eq!(out.take(), ["send 10 #1 ee", "send 11 #1 ee", "request BIG 0"]);
        s.stop(&out);
        let st = *stats.lock().unwrap();
        assert_eq!((st.sets_sent, st.sdus_sent, st.send_errors), (2, 4, 0));
    }

    #[test]
    fn a_refused_send_on_the_second_big_keeps_both_bigs_on_one_set() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        let q = queue(2);
        s.start_bigs(&out, &[(0, vec![0x10]), (1, vec![0x20])], q.clone(), 10_000, 2);
        out.take();
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        out.busy.set(2);
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        // Still taken when the timer fires, free on the packet sent
        at(&mut s, &out, 1);
        assert_eq!(out.take(), ["send 10 #0 ee", "busy 20 #0", "timer 1", "busy 20 #0", "timer 1"]);
        s.on_hci_event(&out, &PACKET_SENT);
        assert_eq!(out.take(), ["send 20 #0 ee", "request BIG 0", "request BIG 1"]);
        // The next round: both BIGs carry the next set with the next number
        for tag in 1..=5 {
            q.lock().unwrap().push(set(tag));
        }
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert_eq!(out.take(), ["send 20 #1 1", "send 10 #1 1", "request BIG 0", "request BIG 1"]);
        s.stop(&out);
        let st = *stats.lock().unwrap();
        assert_eq!((st.sdus_sent, st.send_errors), (4, 0));
        assert_eq!(s.busy, 2);
    }

    #[test]
    fn rounds_over_two_bigs_end_once_both_sent() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        let q: SharedSduQueue = Arc::new(Mutex::new(SduQueue::new()));
        q.lock().unwrap().configure(2, vec![vec![0xEE; 4], vec![0xEE; 4]]);
        // Left in BIG 0, right in BIG 1: each its BIS 0
        s.start_bigs(&out, &[(0, vec![0x10]), (1, vec![0x20])], q.clone(), 10_000, 2);
        assert_eq!(out.take(), ["queue 2", "request BIG 0", "request BIG 1"]);
        // An index beyond a BIG's own BIS is ignored
        s.on_bis_can_send_now(&out, &bis_can_send(0, 1, 0));
        assert!(out.take().is_empty());
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        assert_eq!(out.take(), ["send 20 #0 ee"]);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert_eq!(out.take(), ["send 10 #0 ee", "request BIG 0", "request BIG 1"]);
        // The next round, the BIGs in the other order: same set for both
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        assert_eq!(out.take(), ["send 10 #1 ee", "send 20 #1 ee", "request BIG 0", "request BIG 1"]);
        s.stop(&out);
        assert_eq!(stats.lock().unwrap().sets_sent, 2);
        assert_eq!(stats.lock().unwrap().sdus_sent, 4);
    }

    /// Two BIGs of one BIS each, the first round sent on both
    fn two_bigs_one_round_in(out: &Fake, q: SharedSduQueue) -> IsoSender {
        let mut s = IsoSender::new(Arc::new(Mutex::new(LeStreamStats::default())));
        s.start_bigs(out, &[(0, vec![0x10]), (1, vec![0x20])], q, 10_000, 2);
        s.on_bis_can_send_now(out, &bis_can_send(0, 0, 0x10));
        s.on_bis_can_send_now(out, &bis_can_send(1, 0, 0x20));
        out.take();
        s
    }

    #[test]
    fn a_stop_mid_round_finishes_the_round_on_every_bis() {
        let out = Fake::default();
        let mut s = two_bigs_one_round_in(&out, queue(2));
        // The next round: BIG 0 got its SDU, BIG 1 has no room yet
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert_eq!(out.take(), ["send 10 #1 ee"]);
        assert!(s.finish_round(&out));
        assert_eq!(out.take(), ["timer 20"]);
        // Asked again (a second stop): still waiting, no second timer
        assert!(s.finish_round(&out));
        assert!(out.take().is_empty());
        // BIG 0 has room again first: no further round
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert!(out.take().is_empty());
        assert!(!s.take_round_finished());
        // BIG 1 gets its SDU of the round: both end on #1, no further request
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        assert_eq!(out.take(), ["send 20 #1 ee"]);
        assert!(s.take_round_finished());
        assert!(!s.take_round_finished());
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        at(&mut s, &out, 20);
        assert!(out.take().is_empty());
        s.stop(&out);
        assert_eq!(out.take(), ["timer stop"]);
    }

    #[test]
    fn a_stop_between_rounds_stops_at_once() {
        let out = Fake::default();
        let mut s = two_bigs_one_round_in(&out, queue(2));
        assert!(!s.finish_round(&out));
        assert!(out.take().is_empty());
        assert!(!s.take_round_finished());
        // Not sending
        s.stop(&out);
        assert!(!s.finish_round(&out));
    }

    #[test]
    fn a_stop_waits_for_a_refused_bis_send() {
        let out = Fake::default();
        let mut s = two_bigs_one_round_in(&out, queue(2));
        // BIG 0 refused while BTstack's packet buffer is taken, BIG 1 no
        // room yet
        out.busy.set(1);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert_eq!(out.take(), ["busy 10 #1", "timer 1"]);
        // The retry's 1 ms timer runs: no timer of its own
        assert!(s.finish_round(&out));
        assert!(out.take().is_empty());
        s.on_hci_event(&out, &PACKET_SENT);
        assert_eq!(out.take(), ["send 10 #1 ee"]);
        // The retry's timer: the rest of the wait
        at(&mut s, &out, 1);
        assert_eq!(out.take(), ["timer 19"]);
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        assert_eq!(out.take(), ["send 20 #1 ee"]);
        assert!(s.take_round_finished());
    }

    #[test]
    fn a_stop_does_not_wait_on_a_controller_without_room() {
        let out = Fake::default();
        let mut s = two_bigs_one_round_in(&out, queue(2));
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        out.take();
        assert!(s.finish_round(&out));
        assert_eq!(out.take(), ["timer 20"]);
        // A timer that fires early waits the rest
        at(&mut s, &out, 5);
        assert_eq!(out.take(), ["timer 15"]);
        assert!(!s.take_round_finished());
        at(&mut s, &out, 20);
        assert!(out.take().is_empty());
        assert!(s.take_round_finished());
        // Room after that: nothing more
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        assert!(out.take().is_empty());
    }

    #[test]
    fn a_stop_does_not_wait_on_a_send_refused_to_the_end() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::new(Mutex::new(LeStreamStats::default())));
        s.start_big(&out, 0, &[0x10, 0x11], queue(2), 10_000, 2);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        out.busy.set(u32::MAX);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 1, 0x11));
        assert!(s.finish_round(&out));
        out.take();
        for ms in 1..=20 {
            assert!(!s.take_round_finished());
            at(&mut s, &out, ms);
        }
        assert!(s.take_round_finished());
        assert_eq!(out.sends(), Vec::<String>::new());
    }

    #[test]
    fn a_start_after_a_stop_mid_round_begins_afresh() {
        let out = Fake::default();
        let q = queue(2);
        let mut s = two_bigs_one_round_in(&out, q.clone());
        out.busy.set(1);
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x10));
        assert!(s.finish_round(&out));
        // The time runs out with BIS 0x10 still to send again
        out.busy.set(u32::MAX);
        at(&mut s, &out, 20);
        assert!(s.take_round_finished());
        s.stop(&out);
        out.busy.set(0);
        out.take();
        // Late events of the old BIGs do nothing
        s.on_hci_event(&out, &PACKET_SENT);
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x20));
        at(&mut s, &out, 21);
        assert!(out.take().is_empty());
        // Started again (quickly): numbers from 0, a full first round, no
        // leftover retry
        s.start_bigs(&out, &[(0, vec![0x30]), (1, vec![0x31])], q.clone(), 10_000, 2);
        assert_eq!(out.take(), ["queue 2", "request BIG 0", "request BIG 1"]);
        s.on_hci_event(&out, &PACKET_SENT);
        at(&mut s, &out, 22);
        assert!(out.take().is_empty());
        s.on_bis_can_send_now(&out, &bis_can_send(1, 0, 0x31));
        s.on_bis_can_send_now(&out, &bis_can_send(0, 0, 0x30));
        assert_eq!(out.take(), ["send 31 #0 ee", "send 30 #0 ee", "request BIG 0", "request BIG 1"]);
        assert!(!s.take_round_finished());
    }

    #[test]
    fn cis_paced_by_the_sdu_interval_with_a_lead() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        let q = queue(2);
        s.start(&out, &[0x60, 0x61], q.clone(), 10_000, 8, 100);
        // Two sets at once (the lead); BTstack's buffer is taken after
        // every packet in real life, not in this fake
        assert_eq!(
            out.take(),
            ["queue 8", "request 60", "send 60 #0 ee", "send 61 #0 ee", "send 60 #1 ee", "send 61 #1 ee", "timer 10"]
        );
        // Nothing more before the next interval
        at(&mut s, &out, 5);
        assert_eq!(out.take(), ["timer 5"]);
        for tag in 1..=5 {
            q.lock().unwrap().push(set(tag));
        }
        at(&mut s, &out, 10);
        assert_eq!(out.take(), ["send 61 #2 1", "send 60 #2 1", "timer 10"]);
        // A timer 25 ms late: the intervals it missed go out at once
        at(&mut s, &out, 45);
        assert_eq!(
            out.sends(),
            ["send 60 #3 2", "send 61 #3 2", "send 60 #4 3", "send 61 #4 3", "send 60 #5 4", "send 61 #5 4"]
        );
        s.stop(&out);
        let st = *stats.lock().unwrap();
        assert_eq!((st.sets_sent, st.sdus_sent, st.silence_sets, st.sets_encoded, st.late_sdus), (6, 12, 2, 5, 0));
    }

    /// Two CIS sending each SDU at once; the second's SDUs complete one
    /// interval later than the first's (its stream a frame behind). The
    /// sender, the fake, the second CIS's sequence numbers.
    fn run_skewed(until_ms: u32) -> (IsoSender, Fake, Vec<u16>) {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 8, 100);
        out.take();
        let mut right = Vec::new();
        let mut t = 10;
        while t <= until_ms {
            at(&mut s, &out, t);
            for l in out.sends() {
                if let Some(seq) = l.strip_prefix("send 61 #") {
                    right.push(seq.split(' ').next().unwrap().parse().unwrap());
                }
            }
            // One SDU leaves each controller queue an interval; the second
            // CIS started an interval later (it holds one more SDU)
            s.on_hci_event(&out, &completed(0x60, 1));
            if t > 10 {
                s.on_hci_event(&out, &completed(0x61, 1));
            }
            t += 10;
        }
        (s, out, right)
    }

    /// LE CIS Established of `handle` with its sync delays (us)
    fn established(handle: u8, cig_sync_delay: u32, cis_sync_delay: u32) -> Vec<u8> {
        let mut ev = vec![0x3E, 29, 0x19, 0x00, handle, 0x00];
        ev.extend_from_slice(&cig_sync_delay.to_le_bytes()[..3]);
        ev.extend_from_slice(&cis_sync_delay.to_le_bytes()[..3]);
        ev.extend_from_slice(&[0x10, 0x27, 0x00, 0x10, 0x27, 0x00]); // 10 ms both ways
        // BN 0: the queue depth stays the one given to start
        ev.extend_from_slice(&[2, 2, 2, 0, 0, 1, 1, 155, 0, 0, 0, 8, 0]);
        ev
    }

    /// 10 s of two CIS (0x60, 0x61) on a controller with a CIG event every
    /// 10 ms, from when the host sends: the events of each CIS begin
    /// `place_us` into it, and each event takes the oldest SDU the
    /// controller holds for its CIS. A CIS `behind` by n frames had its
    /// first n events without an SDU, so it holds n more from then on.
    /// `together`: the controller reports the completions of both CIS at
    /// the end of the CIG event instead of at each CIS's own events. The
    /// sender and the SDUs left out of each CIS.
    fn run_placed(place_us: [u32; 2], behind: [u32; 2], together: bool) -> (IsoSender, [usize; 2]) {
        const HANDLES: [u8; 2] = [0x60, 0x61];
        let cig_sync_delay = 10_000;
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        for (h, place) in HANDLES.iter().zip(place_us) {
            s.on_hci_event(&out, &established(*h, cig_sync_delay, cig_sync_delay - place));
        }
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 8, 100);
        out.take();
        let mut held = [0u32; 2];
        let mut last: [Option<u16>; 2] = [None; 2];
        let mut left_out = [0usize; 2];
        for t in 10..=10_000u32 {
            if t.is_multiple_of(10) {
                at(&mut s, &out, t);
                for l in out.sends() {
                    for (i, h) in HANDLES.iter().enumerate() {
                        let Some(rest) = l.strip_prefix(&format!("send {h:x} #")) else { continue };
                        let seq: u16 = rest.split(' ').next().unwrap().parse().unwrap();
                        // Sequence numbers skipped are SDUs left out
                        left_out[i] += last[i].map_or(0, |n| usize::from(seq - n - 1));
                        last[i] = Some(seq);
                        held[i] += 1;
                    }
                }
            }
            for i in 0..2 {
                let event_ms = if together { 9 } else { place_us[i] / 1000 };
                let first = 10 + 10 * behind[i] + event_ms;
                if t >= first && (t - event_ms).is_multiple_of(10) && held[i] > 0 {
                    held[i] -= 1;
                    out.now.set(t);
                    s.on_hci_event(&out, &completed(u16::from(HANDLES[i]), 1));
                }
            }
        }
        (s, left_out)
    }

    #[test]
    fn a_standing_queue_is_trimmed_on_every_cis_alike() {
        // The controller began 6 frames late on both CIS: the queue stays
        // full (8) and with the one waiting at least 8 SDUs stand at every
        // completion, the stream needs 4 (lead 2, BN 1, one more)
        let (s, left_out) = run_placed([0, 0], [6, 6], false);
        assert_eq!(s.trims, 1);
        assert_eq!(left_out, [4, 4]);
        assert_eq!(s.realigns, 0);
    }

    #[test]
    fn a_trim_also_takes_the_sdus_waiting_for_room() {
        // 9 frames late: the controller queue (8) is full and SDUs wait for
        // room behind it. Trimming only what comes next would leave those
        // in the way (the delay of beta.12 stayed 120 ms after a trim)
        let (s, left_out) = run_placed([0, 0], [9, 9], false);
        assert!(s.trims >= 1, "{}", s.trims);
        assert_eq!(left_out[0], left_out[1]);
        for c in &s.cis {
            let ahead = c.in_flight.len() + c.pending.len();
            assert!(ahead <= 4 + TRIM_MARGIN, "{ahead} SDUs ahead of the next one");
        }
    }

    #[test]
    fn trimming_across_sequence_wrap_keeps_an_sdu_already_sent_elsewhere() {
        let mut s = started_iso_sender();
        for cis in &mut s.cis {
            cis.pending.clear();
        }
        s.sent_through = Some(u16::MAX);
        s.produced = 65_543;
        let lockstep = s.lockstep();
        let max = s.pending_max;
        for seq in 0..=6 {
            s.cis[0].give(seq, &[0xEE], 1000, 0, max, lockstep);
        }
        s.cis[1].give(u16::MAX, &[0xEE], 1000, 0, max, lockstep);
        for seq in 0..=6 {
            s.cis[1].give(seq, &[0xEE], 1000, 0, max, lockstep);
        }
        let keep = s.backlog_keep();
        for cis in &mut s.cis {
            cis.low = Some(keep + 3);
        }
        s.trim_settle = 0;
        s.trim_windows = TRIM_CONFIRM - 1;
        s.check_backlog();
        let pending: Vec<Vec<u16>> = s.cis.iter().map(|cis| cis.pending.iter().map(|p| p.seq).collect()).collect();
        assert_eq!(pending, [vec![3, 4, 5, 6], vec![u16::MAX, 3, 4, 5, 6]]);
    }

    #[test]
    fn a_short_queue_is_not_trimmed() {
        let (s, left_out) = run_placed([0, 0], [1, 1], false);
        assert_eq!((s.trims, left_out), (0, [0, 0]));
    }

    #[test]
    fn backlog_trim_keeps_what_the_stream_needs() {
        assert_eq!(backlog_trim(6, 4), 0);
        assert_eq!(backlog_trim(7, 4), 3);
        assert_eq!(backlog_trim(11, 4), 7);
        // BN 3 (a 30 ms ISO interval of 10 ms SDUs): 6 needed
        assert_eq!(backlog_trim(8, 6), 0);
        assert_eq!(backlog_trim(10, 6), 4);
    }

    fn backlog_test_window(s: &mut IsoSender, now: &mut u32, saturated: bool) {
        let timestamp = *now;
        let first_seq = timestamp as u16;
        let low = if saturated { usize::from(s.depth - 1) } else { s.backlog_keep() };
        for (cis, seq) in s.cis.iter_mut().zip([first_seq.wrapping_add(1), first_seq]) {
            cis.in_flight.clear();
            cis.in_flight.push_back((timestamp.wrapping_sub(1), seq));
            cis.on_completed(1, timestamp);
            cis.low = Some(low);
        }
        s.check_backlog();
        if let Some(through) = s.trim_through.take() {
            s.produced = u64::from(through.wrapping_add(1));
        }
        *now = (*now).wrapping_add(10);
    }

    fn backlog_trim_once(s: &mut IsoSender, now: &mut u32) {
        let before = s.trims;
        for _ in 0..=TRIM_CONFIRM {
            backlog_test_window(s, now, true);
            if s.trims > before {
                break;
            }
        }
        assert_eq!(s.trims, before + 1);
    }

    #[test]
    fn backlog_trim_burst_rearms_after_drain_and_loss_gated_saturation() {
        let mut s = started_iso_sender();
        s.trim_settle = 0;
        let mut now = 10;

        for _ in 0..TRIM_MAX {
            backlog_trim_once(&mut s, &mut now);
        }
        assert_eq!((s.trims, s.trim_burst), (TRIM_MAX, TRIM_MAX));

        s.cis[0].late += RESYNC_MIN_LOSS;
        let before = s.trims;
        backlog_test_window(&mut s, &mut now, true);
        assert_eq!(s.trims, before, "the loss window must not spend another trim");
        for windows in 1..SATURATED_WINDOWS {
            backlog_test_window(&mut s, &mut now, true);
            assert_eq!(s.trims, before, "only {windows} clean saturated windows seen");
        }
        backlog_test_window(&mut s, &mut now, true);
        assert_eq!((s.trims, s.trim_burst), (before + 1, 1));

        for _ in 0..TRIM_MAX - 1 {
            backlog_trim_once(&mut s, &mut now);
        }
        assert_eq!((s.trims, s.trim_burst), (TRIM_MAX * 2, TRIM_MAX));
        for _ in 0..SATURATED_WINDOWS + 1 {
            backlog_test_window(&mut s, &mut now, true);
        }
        assert_eq!(s.trims, TRIM_MAX * 2, "no further loss means no repeated trims");

        for _ in 0..=TRIM_CONFIRM {
            backlog_test_window(&mut s, &mut now, false);
        }
        assert_eq!(s.trim_burst, 0, "a drained backlog starts a new trim burst");
        for _ in 0..TRIM_MAX {
            backlog_trim_once(&mut s, &mut now);
        }
        assert_eq!((s.trims, s.trim_burst), (TRIM_MAX * 3, TRIM_MAX));
    }

    #[test]
    fn a_cis_a_frame_behind_is_brought_in_line_once() {
        let (s, _, right) = run_skewed(10_000);
        // A window left out, three behind: one SDU of the second CIS left
        // out (its numbers skip one), then they are in line and stay so
        assert_eq!(s.realigns, 1);
        let gaps: Vec<u16> = right.windows(2).filter(|w| w[1] != w[0] + 1).map(|w| w[1]).collect();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        let correction = if super::super::bap::fast_realign() { 190..=210 } else { 790..=810 };
        assert!(correction.contains(&gaps[0]), "{gaps:?}");
    }

    #[test]
    fn cis_are_compared_from_their_places_in_the_cig_event() {
        // As measured with a WF-1000XM6: the second CIS's events begin
        // 3.1 ms after the first one's. In line: it completes 3 ms later
        let place = [0, 3147];
        let (s, left_out) = run_placed(place, [0, 0], false);
        assert_eq!((s.realigns, left_out), (0, [0, 0]));
        // The CIS that comes first a frame behind completes only 7 ms after
        // the other one, under 80 % of a frame, and is a frame from its
        // place all the same
        let (s, left_out) = run_placed(place, [1, 0], false);
        assert_eq!((s.realigns, left_out), (1, [1, 0]));
        // The one that comes later a frame behind: 13 ms after
        let (s, left_out) = run_placed(place, [0, 1], false);
        assert_eq!((s.realigns, left_out), (1, [0, 1]));
        // A place of most of a frame is not a frame behind
        let (s, left_out) = run_placed([0, 9000], [0, 0], false);
        assert_eq!((s.realigns, left_out), (0, [0, 0]));
    }

    #[test]
    fn a_cis_two_frames_behind_gets_two_sdus_left_out_at_once() {
        let (s, left_out) = run_placed([0, 3147], [2, 0], false);
        assert_eq!((s.realigns, left_out), (1, [2, 0]));
    }

    #[test]
    fn completions_reported_together_are_not_taken_from_their_places() {
        // Both CIS complete at the end of the CIG event, whatever their
        // places: no gap, so nothing is behind, even with places most of a
        // frame apart
        let (s, left_out) = run_placed([0, 9000], [0, 0], true);
        assert_eq!((s.realigns, left_out), (0, [0, 0]));
        let (s, left_out) = run_placed([0, 3147], [0, 0], true);
        assert_eq!((s.realigns, left_out), (0, [0, 0]));
    }

    #[test]
    fn retransmissions_do_not_count_as_a_frame_behind() {
        // The second CIS's SDUs often need the next event (FT 2): its
        // median completion moves an interval later, its first tries not
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 8, 100);
        out.take();
        let mut held = 0u16;
        for i in 1..=1500u32 {
            at(&mut s, &out, i * 10);
            s.on_hci_event(&out, &completed(0x60, 1));
            // 6 of 10 SDUs through a retry an interval later
            let retried = i % 10 < 6;
            let n = held + u16::from(!retried);
            if n > 0 {
                s.on_hci_event(&out, &completed(0x61, n));
            }
            held = u16::from(retried);
        }
        assert_eq!(s.realigns, 0);
    }

    #[test]
    fn recurring_skew_is_corrected_without_an_encoder_underrun() {
        for frame_us in [7_500, 10_000] {
            let out = Fake::default();
            let mut s = IsoSender::new(Arc::default());
            s.start(&out, &[0x60, 0x61], queue(2), frame_us, 8, 100);
            let window = |s: &mut IsoSender, delays: [u32; 2]| {
                for (cis, delay) in s.cis.iter_mut().zip(delays) {
                    cis.align_ms.resize(ALIGN_MIN_SAMPLES, delay);
                }
                s.check_alignment();
            };
            window(&mut s, [10, 10]);
            for n in 1..=6 {
                let late = n % 2;
                let mut delays = [10, 10];
                delays[late] += frame_us.div_ceil(1000);
                for _ in 0..ALIGN_CONFIRM {
                    window(&mut s, delays);
                }
                assert_eq!(s.realigns, n as u32);
                assert_eq!(s.cis[late].skip, 1);
                assert_eq!(s.cis[1 - late].skip, 0);
                s.cis[late].skip = 0;
                // A single dip just below the trigger isn't a recovery.
                let mut jitter = delays;
                jitter[late] = 10 + frame_us * ALIGN_THRESHOLD_PCT / 100_000 - 1;
                window(&mut s, jitter);
                for _ in 0..ALIGN_CONFIRM {
                    window(&mut s, delays);
                }
                assert_eq!(s.realigns, n as u32);
                for _ in 0..ALIGN_CONFIRM {
                    window(&mut s, [10, 10]);
                }
            }
        }
    }

    fn started_iso_sender() -> IsoSender {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 8, 100);
        s
    }

    fn fill_align_samples(s: &mut IsoSender, delays: [u32; 2], count: usize) {
        for (cis, delay) in s.cis.iter_mut().zip(delays) {
            cis.align_ms.resize(count, delay);
        }
    }

    #[test]
    fn fast_alignment_uses_short_windows_and_keeps_backlog_checks_on_their_own_cadence() {
        let mut s = started_iso_sender();
        s.check_windows(0, true);
        for (now, confirmations) in [(499, 0), (500, 0), (1000, 1), (1500, 2)] {
            if now != 500 {
                fill_align_samples(&mut s, [10, 20], FAST_ALIGN_MIN_SAMPLES);
            }
            s.check_windows(now, true);
            let expected = (confirmations > 0).then_some((0x61, confirmations));
            assert_eq!(s.align_suspect, expected);
            if now == 500 {
                assert_eq!(s.align_settle, 0);
            }
        }
        assert_eq!((s.last_align_ms, s.last_trim_ms), (1500, 0));
        fill_align_samples(&mut s, [10, 20], FAST_ALIGN_MIN_SAMPLES);
        s.check_windows(2000, true);
        assert_eq!((s.realigns, s.cis[1].skip, s.last_trim_ms), (1, 1, 2000));
    }

    #[test]
    fn switching_alignment_mode_clears_partial_confirmation_and_samples() {
        let mut s = started_iso_sender();
        s.check_windows(0, true);
        fill_align_samples(&mut s, [10, 20], FAST_ALIGN_MIN_SAMPLES);
        s.check_windows(500, true);
        fill_align_samples(&mut s, [10, 20], FAST_ALIGN_MIN_SAMPLES);
        s.check_windows(1000, true);
        assert_eq!(s.align_suspect, Some((0x61, 1)));
        s.cis[0].align_ms.push(11);
        s.cis[1].align_ms.push(21);
        s.check_windows(1100, false);
        assert_eq!((s.last_align_ms, s.align_suspect), (1100, None));
        assert!(s.cis.iter().all(|cis| cis.align_ms.is_empty()));

        fill_align_samples(&mut s, [10, 20], ALIGN_MIN_SAMPLES - 1);
        s.check_windows(3099, false);
        assert_eq!(s.last_align_ms, 1100);
        s.check_windows(3100, false);
        assert_eq!((s.last_align_ms, s.align_suspect), (3100, None));
        for (now, confirmations) in [(5100, 1), (7100, 2), (9100, 3)] {
            fill_align_samples(&mut s, [10, 20], ALIGN_MIN_SAMPLES);
            s.check_windows(now, false);
            if confirmations < 3 {
                assert_eq!(s.align_suspect, Some((0x61, confirmations)));
                assert_eq!(s.realigns, 0);
            }
        }
        assert_eq!((s.realigns, s.cis[1].skip), (1, 1));
    }

    #[test]
    fn a_late_sdu_clears_alignment_confirmation() {
        let mut s = started_iso_sender();
        let window = |s: &mut IsoSender, delays| {
            fill_align_samples(s, delays, ALIGN_MIN_SAMPLES);
            s.check_alignment();
        };
        window(&mut s, [10, 10]);
        window(&mut s, [10, 10]);
        for confirmations in 1..=2 {
            window(&mut s, [10, 20]);
            assert_eq!(s.align_suspect, Some((0x61, confirmations)));
        }
        s.cis[1].late += 1;
        window(&mut s, [10, 20]);
        assert_eq!(s.align_suspect, None);
        for confirmations in 1..=2 {
            window(&mut s, [10, 20]);
            assert_eq!(s.align_suspect, Some((0x61, confirmations)));
            assert_eq!(s.realigns, 0);
        }
        window(&mut s, [10, 20]);
        assert_eq!((s.realigns, s.cis[1].skip), (1, 1));
    }

    #[test]
    fn fast_alignment_ignores_a_p10_skew_without_median_skew() {
        let mut s = started_iso_sender();
        s.check_windows(0, true);
        s.align_settle = 0;
        for _ in 0..ALIGN_CONFIRM {
            fill_align_samples(&mut s, [20, 20], FAST_ALIGN_MIN_SAMPLES);
            s.cis[1].align_ms[..3].fill(10);
            s.check_alignment();
        }
        assert_eq!((s.realigns, s.cis[0].skip, s.cis[1].skip), (0, 0, 0));
    }

    #[test]
    fn fast_alignment_uses_the_minimum_confirmed_skew() {
        let mut s = started_iso_sender();
        s.check_windows(0, true);
        s.align_settle = 0;
        for delays in [[20, 10], [20, 10], [50, 10]] {
            fill_align_samples(&mut s, delays, FAST_ALIGN_MIN_SAMPLES);
            s.check_alignment();
        }
        assert_eq!((s.realigns, s.cis[0].skip, s.cis[1].skip), (1, 1, 0));
    }

    #[test]
    fn alignment_tracks_a_larger_skew_once_in_fast_and_normal_modes() {
        for fast in [true, false] {
            let mut s = started_iso_sender();
            s.check_windows(0, fast);
            s.align_settle = 0;
            let samples = if fast { FAST_ALIGN_MIN_SAMPLES } else { ALIGN_MIN_SAMPLES };
            let window = |s: &mut IsoSender, delays| {
                fill_align_samples(s, delays, samples);
                s.check_alignment();
            };
            // Relative skew: 10, 10, then 33 ms; confirm the minimum.
            for late_ms in [20, 20, 43] {
                window(&mut s, [10, late_ms]);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (1, 1));

            s.cis[1].skip = 0;
            // The same CIS is now 28 ms behind, so the next correction is 3 frames.
            for _ in 0..ALIGN_CONFIRM {
                window(&mut s, [10, 38]);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (3, 2));
            for _ in 0..9 {
                s.cis[1].skip = 0;
                window(&mut s, [10, 38]);
                assert_eq!(s.cis[1].skip, 0);
            }
            assert_eq!(s.realigns, 2);
        }
    }

    #[test]
    fn alignment_reenables_only_after_three_consecutive_in_line_windows() {
        for fast in [true, false] {
            let mut s = started_iso_sender();
            s.check_windows(0, fast);
            s.align_settle = 0;
            let samples = if fast { FAST_ALIGN_MIN_SAMPLES } else { ALIGN_MIN_SAMPLES };
            let skewed = |s: &mut IsoSender| {
                fill_align_samples(s, [10, 20], samples);
                s.check_alignment();
            };
            let in_line = |s: &mut IsoSender| {
                fill_align_samples(s, [10, 10], samples);
                s.check_alignment();
            };
            for _ in 0..ALIGN_CONFIRM {
                skewed(&mut s);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (1, 1));
            for _ in 0..9 {
                s.cis[1].skip = 0;
                skewed(&mut s);
                assert_eq!(s.cis[1].skip, 0);
            }
            s.cis[1].skip = 0;
            for count in 1..=2 {
                in_line(&mut s);
                assert!(!s.align_armed);
                assert_eq!(s.align_in_line, count);
            }
            for _ in 0..ALIGN_CONFIRM {
                skewed(&mut s);
                assert_eq!(s.cis[1].skip, 0);
                assert_eq!(s.realigns, 1);
            }
            for count in 1..=ALIGN_CONFIRM {
                in_line(&mut s);
                assert_eq!(s.align_armed, count == ALIGN_CONFIRM);
            }
            for _ in 0..ALIGN_CONFIRM {
                skewed(&mut s);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (1, 2));
        }
    }

    #[test]
    fn a_loss_window_interrupts_alignment_reenable_confirmation() {
        for fast in [true, false] {
            let mut s = started_iso_sender();
            s.check_windows(0, fast);
            s.align_settle = 0;
            let samples = if fast { FAST_ALIGN_MIN_SAMPLES } else { ALIGN_MIN_SAMPLES };
            let window = |s: &mut IsoSender, delays| {
                fill_align_samples(s, delays, samples);
                s.check_alignment();
            };
            for _ in 0..ALIGN_CONFIRM {
                window(&mut s, [10, 20]);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (1, 1));
            s.cis[1].skip = 0;

            for _ in 0..2 {
                window(&mut s, [10, 10]);
            }
            assert_eq!((s.align_in_line, s.align_armed), (2, false));
            s.cis[1].late += 1;
            window(&mut s, [10, 10]);
            assert_eq!((s.align_in_line, s.align_armed), (0, false));
            for count in 1..=2 {
                window(&mut s, [10, 10]);
                assert_eq!(s.align_in_line, count);
                assert!(!s.align_armed);
            }
            window(&mut s, [10, 10]);
            assert!(s.align_armed);
            for _ in 0..ALIGN_CONFIRM {
                window(&mut s, [10, 20]);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (1, 2));
        }
    }

    #[test]
    fn alignment_follow_up_requires_three_good_windows_and_both_percentiles() {
        for fast in [true, false] {
            let mut s = started_iso_sender();
            s.check_windows(0, fast);
            s.align_settle = 0;
            let samples = if fast { FAST_ALIGN_MIN_SAMPLES } else { ALIGN_MIN_SAMPLES };
            let window = |s: &mut IsoSender, p10: [u32; 2], p50: [u32; 2]| {
                fill_align_samples(s, p50, samples);
                let lows = samples * ALIGN_PERCENTILE / 100 + 1;
                for (cis, low) in s.cis.iter_mut().zip(p10) {
                    cis.align_ms[..lows].fill(low);
                }
                s.check_alignment();
            };

            for _ in 0..ALIGN_CONFIRM {
                window(&mut s, [10, 20], [30, 40]);
            }
            assert_eq!((s.cis[1].skip, s.realigns), (1, 1));
            s.cis[1].skip = 0;

            // The p10 skew is 28 ms, but the medians differ by only 10 ms.
            window(&mut s, [10, 38], [30, 40]);
            assert_eq!((s.cis[1].skip, s.align_suspect), (0, None));
            for confirmations in 1..=2 {
                window(&mut s, [10, 38], [30, 50]);
                assert_eq!(s.align_suspect, Some((0x61, confirmations)));
            }
            window(&mut s, [10, 38], [30, 40]);
            assert_eq!(s.align_suspect, None);

            for confirmations in 1..=2 {
                window(&mut s, [10, 38], [30, 50]);
                assert_eq!(s.align_suspect, Some((0x61, confirmations)));
                assert_eq!(s.realigns, 1);
            }
            window(&mut s, [10, 38], [30, 50]);
            assert_eq!((s.cis[1].skip, s.realigns), (2, 2));
        }
    }

    #[test]
    fn fast_alignment_finishes_a_capped_correction_from_the_residual_skew() {
        let mut s = started_iso_sender();
        s.check_windows(0, true);
        s.align_settle = 0;
        for _ in 0..ALIGN_CONFIRM {
            fill_align_samples(&mut s, [50, 10], FAST_ALIGN_MIN_SAMPLES);
            s.check_alignment();
        }
        assert_eq!(s.cis[0].skip, 3);
        s.cis[0].skip = 0;
        for _ in 0..ALIGN_CONFIRM {
            fill_align_samples(&mut s, [20, 10], FAST_ALIGN_MIN_SAMPLES);
            s.check_alignment();
        }
        assert_eq!(s.cis[0].skip, 1);
    }

    #[test]
    fn fast_alignment_reports_resync_after_three_clean_multiframe_lag_windows() {
        let mut s = started_iso_sender();
        s.check_windows(0, true);
        s.align_settle = 0;
        s.cis[0].late = 56;
        s.cis[1].late = 49;

        fill_align_samples(&mut s, [10, 48], FAST_ALIGN_MIN_SAMPLES);
        s.check_alignment();
        assert!(!s.stats().cis_resync_needed);
        for _ in 0..ALIGN_CONFIRM {
            fill_align_samples(&mut s, [10, 48], FAST_ALIGN_MIN_SAMPLES);
            s.check_alignment();
        }
        assert_eq!((s.realigns, s.cis[1].skip), (1, 3));
        s.cis[1].skip = 0;

        for window in 1..=ALIGN_CONFIRM {
            fill_align_samples(&mut s, [10, 40], FAST_ALIGN_MIN_SAMPLES);
            s.check_alignment();
            assert_eq!(s.stats().cis_resync_needed, window == ALIGN_CONFIRM);
            assert_eq!(s.cis[1].skip, 0);
        }

        let mut one_frame = started_iso_sender();
        one_frame.check_windows(0, true);
        one_frame.align_settle = 0;
        for _ in 0..ALIGN_CONFIRM {
            fill_align_samples(&mut one_frame, [10, 20], FAST_ALIGN_MIN_SAMPLES);
            one_frame.check_alignment();
        }
        assert_eq!(one_frame.cis[1].skip, 1);
        one_frame.cis[1].skip = 0;
        for _ in 0..ALIGN_CONFIRM {
            fill_align_samples(&mut one_frame, [10, 20], FAST_ALIGN_MIN_SAMPLES);
            one_frame.check_alignment();
            assert!(!one_frame.stats().cis_resync_needed);
            assert_eq!(one_frame.cis[1].skip, 0);
        }
    }

    #[test]
    fn a_sender_held_up_past_its_lead_checks_the_alignment_again() {
        // Issue #841: realigned once, then the run loop is held up
        let (mut s, out, _) = run_skewed(10_000);
        assert_eq!(s.realigns, 1);
        s.align_armed = false;
        // A timer a few ms late: the lead covers it
        at(&mut s, &out, 10_015);
        assert!(!s.align_armed);
        // Two intervals late: an interval went by without its SDU
        at(&mut s, &out, 10_040);
        assert!(s.align_armed && s.align_settle == 1);
    }

    #[test]
    fn cis_in_line_are_left_alone() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 8, 100);
        out.take();
        for i in 1..=1000u32 {
            at(&mut s, &out, i * 10);
            s.on_hci_event(&out, &completed(0x60, 1));
            s.on_hci_event(&out, &completed(0x61, 1));
        }
        assert_eq!(s.realigns, 0);
        assert_eq!(s.cis[0].sent, s.cis[1].sent);
    }

    #[test]
    fn an_sdu_another_cis_sent_is_not_dropped() {
        // Both CIS full (queue 4) at the start; the left gets room just in
        // time for SDU #4, the right only once #4 expired (its interval
        // plus the 40 ms budget: 90 ms)
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 4, 40);
        for t in (10..=80).step_by(10) {
            at(&mut s, &out, t);
        }
        out.now.set(89);
        s.on_hci_event(&out, &completed(0x60, 1));
        out.now.set(95);
        s.on_hci_event(&out, &completed(0x61, 1));
        let sends = out.sends();
        assert!(sends.iter().any(|l| l.starts_with("send 60 #4 ")), "{sends:?}");
        // Late, but the right CIS sends it too: both stay on the same SDUs
        assert!(sends.iter().any(|l| l.starts_with("send 61 #4 ")), "{sends:?}");
        assert_eq!((s.cis[0].late, s.cis[1].late), (0, 0));
    }

    #[test]
    fn a_cis_that_never_completes_does_not_stop_the_other() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 4, 100);
        out.take();
        let mut right = Vec::new();
        for i in 1..=100u32 {
            at(&mut s, &out, i * 10);
            // The left CIS completes its SDUs, the right one never
            s.on_hci_event(&out, &completed(0x60, 1));
            for l in out.sends() {
                if l.starts_with("send 61") {
                    right.push(l);
                }
            }
        }
        // The right CIS stops at its queue depth; the left one goes on
        assert_eq!(right.len(), 2, "{right:?}");
        let left = s.cis[0].sent;
        assert!(left >= 100, "{left}");
        // The left CIS sent them: its SDUs wait past the time they could
        // still be played, for another 100 ms (the wait budget), older
        // ones are dropped as late; the numbers keep counting intervals
        assert!(s.cis[1].late >= 70, "{}", s.cis[1].late);
        let seqs: Vec<u16> = s.cis[1].pending.iter().map(|p| p.seq).collect();
        assert_eq!(seqs, (79..=101).collect::<Vec<u16>>());
        // 2 s without a completion: stalled, the other plays on (no failure)
        at(&mut s, &out, 2010);
        assert!(s.take_stall().is_none());
        assert_eq!(stats.lock().unwrap().cis_stalled, 1);
        // Completions again: it sends the oldest SDUs still in time, not
        // those of before
        s.on_hci_event(&out, &completed(0x61, 4));
        assert_eq!(
            out.sends().iter().filter(|l| l.starts_with("send 61")).cloned().collect::<Vec<_>>(),
            ["send 61 #190 ee", "send 61 #191 ee", "send 61 #192 ee", "send 61 #193 ee"]
        );
        assert_eq!(s.stats().cis_stalled, 0);
    }

    /// One CIS completing each SDU 15 ms after it was sent, except that
    /// nothing completes from `stall_from` for `stall` ms (all at once
    /// then; None: never again). The sequence numbers sent and the sender.
    fn run_with_stall(depth: u8, stall_from: u32, stall: Option<u32>, until: u32) -> (Vec<u16>, IsoSender, Fake) {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60], queue(1), 10_000, depth, 100);
        let mut seqs = Vec::new();
        for t in 0..=until {
            out.now.set(t);
            let held = t >= stall_from && stall.is_none_or(|d| t < stall_from + d);
            if !held {
                let n = s.cis[0].in_flight.iter().filter(|&&(at, _)| t.wrapping_sub(at) >= 15).count();
                if n > 0 {
                    s.on_hci_event(&out, &completed(0x60, n as u16));
                }
            }
            s.on_timer(&out);
            for l in out.take() {
                if let Some(rest) = l.strip_prefix("send 60 #") {
                    seqs.push(rest.split(' ').next().unwrap().parse().unwrap());
                }
            }
        }
        (seqs, s, out)
    }

    #[test]
    fn a_completion_stall_within_the_budget_costs_no_sdu() {
        // FT 2 and FT 10 at a 10 ms ISO interval: the depth they get
        for depth in [depth_for_flush(2, 10_000, 10_000), depth_for_flush(10, 10_000, 10_000)] {
            for stall in [30, 60, 100] {
                let (seqs, s, _) = run_with_stall(depth, 1000, Some(stall), 2000);
                assert_eq!(s.cis[0].late, 0, "depth {depth}, {stall} ms");
                // Every interval's SDU, in order, none skipped
                assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "depth {depth}, {stall} ms");
                assert!(seqs.len() >= 200, "depth {depth}, {stall} ms: {}", seqs.len());
            }
        }
    }

    #[test]
    fn a_stall_past_the_budget_drops_the_oldest_and_stays_bounded() {
        let depth = depth_for_flush(2, 10_000, 10_000);
        // 200 ms without a completion: the SDUs past 100 ms + their interval
        // are dropped, the rest go out once completions are back
        let (seqs, s, _) = run_with_stall(depth, 1000, Some(200), 2000);
        let late = s.cis[0].late;
        assert!((1..=10).contains(&late), "{late}");
        let gaps: Vec<_> = seqs.windows(2).filter(|w| w[1] != w[0] + 1).collect();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        // Never again: bounded backlog, dropped as late, reported stalled
        let (_, mut s, out) = run_with_stall(depth, 1000, None, 3500);
        assert!(s.cis[0].pending.len() <= s.pending_max, "{}", s.cis[0].pending.len());
        assert!(s.cis[0].late > 200, "{}", s.cis[0].late);
        assert_eq!(s.take_stall().as_deref(), Some("no SDU completed on any CIS for 2 s"));
        s.stop(&out);
    }

    #[test]
    fn the_wait_budget_follows_the_max_transport_latency() {
        assert_eq!(wait_budget_ms(100), 100);
        assert_eq!(wait_budget_ms(15), MIN_WAIT_BUDGET_MS);
        assert_eq!(wait_budget_ms(0), DEFAULT_WAIT_BUDGET_MS);
        assert_eq!(wait_budget_ms(4000), MAX_WAIT_BUDGET_MS);
        // 100 ms of 10 ms intervals, the lead and the interval going on
        assert_eq!(pending_max(100, 10_000), 13);
        assert_eq!(pending_max(40, 7_500), 9);
    }

    #[test]
    fn every_cis_stalled_reports_the_stream_lost_once() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 4, 100);
        let mut bytes = Vec::new();
        for i in 1..=250u32 {
            at(&mut s, &out, i * 10);
            bytes.push(stats.lock().unwrap().bytes_sent);
            if i < 200 {
                assert!(s.take_stall().is_none(), "at {i}");
            }
        }
        // Counters published while nothing completes; nothing sent after
        // the queues filled (a live bit rate of 0)
        assert_eq!(bytes[100], bytes[249]);
        assert!(stats.lock().unwrap().late_sdus > 300);
        assert!(s.stats().late_sdus > 400);
        assert_eq!(s.take_stall().as_deref(), Some("no SDU completed on any CIS for 2 s"));
        at(&mut s, &out, 2600);
        assert!(s.take_stall().is_none());
    }

    #[test]
    fn a_mediatek_cis_waits_longer_for_its_first_completion() {
        assert_eq!(stall_ms(true, 0), 10_000);
        assert_eq!(stall_ms(true, 1), STALL_MS);
        assert_eq!(stall_ms(false, 0), STALL_MS);
    }

    #[test]
    fn a_send_a_millisecond_after_the_tick_is_no_stall() {
        let out = Fake::default();
        let stats = Arc::new(Mutex::new(LeStreamStats::default()));
        let mut s = IsoSender::new(stats.clone());
        s.start(&out, &[0x60], queue(1), 10_000, 4, 100);
        for i in 1..=300u32 {
            // Everything in the controller completed, then the clock moves
            // on between the tick's read and the send's
            let n = s.cis[0].in_flight.len() as u16;
            s.on_hci_event(&out, &completed(0x60, n));
            out.now.set(i * 10);
            out.step.set(1);
            s.on_timer(&out);
            assert!(!s.cis[0].stalled, "at {i}");
            assert!(s.take_stall().is_none(), "at {i}");
        }
        s.stop(&out);
    }

    #[test]
    fn a_refused_send_goes_again_with_the_same_sequence_number() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        out.busy.set(1);
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 4, 100);
        // The first send found BTstack's packet buffer taken (a GATT write)
        assert_eq!(out.take(), ["queue 4", "request 60", "busy 60 #0", "timer 10"]);
        s.on_hci_event(&out, &PACKET_SENT);
        assert_eq!(out.sends(), ["send 60 #0 ee", "send 61 #0 ee", "send 60 #1 ee", "send 61 #1 ee"]);
        // The second CIS's turn is kept while the buffer is taken
        out.busy.set(1);
        at(&mut s, &out, 10);
        s.on_hci_event(&out, &completed(0x60, 2));
        assert_eq!(out.take(), ["busy 61 #2", "timer 10", "send 61 #2 ee", "send 60 #2 ee"]);
        assert_eq!((s.busy, s.counters.send_errors), (2, 0));
    }

    #[test]
    fn a_failed_send_is_dropped_and_counted() {
        struct Failing(Fake);
        impl IsoOut for Failing {
            fn time_ms(&self) -> u32 {
                self.0.time_ms()
            }
            fn set_queue(&self, _: u8) {}
            fn request_can_send(&self, _: u16) -> u8 {
                0
            }
            fn send(&self, cis: u16, seq: u16, sdu: &[u8]) -> u8 {
                self.0.send(cis, seq, sdu);
                if cis == 0x61 { 0x02 } else { 0 }
            }
            fn timer_start(&self, _: u32) {}
            fn timer_stop(&self) {}
        }
        let out = Failing(Fake::default());
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 4, 100);
        assert_eq!(out.0.sends(), ["send 60 #0 ee", "send 61 #0 ee", "send 60 #1 ee", "send 61 #1 ee"]);
        assert_eq!((s.counters.send_errors, s.cis[1].late, s.cis[1].sent), (2, 2, 0));
    }

    #[test]
    fn request_refused_before_the_cig_is_active_is_asked_again() {
        let out = Fake::default();
        out.refuse.set(2);
        let mut s = IsoSender::new(Arc::new(Mutex::new(LeStreamStats::default())));
        s.start(&out, &[0x60], queue(1), 10_000, 2, 100);
        assert_eq!(out.take(), ["queue 2", "request 60", "timer 1"]);
        at(&mut s, &out, 1);
        assert_eq!(out.take(), ["request 60", "timer 1"]);
        // Active now: pacing starts from here
        at(&mut s, &out, 2);
        assert_eq!(out.take(), ["request 60", "send 60 #0 ee", "send 60 #1 ee", "timer 10"]);
        assert_eq!(s.cig_retries, 2);
    }

    #[test]
    fn a_cis_going_down_leaves_the_others_sending() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], queue(2), 10_000, 4, 100);
        out.take();
        s.on_cis_down(&out, 0x61);
        at(&mut s, &out, 10);
        s.on_hci_event(&out, &completed(0x60, 1));
        assert_eq!(out.sends(), ["send 60 #2 ee"]);
        // A CIS that is down is not stalled either
        for i in 2..=300u32 {
            at(&mut s, &out, i * 10);
            s.on_hci_event(&out, &completed(0x60, 1));
        }
        assert!(s.take_stall().is_none());
        assert_eq!(s.stats().cis_stalled, 0);
    }

    fn pacing_ppm_for(reports: &[[Option<u32>; 2]]) -> i32 {
        let out = Fake::default();
        let q = queue(2);
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x60, 0x61], q.clone(), 10_000, 8, 100);
        assert!(s.active);
        // The report with the start in it is left out
        assert_eq!(s.pacing.settle, 1);
        s.update_pacing();
        for medians in reports {
            for (cis, median) in s.cis.iter_mut().zip(medians) {
                cis.pacing_median_ms = *median;
            }
            s.update_pacing();
        }
        q.lock().unwrap().pacing_ppm()
    }

    #[test]
    fn pacing_is_shared_only_when_active_cis_delays_agree() {
        // Less than the lead in the controller: filled up
        assert!(pacing_ppm_for(&[[Some(10), Some(10)]]) > 0);
        // The stream's own delay is held, whatever it is
        assert_eq!(pacing_ppm_for(&[[Some(40), Some(40)]]), 0);
        assert!(pacing_ppm_for(&[[Some(40), Some(40)], [Some(50), Some(50)]]) < 0);
        assert!(pacing_ppm_for(&[[Some(40), Some(40)], [Some(30), Some(30)]]) > 0);
        assert_eq!(pacing_ppm_for(&[[Some(10), Some(30)]]), 0);
        assert_eq!(pacing_ppm_for(&[[Some(10), None]]), 0);
    }

    #[test]
    fn pacing_takes_the_delay_to_hold_again_after_a_trim_or_a_realignment() {
        let mut pacing = Pacing::default();
        assert_eq!(pacing.update(Some(60), 10_000, 2), 0);
        assert!(pacing.update(Some(50), 10_000, 2) > 0);
        // 30 ms trimmed: the report with the trim in it is left out, the
        // next one's delay is the one held from then on
        pacing.rebase();
        assert_eq!(pacing.update(Some(45), 10_000, 2), 0);
        assert_eq!(pacing.update(Some(30), 10_000, 2), 0);
        assert_eq!(pacing.update(Some(31), 10_000, 2), 0);
        assert!(pacing.update(Some(40), 10_000, 2) < 0);
    }

    #[test]
    fn health_line_and_completion_delays() {
        let mut c = CisOut::new(0x60, 0);
        for t in 0..10 {
            c.in_flight.push_back((t * 10, t as u16));
            c.window_sent += 1;
        }
        c.window_peak = 10;
        for t in 0..10u32 {
            c.on_completed(1, t * 10 + 5 + t);
        }
        assert_eq!(c.completed, 10);
        let line = c.health(0.1, 10);
        assert_eq!(line, "CIS 0x0060: 100.0 SDUs/s, 0 late, completion p50 10 ms p90 14 ms, queue peak 10 of 10");
        assert_eq!(c.health(1.0, 10), "CIS 0x0060: 0.0 SDUs/s, 0 late, no completion, queue peak 0 of 10");
    }

    #[test]
    fn mediatek_queues_more_unless_debug_says_otherwise() {
        assert_eq!(depth_limit_for(false, 0), QUEUE_DEPTH);
        assert_eq!(depth_limit_for(false, 6), QUEUE_DEPTH);
        assert_eq!(depth_limit_for(true, 0), MEDIATEK_QUEUE_DEPTH);
        assert_eq!(depth_limit_for(true, 2), 2);
    }

    /// Issue #828: a MediaTek controller queues 12 SDUs per CIS, the sender
    /// hands over 2 ahead; the prefill held 100 ms more than it needed
    #[test]
    fn cis_prefill_follows_the_lead_not_the_controller_queue() {
        assert_eq!(prefill_base(MEDIATEK_QUEUE_DEPTH, LEAD_SETS), 2);
        assert_eq!(prefill_base(QUEUE_DEPTH, LEAD_SETS), QUEUE_DEPTH.min(2));
        // Developer > Debug's "Frames sent ahead"
        assert_eq!(prefill_base(MEDIATEK_QUEUE_DEPTH, 4), 4);
        assert_eq!(prefill_base(MEDIATEK_QUEUE_DEPTH, 1), 1);
        // Fewer ISO buffers than the lead, or none
        assert_eq!(prefill_base(1, LEAD_SETS), 1);
        assert_eq!(prefill_base(0, LEAD_SETS), 1);
    }

    #[test]
    fn debug_depth_stays_within_the_controller_buffers() {
        // 24 buffers for 2 CIS: a limit of 6 is taken, 20 is cut to 12
        assert_eq!(queue_depth_within(24, 2, 6), 6);
        assert_eq!(queue_depth_within(24, 2, 20), 12);
        assert_eq!(queue_depth_within(24, 0, 6), 0);
        assert_eq!(queue_depth_within(64, 2, QUEUE_DEPTH), 2);
        assert_eq!(queue_depth_within(3, 2, QUEUE_DEPTH), 1);
        assert_eq!(queue_depth_within(1, 2, QUEUE_DEPTH), 0);
    }

    #[test]
    fn cis_depth_from_buffers_and_flush_timeout() {
        // FT 10 at a 10 ms ISO interval holds an SDU up to 100 ms: 10 + lead
        // 2 + 3, cut to the 10 buffers each of 2 CIS has of 20
        assert_eq!(depth_for_flush(10, 10_000, 10_000), 15);
        assert_eq!(cis_depth(queue_depth_within(20, 2, MAX_CIS_QUEUE_DEPTH), false, Some(15)), 10);
        // FT 2: 7 are enough
        assert_eq!(depth_for_flush(2, 10_000, 10_000), 7);
        assert_eq!(cis_depth(10, false, Some(7)), 7);
        // FT 1 at 7.5 ms
        assert_eq!(depth_for_flush(1, 7_500, 7_500), 6);
        assert_eq!(depth_for_flush(0, 7_500, 7_500), 5);
        assert_eq!(cis_depth(MIN_CIS_QUEUE_DEPTH, false, Some(5)), MIN_CIS_QUEUE_DEPTH);
        // A long flush timeout is capped
        assert_eq!(depth_for_flush(30, 20_000, 10_000), MAX_CIS_QUEUE_DEPTH);
        // Unknown flush timeout: the share; MediaTek's: the share as it is
        assert_eq!(cis_depth(10, false, None), 10);
        assert_eq!(cis_depth(12, true, Some(5)), 12);
        // 64 buffers for 2 CIS: 16 at most
        assert_eq!(queue_depth_within(64, 2, MAX_CIS_QUEUE_DEPTH), 16);
    }

    #[test]
    fn depth_follows_the_flush_timeout_of_cis_established() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        // LE CIS Established v1: handle 0x60, NSE 2, BN 1/0, FT 10/10,
        // max PDU 155/0, ISO interval 8 x 1.25 ms
        let mut ev = vec![0x3E, 29, 0x19, 0x00, 0x60, 0x00];
        ev.extend_from_slice(&[0; 6]); // sync delays
        ev.extend_from_slice(&[0x40, 0x73, 0x01, 0x40, 0x73, 0x01]); // 95 ms both ways
        ev.extend_from_slice(&[2, 2, 2, 1, 0, 10, 10, 155, 0, 0, 0, 8, 0]);
        let e = events::le_cis_established(&ev).unwrap();
        assert_eq!((e.cis_handle, e.nse, e.ft_c_to_p, e.max_pdu_c_to_p, e.iso_interval), (0x60, 2, 10, 155, 8));
        assert_eq!(e.transport_latency_c_to_p, 95_040);
        s.on_hci_event(&out, &ev);
        s.start(&out, &[0x60], queue(1), 10_000, 16, 100);
        assert_eq!(s.depth, 15);
        s.stop(&out);
        // Without parameters: the share
        let mut s = IsoSender::new(Arc::default());
        s.start(&out, &[0x61], queue(1), 10_000, 16, 100);
        assert_eq!(s.depth, 16);
    }

    #[test]
    fn underrun_sends_silence() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        let q = queue(1);
        s.start(&out, &[0x60], q.clone(), 10_000, 8, 100);
        out.take();
        for tag in 1..=5 {
            q.lock().unwrap().push(vec![vec![tag; 4]]);
        }
        for i in 1..=6u32 {
            at(&mut s, &out, i * 10);
        }
        assert_eq!(
            out.sends(),
            ["send 60 #2 1", "send 60 #3 2", "send 60 #4 3", "send 60 #5 4", "send 60 #6 5", "send 60 #7 ee"]
        );
        let st = s.stats();
        assert_eq!((st.underruns, st.silence_sets), (1, 3));
    }

    /// One BIG round of two BIS at `ms`; the slow report, if any
    fn round_at(s: &mut IsoSender, out: &Fake, ms: u32) -> Option<String> {
        out.now.set(ms);
        s.on_bis_can_send_now(out, &bis_can_send(0, 0, 0x10));
        s.on_bis_can_send_now(out, &bis_can_send(0, 1, 0x11));
        s.take_slow()
    }

    #[test]
    fn big_rounds_at_the_frame_rate_are_not_slow() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start_big(&out, 0, &[0x10, 0x11], queue(2), 10_000, 2);
        for i in 0..2000u32 {
            assert_eq!(round_at(&mut s, &out, i * 10), None, "at {i}");
        }
        s.stop(&out);
    }

    #[test]
    fn big_rounds_at_half_the_rate_are_reported_once_after_five_seconds() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start_big(&out, 0, &[0x10, 0x11], queue(2), 10_000, 2);
        let mut reports = Vec::new();
        for i in 0..1000u32 {
            if let Some(why) = round_at(&mut s, &out, i * 20) {
                reports.push((i * 20, why));
            }
        }
        assert_eq!(reports.len(), 1, "{reports:?}");
        let (at, why) = &reports[0];
        assert_eq!(*at, 5000);
        assert_eq!(why, "BIG rounds at 50 % of the frame rate for 5 s");
        // A new start reports again
        s.stop(&out);
        s.start_big(&out, 0, &[0x10, 0x11], queue(2), 10_000, 2);
        let n = (0..400u32).filter_map(|i| round_at(&mut s, &out, 30_000 + i * 20)).count();
        assert_eq!(n, 1);
        s.stop(&out);
    }

    #[test]
    fn pacing_tracks_small_clock_drift_without_losing_the_target_buffer() {
        for drift in [-58.0, 58.0] {
            let mut pacing = Pacing::default();
            let mut delay_ms: f64 = 30.0;
            let mut minimum = delay_ms;
            for step in 1..=360 {
                let ppm = pacing.update(Some(delay_ms.round() as u32), 10_000, 3);
                delay_ms += (f64::from(ppm) - drift) * 0.01;
                minimum = minimum.min(delay_ms);
                assert!(ppm.abs() <= 200, "{drift} ppm drift, command {ppm}");
                assert!((delay_ms - 30.0).abs() <= 10.0, "{drift} ppm drift, step {step}, delay {delay_ms}");
            }
            assert!(minimum >= 15.0, "{drift} ppm drift, minimum delay {minimum}");
        }
    }

    #[test]
    fn pacing_keeps_a_short_controller_delay_from_drifting_into_a_slip() {
        // Issue #841 (Intel AX211, WF-1000XM6): both CIS completed 5-7 ms
        // after the send, and that fell by about 1 ms a minute (14 ppm).
        // Near 3 ms one CIS slipped a frame and the other only a minute
        // or two later: the earbuds were a frame apart in between.
        let mut pacing = Pacing::default();
        let mut delay_ms: f64 = 6.0;
        let mut minimum = delay_ms;
        // Six hours of ten-second reports, the lead and BN 1 as floor
        for step in 1..=2160 {
            let ppm = pacing.update(Some(delay_ms.round() as u32), 10_000, 2);
            delay_ms += (f64::from(ppm) - 14.0) * 0.01;
            minimum = minimum.min(delay_ms);
            if step > 12 {
                assert!(delay_ms >= 14.0, "step {step}, delay {delay_ms}");
            }
        }
        assert!(minimum >= 5.5, "minimum delay {minimum}");
    }

    #[test]
    fn pacing_invalid_sample_resets_the_adjustment() {
        let mut pacing = Pacing::default();
        assert_ne!(pacing.update(Some(10), 10_000, 3), 0);
        assert_eq!(pacing.update(None, 10_000, 3), 0);
    }

    #[test]
    fn pacing_phase_advance_accumulates_across_clock_wrap() {
        let mut pacing = Pacing::default();
        let ppm = pacing.update(Some(10), 10_000, 3);
        let start = u32::MAX - 5_000;
        let mut now = start;
        let mut total = pacing.advance(now);
        for _ in 0..1000 {
            now = now.wrapping_add(10);
            total += pacing.advance(now);
        }
        assert!(now < start, "the run should cross u32 clock wrap");
        assert_eq!(total, ppm / 100);
    }

    #[test]
    fn a_few_slow_seconds_between_full_rate_ones_are_not_reported() {
        let out = Fake::default();
        let mut s = IsoSender::new(Arc::default());
        s.start_big(&out, 0, &[0x10, 0x11], queue(2), 10_000, 2);
        let mut t = 0;
        for _ in 0..5 {
            // 4 s at half the rate, then 1 s at the full rate
            for _ in 0..200 {
                assert_eq!(round_at(&mut s, &out, t), None, "at {t}");
                t += 20;
            }
            for _ in 0..100 {
                assert_eq!(round_at(&mut s, &out, t), None, "at {t}");
                t += 10;
            }
        }
        s.stop(&out);
    }

    fn saturated_backlog_window(s: &mut IsoSender, sequences: Option<[u16; 2]>, now: u32) {
        if let Some(sequences) = sequences {
            for (cis, seq) in s.cis.iter_mut().zip(sequences) {
                cis.in_flight.push_back((now.wrapping_sub(1), seq));
                cis.on_completed(1, now);
                assert_eq!(cis.completed_seq, Some(seq));
            }
        }
        for cis in &mut s.cis {
            cis.low = Some(20);
        }
        s.check_backlog();
        assert!(s.cis.iter().all(|cis| cis.completed_seq.is_none()));
    }

    fn saturated_sender(late: u64) -> IsoSender {
        let mut s = started_iso_sender();
        s.trim_burst = TRIM_MAX;
        s.trim_settle = 0;
        for cis in &mut s.cis {
            cis.in_flight.clear();
            cis.completed_seq = None;
        }
        s.cis[0].late = late;
        saturated_backlog_window(&mut s, None, 1);
        assert_eq!(s.saturation.late, late);
        s
    }

    #[test]
    fn saturated_backlog_resync_needs_three_fresh_same_direction_windows_across_wrap() {
        let mut s = saturated_sender(60);
        for (now, sequences) in [(10, [u16::MAX, u16::MAX - 3]), (20, [0, u16::MAX - 2]), (30, [1, u16::MAX - 1])] {
            saturated_backlog_window(&mut s, Some(sequences), now);
            assert_eq!(s.stats().cis_resync_needed, now == 30);
        }
    }

    #[test]
    fn saturated_backlog_resync_resets_on_direction_change_or_missing_completions() {
        let mut changed = saturated_sender(60);
        saturated_backlog_window(&mut changed, Some([103, 100]), 10);
        saturated_backlog_window(&mut changed, Some([104, 101]), 20);
        saturated_backlog_window(&mut changed, Some([100, 103]), 30);
        assert!(!changed.stats().cis_resync_needed);

        let mut missing = saturated_sender(60);
        saturated_backlog_window(&mut missing, Some([103, 100]), 10);
        saturated_backlog_window(&mut missing, Some([104, 101]), 20);
        saturated_backlog_window(&mut missing, None, 30);
        saturated_backlog_window(&mut missing, Some([106, 103]), 40);
        assert!(!missing.stats().cis_resync_needed);
    }

    #[test]
    fn saturated_backlog_resync_requires_a_multiframe_gap_and_prior_loss() {
        let mut one_frame = saturated_sender(60);
        for now in [10, 20, 30] {
            saturated_backlog_window(&mut one_frame, Some([now as u16 + 1, now as u16]), now);
        }
        assert!(!one_frame.stats().cis_resync_needed);

        let mut no_loss = saturated_sender(0);
        for (now, sequences) in [(10, [103, 100]), (20, [104, 101]), (30, [105, 102])] {
            saturated_backlog_window(&mut no_loss, Some(sequences), now);
        }
        assert!(!no_loss.stats().cis_resync_needed);
    }
}
