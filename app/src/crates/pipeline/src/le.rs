//! The LE Audio (experimental) encode thread (v1 Stream's encoding half,
//! le_audio_stream.cpp):
//!
//! capture thread --[`CaptureInput`] (the same SPSC byte ring as A2DP)-->
//! LE encode thread --[`SduSink`] (bt-host's `LeSduSink`, the jitter
//! buffer [`le_audio::sdu_queue::SduQueue`])--> BTstack thread (ISO)
//!
//! Any captured PCM is downmixed to stereo (ITU-R BS.775 for more than two
//! channels, as v1), resampled to the stream's LC3 rate if it differs
//! (linear interpolation; the capture is normally asked for that rate
//! already), cut into LC3 frames (10 or 7.5 ms) and encoded once per output
//! channel: Left / Right take that side, Mono the average of both. A plan
//! with rear channels ([`ChannelSource::RearLeft`] / `RearRight`, the
//! Auracast speaker broadcasts) takes the source's speakers by its channel
//! mask instead of the downmix: front left / right (with the centre and
//! LFE folded in) and rear left / right (back and side). The
//! frames of one interval make one SDU set: one SDU per CIS with a sink
//! direction in plan order ([`le_audio::plan::StreamPlan::sink_cis`]),
//! each holding its channels' frames in ascending Audio Location bit order
//! (BAP: the channels of a CIS's SDU are ordered by location).
//!
//! No allocation per round once a stream runs: the frame buffers are
//! preallocated and the sets are encoded into spare sets of the queue
//! ([`SduSink::spare`]).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bt_host::{LeSduSink, LinkStats};
use codec::lc3::{Lc3ChannelEncoder, Lc3Error, Lc3Params};
use le_audio::defs::{LOCATION_FRONT_LEFT, LOCATION_FRONT_RIGHT};
use le_audio::plan::{ChannelSource, StreamPlan};
use le_audio::sdu_queue::{SduQueue, SduSet};

use crate::{BufferPreset, CaptureInput, Control, InputFormat, SampleType};

/// Where the LE encode thread puts its SDU sets
pub trait SduSink: Send + 'static {
    /// Positive when the controller consumes audio faster than nominal.
    fn pacing_ppm(&self) -> i32 {
        0
    }

    /// One SDU per CIS for the next frame interval, in plan order
    fn push(&self, set: SduSet);

    /// A set to encode into (a sent one, given back by the sender), so that
    /// no round allocates; None: the encoder allocates one
    fn spare(&self) -> Option<SduSet> {
        None
    }
}

impl SduSink for LeSduSink {
    fn pacing_ppm(&self) -> i32 {
        LeSduSink::pacing_ppm(self)
    }

    fn push(&self, set: SduSet) {
        LeSduSink::push(self, set);
    }

    fn spare(&self) -> Option<SduSet> {
        LeSduSink::spare(self)
    }
}

/// The jitter buffer itself (bt-host's SharedSduQueue; tests)
impl SduSink for Arc<Mutex<SduQueue>> {
    fn pacing_ppm(&self) -> i32 {
        self.lock().unwrap_or_else(|e| e.into_inner()).pacing_ppm()
    }

    fn push(&self, set: SduSet) {
        self.lock().unwrap_or_else(|e| e.into_inner()).push(set);
    }

    fn spare(&self) -> Option<SduSet> {
        self.lock().unwrap_or_else(|e| e.into_inner()).spare()
    }
}

/// Where one output channel's LC3 frame goes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelSlot {
    /// Index among the CIS with a sink direction (plan order) = SDU index in
    /// the set
    pub cis: usize,
    /// Byte offset of the frame in that SDU
    pub offset: usize,
    /// Audio location bit (0 = mono)
    pub allocation: u32,
    pub source: ChannelSource,
    /// Its LC3 configuration (its CIS's preset)
    pub params: Lc3Params,
    /// The layout's rate over its own (1: the same; 2: a 24 kHz BIS of a
    /// broadcast whose front runs at 48 kHz)
    pub decimate: usize,
}

/// The LC3 parameters and SDU layout of a stream plan
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SduLayout {
    /// The configuration at the plan's top rate (the encode thread's rate;
    /// a channel of a lower rate has its own in its slot)
    pub params: Lc3Params,
    /// PCM samples per frame and channel, at the top rate
    pub frame_samples: usize,
    /// SDU length per CIS (plan order): octets x channels
    pub sdu_lens: Vec<usize>,
    /// The output channels, one LC3 encoder each, CIS by CIS
    pub channels: Vec<ChannelSlot>,
}

impl SduLayout {
    pub fn from_plan(plan: &StreamPlan) -> Result<SduLayout, String> {
        let lc3 = |p: &le_audio::presets::StreamPreset| Lc3Params {
            sample_rate: p.sampling_hz,
            frame_us: u32::from(p.frame_us),
            octets: p.octets,
        };
        let top = plan.top_sampling_hz();
        let preset = plan.sink_cis().map(|c| plan.preset_of(c)).find(|p| p.sampling_hz == top).unwrap_or(&plan.preset);
        let params = lc3(preset);
        // A vendor codec (a developer replay): any frame duration
        let vendor = preset.vendor.is_some();
        let frame_samples = if vendor {
            (u64::from(params.sample_rate) * u64::from(params.frame_us) / 1_000_000) as usize
        } else {
            params.frame_samples().map_err(|e| {
                format!("LC3 {} Hz, {} us, {} octets: {e}", params.sample_rate, params.frame_us, params.octets)
            })?
        };
        // The CIS with a sink direction only (a source-only CIS of a
        // conversational plan carries the microphone the other way)
        if plan.sink_cis().next().is_none() {
            return Err("no CIS in the stream plan".into());
        }
        let mut sdu_lens = Vec::with_capacity(plan.cis.len());
        let mut channels = Vec::with_capacity(plan.cis.iter().map(|c| c.channels.len()).sum());
        for (c, cis) in plan.sink_cis().enumerate() {
            let own = lc3(plan.preset_of(cis));
            if own.frame_us != params.frame_us || own.sample_rate == 0 || !top.is_multiple_of(own.sample_rate) {
                return Err(format!(
                    "LC3 {} Hz {} us next to {} Hz {} us in one stream",
                    own.sample_rate, own.frame_us, params.sample_rate, params.frame_us
                ));
            }
            if !vendor {
                own.frame_samples().map_err(|e| format!("LC3 {} Hz, {} octets: {e}", own.sample_rate, own.octets))?;
            }
            let decimate = (top / own.sample_rate) as usize;
            let octets = usize::from(own.octets);
            // SDU order: ascending location bit (the plan lists them so;
            // sorted again here so the layout never depends on it)
            let mut order: Vec<_> = cis.channels.iter().collect();
            order.sort_by_key(|ch| ch.allocation);
            for (pos, ch) in order.into_iter().enumerate() {
                channels.push(ChannelSlot {
                    cis: c,
                    offset: pos * octets,
                    allocation: ch.allocation,
                    source: ch.source,
                    params: own,
                    decimate,
                });
            }
            sdu_lens.push(octets * cis.channels.len());
        }
        Ok(SduLayout { params, frame_samples, sdu_lens, channels })
    }

    /// A zeroed set of the right shape
    pub fn empty_set(&self) -> SduSet {
        self.sdu_lens.iter().map(|&n| vec![0; n]).collect()
    }

    fn fits(&self, set: &SduSet) -> bool {
        set.len() == self.sdu_lens.len() && set.iter().zip(&self.sdu_lens).all(|(s, &n)| s.len() == n)
    }
}

/// The silence set for bt-host's `le_start_stream` (`silence` closure):
/// one SDU per CIS, every channel an LC3 frame of digital silence (v1 Stream
/// encoded it once per stream). Zero bytes if the plan cannot be encoded
/// (then the stream fails in [`LePipeline::start`] anyway).
pub fn silence_set(plan: &StreamPlan) -> SduSet {
    let layout = match SduLayout::from_plan(plan) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("LE Audio: no silence SDUs: {e}");
            return plan.sink_cis().map(|c| vec![0; usize::from(plan.preset.octets) * c.channels.len()]).collect();
        }
    };
    let mut set = layout.empty_set();
    if plan.preset.vendor.is_some() {
        // A replay's quietest frame (zeros are no valid frame), else the
        // encoder's silence
        let Some(r) = le_audio::replay::get() else {
            if let Some(v) = plan.preset.vendor.filter(|v| v.is_game()) {
                for ch in &layout.channels {
                    if let Some(frame) = crate::game::silence(v.joint_stereo, usize::from(ch.params.octets)) {
                        set[ch.cis][ch.offset..ch.offset + frame.len()].copy_from_slice(&frame);
                    }
                }
            }
            return set;
        };
        {
            for ch in &layout.channels {
                let octets = usize::from(ch.params.octets);
                let frame = r.quietest(usize::from(ch.allocation & LOCATION_FRONT_RIGHT != 0));
                let n = frame.len().min(octets);
                set[ch.cis][ch.offset..ch.offset + n].copy_from_slice(&frame[..n]);
            }
        }
        return set;
    }
    for ch in &layout.channels {
        let octets = usize::from(ch.params.octets);
        let mut frame = vec![0u8; octets];
        if let Err(e) = codec::lc3::silence_frame(ch.params, &mut frame) {
            tracing::error!("LE Audio: LC3 silence: {e}");
        }
        set[ch.cis][ch.offset..ch.offset + octets].copy_from_slice(&frame);
    }
    set
}

// -3 dB (v1: 0.707107f)
pub(crate) use speaker_layout::MINUS_3DB;

/// Stereo from one input frame's channels (v1: mono on both sides; more
/// than two channels downmixed as ITU-R BS.775 in WASAPI's channel order FL
/// FR FC LFE BL BR SL SR, channels beyond eight ignored)
pub fn downmix(ch: &[f32]) -> (f32, f32) {
    let at = |i: usize| ch.get(i).copied().unwrap_or(0.0);
    match ch.len() {
        0 => (0.0, 0.0),
        1 => (ch[0], ch[0]),
        2 => (ch[0], ch[1]),
        _ => {
            let (c, lfe) = (at(2), at(3));
            let (bl, br, sl, sr) = (at(4), at(5), at(6), at(7));
            let l = ch[0] + MINUS_3DB * c + MINUS_3DB * (bl + sl) + 0.5 * lfe;
            let r = ch[1] + MINUS_3DB * c + MINUS_3DB * (br + sr) + 0.5 * lfe;
            (l, r)
        }
    }
}

/// Lanes the encoder fills per input frame: front left and right (the
/// stereo downmix, or the front speakers), rear left and right (or a 2.1
/// subwoofer's left and right), the centre and the subwoofer (mono)
pub const LANES: usize = 6;
/// The centre's lane (3.1, 5.1)
pub const CENTER_LANE: usize = 4;
/// A mono subwoofer's lane (2.1 mono, 3.1, 5.1)
pub const SUB_LANE: usize = 5;

// Input channels the encoder reads (more are ignored), and the speaker of
// each by the channel mask (crate speaker-layout, shared with the PC audio
// link)
/// WAVEFORMATEXTENSIBLE dwChannelMask speaker bits
pub use speaker_layout::speaker;
pub(crate) use speaker_layout::{MAX_INPUT, speakers};

/// Gains of the input channels for each lane, front left / right / rear
/// left / right / centre / LFE, for a source of `channels` with the
/// speakers of `mask`. The centre goes to both fronts at -3 dB and the LFE
/// at -6 dB (as the downmix), and each to its own lane as it is; back and
/// side make the rear (-3 dB each when both are there).
/// A source without rear speakers plays its front on the rear too. Also
/// says whether it has rear speakers.
pub fn speaker_matrix(channels: usize, mask: u32) -> ([[f32; MAX_INPUT]; LANES], bool) {
    use speaker::*;
    let sp = speakers(channels, mask);
    let has = |bit: u32| sp.contains(&bit);
    let mut m = [[0.0f32; MAX_INPUT]; LANES];
    let mono = channels == 1;
    for (i, &bit) in sp.iter().enumerate().take(channels) {
        match bit {
            _ if mono => m.iter_mut().for_each(|lane| lane[i] = 1.0),
            FRONT_LEFT | FRONT_LEFT_OF_CENTER => m[0][i] = 1.0,
            FRONT_RIGHT | FRONT_RIGHT_OF_CENTER => m[1][i] = 1.0,
            FRONT_CENTER => (m[0][i], m[1][i], m[CENTER_LANE][i]) = (MINUS_3DB, MINUS_3DB, 1.0),
            LOW_FREQUENCY => (m[0][i], m[1][i], m[SUB_LANE][i]) = (0.5, 0.5, 1.0),
            BACK_LEFT => m[2][i] = if has(SIDE_LEFT) { MINUS_3DB } else { 1.0 },
            SIDE_LEFT => m[2][i] = if has(BACK_LEFT) { MINUS_3DB } else { 1.0 },
            BACK_RIGHT => m[3][i] = if has(SIDE_RIGHT) { MINUS_3DB } else { 1.0 },
            SIDE_RIGHT => m[3][i] = if has(BACK_RIGHT) { MINUS_3DB } else { 1.0 },
            BACK_CENTER => (m[2][i], m[3][i]) = (MINUS_3DB, MINUS_3DB),
            _ => {}
        }
    }
    let rear = mono || [BACK_LEFT, BACK_RIGHT, SIDE_LEFT, SIDE_RIGHT, BACK_CENTER].iter().any(|&b| has(b));
    if !rear {
        (m[2], m[3]) = (m[0], m[1]);
    }
    (m, rear)
}

/// How the input channels make the lanes
#[derive(Debug, Clone, PartialEq)]
enum Mix {
    /// The fronts from [`downmix`], the rear lanes silent
    Stereo,
    /// The speakers, by [`speaker_matrix`]
    Speakers([[f32; MAX_INPUT]; LANES]),
}

impl Mix {
    /// Lanes processed (and EQ'd)
    fn lanes(&self) -> usize {
        match self {
            Mix::Stereo => 2,
            Mix::Speakers(_) => LANES,
        }
    }

    #[inline]
    fn apply(&self, ch: &[f32]) -> [f32; LANES] {
        match self {
            Mix::Stereo => {
                let (l, r) = downmix(ch);
                [l, r, 0.0, 0.0, 0.0, 0.0]
            }
            Mix::Speakers(m) => std::array::from_fn(|lane| ch.iter().zip(&m[lane]).map(|(x, g)| x * g).sum()),
        }
    }
}

/// Linear interpolation from the capture rate to the LC3 rate (v1
/// push_pcm). Each input sample yields the output samples between the
/// previous input sample (position 0) and this one (position 1).
#[derive(Debug, Clone, PartialEq)]
pub struct LinearResampler {
    nominal_step: f64,
    /// Input samples per output sample
    step: f64,
    passthrough: bool,
    /// On the way back to passing the input through ([`SETTLE_PPM`])
    settling: bool,
    /// Fractional input position of the next output sample
    pos: f64,
    last: [f32; LANES],
}

/// The rate at which the position moves on to an input sample once the
/// pacing is back at zero (half a sample in 0.2 s at 48 kHz)
const SETTLE_PPM: i32 = 50;
/// How close to an input sample (in samples) the position is taken as on it
const SETTLE_WITHIN: f64 = 0.001;

impl LinearResampler {
    pub fn new(in_rate: u32, out_rate: u32) -> LinearResampler {
        let step = f64::from(in_rate) / f64::from(out_rate.max(1));
        LinearResampler {
            nominal_step: step,
            step,
            passthrough: in_rate == out_rate,
            settling: false,
            pos: 0.0,
            last: [0.0; LANES],
        }
    }

    pub fn passthrough(&self) -> bool {
        self.passthrough
    }

    fn set_pacing(&mut self, ppm: i32) {
        if self.passthrough && ppm == 0 {
            return;
        }
        // Equal rates with the correction back at zero: between two input
        // samples the interpolation costs treble (about 12 dB at 20 kHz
        // halfway), so the position moves on to the nearer input sample
        // and the input is passed through again from there.
        self.settling = ppm == 0 && self.nominal_step == 1.0;
        let ppm = match (self.settling, self.pos < 0.5) {
            (true, true) => SETTLE_PPM,
            (true, false) => -SETTLE_PPM,
            (false, _) => ppm.clamp(-200, 200),
        };
        self.step = self.nominal_step / (1.0 + f64::from(ppm) / 1_000_000.0);
        if self.passthrough {
            // The last input was already emitted.
            self.pos = self.step;
            self.passthrough = false;
        }
    }

    /// One input sample pair; `out` gets the output sample pairs it yields
    #[inline]
    pub fn process(&mut self, l: f32, r: f32, out: &mut impl FnMut(f32, f32)) {
        self.process_lanes(&[l, r, 0.0, 0.0, 0.0, 0.0], &mut |s| out(s[0], s[1]));
    }

    /// One input sample of every lane; `out` gets the output samples
    #[inline]
    pub fn process_lanes(&mut self, s: &[f32; LANES], out: &mut impl FnMut(&[f32; LANES])) {
        if self.passthrough {
            self.last = *s;
            out(s);
            return;
        }
        let last = self.last;
        while self.pos < 1.0 {
            let a = self.pos as f32;
            out(&std::array::from_fn(|i| last[i] + (s[i] - last[i]) * a));
            self.pos += self.step;
        }
        self.pos -= 1.0;
        self.last = *s;
        if self.settling && !(SETTLE_WITHIN..=1.0 - SETTLE_WITHIN).contains(&self.pos) {
            // The next output sample is this input sample (not out yet) or
            // the next one: within a thousandth of a sample either way
            if self.pos < 0.5 {
                out(s);
            }
            self.settling = false;
            self.passthrough = true;
            self.step = self.nominal_step;
            self.pos = 0.0;
        }
    }

    pub fn reset(&mut self) {
        self.step = self.nominal_step;
        self.settling = false;
        self.passthrough = self.step == 1.0;
        self.pos = 0.0;
        self.last = [0.0; LANES];
    }
}

/// Frames the LE path hands the playback EQ at a time
const EQ_BLOCK: usize = 512;

/// Float to 16-bit as v1 (clamped, lrintf: rounded to nearest, ties even)
#[inline]
pub(crate) fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).round_ties_even() as i16
}

#[inline]
pub(crate) fn input_sample(raw: &[u8], i: usize, t: SampleType) -> f32 {
    match t {
        SampleType::F32 => f32::from_le_bytes([raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]]),
        SampleType::I16 => f32::from(i16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]])) / 32768.0,
        SampleType::I32 => {
            i32::from_le_bytes([raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]]) as f32 / 2_147_483_648.0
        }
    }
}

/// One channel's audio at a lower rate than the stream's top rate (a
/// matrix broadcast's 24 kHz rear while the front runs at 48 kHz): a
/// windowed-sinc low-pass below the new Nyquist frequency, then every
/// `factor`-th sample. At factor 1 the same delay only, so the channels
/// that keep the top rate stay in step with the decimated ones.
struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    /// Older samples before the newest a tap starts at (the pure delay)
    skip: usize,
    /// The last [`Decimator::HISTORY`] input samples, then the frame's
    hist: Vec<f32>,
}

impl Decimator {
    /// FIR length (odd: its delay is a whole number of samples)
    const TAPS: usize = 63;
    const HISTORY: usize = Decimator::TAPS - 1;
    /// The filter's delay at the top rate (samples)
    const DELAY: usize = Decimator::HISTORY / 2;

    fn new(factor: usize, frame: usize) -> Decimator {
        use std::f64::consts::PI;
        let (taps, skip) = if factor <= 1 {
            (vec![1.0], Decimator::DELAY)
        } else {
            // Cut-off at 90 % of the new Nyquist frequency (cycles per
            // input sample), Blackman window, unity gain at DC
            let fc = 0.45 / factor as f64;
            let m = Decimator::HISTORY as f64;
            let mut taps: Vec<f32> = (0..Decimator::TAPS)
                .map(|i| {
                    let x = i as f64 - m / 2.0;
                    let sinc = if x == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * x).sin() / (PI * x) };
                    let a = 2.0 * PI * i as f64 / m;
                    (sinc * (0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos())) as f32
                })
                .collect();
            let sum: f32 = taps.iter().sum();
            taps.iter_mut().for_each(|t| *t /= sum);
            (taps, 0)
        };
        Decimator { factor: factor.max(1), taps, skip, hist: vec![0.0; Decimator::HISTORY + frame] }
    }

    /// One frame of a lane into `out` (`input.len() / factor` samples)
    fn process(&mut self, input: &[f32], out: &mut [i16]) {
        let h = Decimator::HISTORY;
        self.hist[h..h + input.len()].copy_from_slice(input);
        for (m, o) in out.iter_mut().enumerate() {
            let newest = h + m * self.factor + self.factor - 1 - self.skip;
            let acc: f32 = self.taps.iter().enumerate().map(|(j, t)| t * self.hist[newest - j]).sum();
            *o = to_i16(acc);
        }
        self.hist.copy_within(input.len()..input.len() + h, 0);
    }

    fn reset(&mut self) {
        self.hist.fill(0.0);
    }
}

/// One LC3 frame being filled, and its encoding into a set
struct FrameEncoder {
    layout: SduLayout,
    encoders: Vec<Lc3ChannelEncoder>,
    /// Per channel, when the stream mixes rates: the decimation of a
    /// lower-rate channel, or the same delay for one at the top rate
    rates: Vec<Option<Decimator>>,
    /// Per lane, the frame's samples
    lanes: [Vec<f32>; LANES],
    /// A mono channel's frame (the lanes' left and right)
    mono: Vec<f32>,
    fill: usize,
    pcm16: Vec<i16>,
    sets: u64,
    errors: u64,
    clock: crate::EncodeClock,
    /// An earbud is left alone while the other one of its set is gone:
    /// it plays what `channels` says for that
    alone: Arc<AtomicBool>,
    /// The device's channel settings (swapped, an earbud alone)
    channels: crate::channels::ChannelsHandle,
    /// A stream to a device: [`set_side_delay`]
    side_delay: Option<SideDelay>,
    /// A vendor codec's captured frames in place of the encoders
    replay: Option<le_audio::replay::ReplayCursor>,
    /// Game Mode (experimental): one encoder per channel slot, each a
    /// joint-stereo frame of its sides or an earbud's one-channel frame
    game: Vec<crate::game::Encoder>,
}

/// The audio of an output that plays `source` (`mono`: the mono mix,
/// filled by the caller)
fn lane_of<'a>(lanes: &'a [Vec<f32>; LANES], mono: &'a [f32], source: ChannelSource) -> &'a [f32] {
    let [l, r, rl, rr, c, sub] = lanes;
    match source {
        ChannelSource::Left => l,
        ChannelSource::Right => r,
        ChannelSource::RearLeft | ChannelSource::SubLeft => rl,
        ChannelSource::RearRight | ChannelSource::SubRight => rr,
        ChannelSource::Center => c,
        ChannelSource::SubMono => sub,
        ChannelSource::Mono => mono,
    }
}

/// Extra delay of the left and the right channel (µs), streams to a device
/// only (Developer, game_codec.json): measures how far apart the earbuds
/// of a headset play
static SIDE_DELAY_US: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

/// The running stream's own shift between its channels (us): positive, the
/// left one later. See [`set_channel_shift`]
static CHANNEL_SHIFT_US: AtomicI32 = AtomicI32::new(0);

/// The largest [`set_channel_shift`], either way
pub const CHANNEL_SHIFT_MAX_US: i32 = 100_000;

/// Delays one channel of the stream that plays (positive: the left one,
/// negative: the right one), for earbuds that start out of step. A
/// correction by ear for this stream only: how far apart they play differs
/// from one stream to the next, so whoever sets one up starts at 0.
pub fn set_channel_shift(us: i32) -> i32 {
    let us = us.clamp(-CHANNEL_SHIFT_MAX_US, CHANNEL_SHIFT_MAX_US);
    CHANNEL_SHIFT_US.store(us, Ordering::Relaxed);
    us
}

/// [`set_channel_shift`]'s value
pub fn channel_shift() -> i32 {
    CHANNEL_SHIFT_US.load(Ordering::Relaxed)
}

/// Both channels of the stream to a device play their mix: with the same
/// sound on both sides the centre is easy to hear while the shift is set.
/// As [`set_channel_shift`], not a setting
static MONO: AtomicBool = AtomicBool::new(false);

/// Both channels play the mix of the two (before the shift), or their own
/// again; followed while a stream runs
pub fn set_mono(on: bool) {
    MONO.store(on, Ordering::Relaxed);
}

/// [`set_mono`]'s value
pub fn mono() -> bool {
    MONO.load(Ordering::Relaxed)
}

/// Speech played on one output in place of its audio: an Auracast
/// receiver says the channel it plays ([`announce`])
struct Announce {
    source: ChannelSource,
    samples: Arc<Vec<i16>>,
    rate: u32,
    /// The SDU set it started at (the first one encoded after it came)
    started: Option<u64>,
}

/// The speech asked for and the outputs of the stream that runs: a stream
/// that starts or stops drops what is left, so the next one never plays it
struct Announcements {
    list: Vec<Announce>,
    outputs: Vec<ChannelSource>,
}

impl Announcements {
    const fn new() -> Announcements {
        Announcements { list: Vec::new(), outputs: Vec::new() }
    }

    /// A stream started with these outputs (none: it stopped)
    fn set_outputs(&mut self, outputs: Vec<ChannelSource>) {
        self.list.clear();
        self.outputs = outputs;
    }

    /// False when the stream that runs has no output for `source`
    fn add(&mut self, source: ChannelSource, samples: Vec<i16>, rate: u32) -> bool {
        if samples.is_empty() || rate == 0 || !self.outputs.contains(&source) {
            return false;
        }
        self.list.retain(|a| a.source != source);
        self.list.push(Announce { source, samples: Arc::new(samples), rate, started: None });
        true
    }

    /// The speech for `source` over `pcm` (one frame at `out_rate`) in SDU
    /// set `set`; false when none plays there
    fn overlay(&mut self, source: ChannelSource, set: u64, pcm: &mut [i16], out_rate: u32) -> bool {
        if out_rate == 0 {
            return false;
        }
        let Some(a) = self.list.iter_mut().find(|a| a.source == source) else { return false };
        let start = *a.started.get_or_insert(set);
        let n = pcm.len() as u64;
        let step = f64::from(a.rate) / f64::from(out_rate);
        let first = (set.saturating_sub(start) * n) as f64;
        let mut played = false;
        for (i, s) in pcm.iter_mut().enumerate() {
            let at = ((first + i as f64) * step) as usize;
            *s = a.samples.get(at).copied().unwrap_or(0);
            played |= at < a.samples.len();
        }
        if !played {
            self.list.retain(|x| x.source != source);
        }
        played
    }
}

static ANNOUNCES: Mutex<Announcements> = Mutex::new(Announcements::new());
/// Any speech in [`ANNOUNCES`]: the encode thread looks at it only then
static ANNOUNCING: AtomicBool = AtomicBool::new(false);

/// The outputs of the LE stream that starts (empty: it stopped); speech
/// still waiting is dropped
fn set_announce_outputs(outputs: Vec<ChannelSource>) {
    let mut a = ANNOUNCES.lock().unwrap_or_else(|e| e.into_inner());
    a.set_outputs(outputs);
    ANNOUNCING.store(false, Ordering::Release);
}

/// Plays `samples` (mono, `rate` Hz) once on the outputs of `source` of the
/// stream that runs, in place of their audio; one asked again for the same
/// output starts over. False when no stream runs with that output
pub fn announce(source: ChannelSource, samples: Vec<i16>, rate: u32) -> bool {
    let mut a = ANNOUNCES.lock().unwrap_or_else(|e| e.into_inner());
    let added = a.add(source, samples, rate);
    if added {
        ANNOUNCING.store(true, Ordering::Release);
    }
    added
}

/// [`Announcements::overlay`] on [`ANNOUNCES`]
fn overlay_announce(source: ChannelSource, set: u64, pcm: &mut [i16], out_rate: u32) -> bool {
    if !ANNOUNCING.load(Ordering::Acquire) {
        return false;
    }
    // Never waits on the encode thread: a frame without it is fine
    let Ok(mut a) = ANNOUNCES.try_lock() else { return false };
    let played = a.overlay(source, set, pcm, out_rate);
    if !played {
        ANNOUNCING.store(!a.list.is_empty(), Ordering::Release);
    }
    played
}

/// What a channel shift delays: the left and the right channel (us)
fn shift_delays(us: i32) -> [u32; 2] {
    [us.max(0).unsigned_abs(), us.min(0).unsigned_abs()]
}

/// The longest delay of [`set_side_delay`]
pub const SIDE_DELAY_MAX_US: u32 = 60_000;

/// Delays the left and the right channel of the streams to a device,
/// followed while a stream runs
pub fn set_side_delay(left_us: u32, right_us: u32) {
    SIDE_DELAY_US[0].store(left_us.min(SIDE_DELAY_MAX_US), Ordering::Relaxed);
    SIDE_DELAY_US[1].store(right_us.min(SIDE_DELAY_MAX_US), Ordering::Relaxed);
}

/// The delay lines of [`set_side_delay`], at the codec's rate
struct SideDelay {
    rate: u32,
    lines: [Vec<f32>; 2],
    at: usize,
    samples: [usize; 2],
    mono: bool,
}

impl SideDelay {
    fn new(rate: u32) -> SideDelay {
        // Both at their longest
        let us = SIDE_DELAY_MAX_US + CHANNEL_SHIFT_MAX_US.unsigned_abs();
        let n = (u64::from(rate) * u64::from(us) / 1_000_000) as usize + 1;
        SideDelay { rate, lines: std::array::from_fn(|_| vec![0.0; n]), at: 0, samples: [0; 2], mono: false }
    }

    /// Takes the settings (once a frame)
    fn refresh(&mut self) {
        self.mono = mono();
        let shift = shift_delays(channel_shift());
        for ((n, us), shift) in self.samples.iter_mut().zip(&SIDE_DELAY_US).zip(shift) {
            let us = us.load(Ordering::Relaxed) + shift;
            *n = (u64::from(us) * u64::from(self.rate) / 1_000_000) as usize;
        }
    }

    #[inline]
    fn apply(&mut self, s: &[f32; LANES]) -> [f32; LANES] {
        let mut out = *s;
        let len = self.lines[0].len();
        let mix = (s[0] + s[1]) * 0.5;
        for (side, line) in self.lines.iter_mut().enumerate() {
            line[self.at] = if self.mono { mix } else { s[side] };
            out[side] = line[(self.at + len - self.samples[side]) % len];
        }
        self.at = (self.at + 1) % len;
        out
    }

    fn reset(&mut self) {
        self.lines.iter_mut().for_each(|l| l.fill(0.0));
    }
}

impl FrameEncoder {
    #[inline]
    fn add(&mut self, s: &[f32; LANES], sink: &dyn SduSink) {
        let delayed;
        let s = match self.side_delay.as_mut() {
            Some(d) => {
                if self.fill == 0 {
                    d.refresh();
                }
                delayed = d.apply(s);
                &delayed
            }
            None => s,
        };
        for (lane, &x) in self.lanes.iter_mut().zip(s) {
            lane[self.fill] = x;
        }
        self.fill += 1;
        if self.fill == self.layout.frame_samples {
            self.fill = 0;
            self.encode_frame(sink);
        }
    }

    fn encode_frame(&mut self, sink: &dyn SduSink) {
        let mut set = match sink.spare() {
            Some(s) if self.layout.fits(&s) => s,
            _ => self.layout.empty_set(),
        };
        let started = Instant::now();
        if let Some(r) = self.replay.as_mut() {
            for slot in &self.layout.channels {
                let octets = usize::from(slot.params.octets);
                let out = &mut set[slot.cis][slot.offset..slot.offset + octets];
                // Left: the first file, right: the second
                let frame = r.frame(usize::from(slot.allocation & LOCATION_FRONT_RIGHT != 0));
                let n = frame.len().min(octets);
                out[..n].copy_from_slice(&frame[..n]);
                out[n..].fill(0);
            }
            r.advance();
            self.clock.add(started.elapsed(), u64::from(self.layout.params.frame_us) * 1000);
            self.sets += 1;
            sink.push(set);
            return;
        }
        if !self.game.is_empty() {
            let ns = self.layout.frame_samples;
            let alone = self.alone.load(Ordering::Relaxed);
            let channels = self.channels.get();
            let Self { layout, lanes, mono, game, .. } = self;
            for (m, (&l, &r)) in mono.iter_mut().zip(lanes[0].iter().zip(&lanes[1])) {
                *m = 0.5 * (l + r);
            }
            for (slot, enc) in layout.channels.iter().zip(game.iter_mut()) {
                // Both locations: left and right; one side: its audio on both
                let both = slot.allocation & (LOCATION_FRONT_LEFT | LOCATION_FRONT_RIGHT)
                    == LOCATION_FRONT_LEFT | LOCATION_FRONT_RIGHT;
                let (left, right) = if both {
                    (channels.source(ChannelSource::Left, alone), channels.source(ChannelSource::Right, alone))
                } else {
                    let s = channels.source(slot.source, alone);
                    (s, s)
                };
                let octets = usize::from(slot.params.octets);
                let out = &mut set[slot.cis][slot.offset..slot.offset + octets];
                enc.encode(&lane_of(lanes, mono, left)[..ns], &lane_of(lanes, mono, right)[..ns], out);
            }
            self.clock.add(started.elapsed(), u64::from(self.layout.params.frame_us) * 1000);
            self.sets += 1;
            sink.push(set);
            return;
        }
        let ns = self.layout.frame_samples;
        let alone = self.alone.load(Ordering::Relaxed);
        let channels = self.channels.get();
        let Self { layout, encoders, rates, lanes, mono, pcm16, errors, sets, .. } = self;
        for ((slot, enc), rate) in layout.channels.iter().zip(encoders.iter_mut()).zip(rates.iter_mut()) {
            let [l, r, rl, rr, c, sub] = &*lanes;
            let source = channels.source(slot.source, alone);
            let lane: &[f32] = match source {
                ChannelSource::Left => l,
                ChannelSource::Right => r,
                ChannelSource::RearLeft => rl,
                ChannelSource::RearRight => rr,
                // The 2.1 broadcast's subwoofer: the mixer's third and
                // fourth outputs
                ChannelSource::SubLeft => rl,
                ChannelSource::SubRight => rr,
                // 3.1, 5.1: the centre on the fifth output; a mono
                // subwoofer (2.1, 3.1, 5.1) on the sixth
                ChannelSource::Center => c,
                ChannelSource::SubMono => sub,
                ChannelSource::Mono => {
                    for (m, (&l, &r)) in mono.iter_mut().zip(l.iter().zip(r)) {
                        *m = 0.5 * (l + r);
                    }
                    mono
                }
            };
            let pcm = &mut pcm16[..ns / slot.decimate];
            match rate {
                Some(d) => d.process(&lane[..ns], pcm),
                None => pcm.iter_mut().zip(lane).for_each(|(s, &x)| *s = to_i16(x)),
            }
            overlay_announce(slot.source, *sets, pcm, slot.params.sample_rate);
            let octets = usize::from(slot.params.octets);
            let out = &mut set[slot.cis][slot.offset..slot.offset + octets];
            if let Err(e) = enc.encode(pcm, out) {
                encode_error(errors, e);
                out.fill(0);
            }
        }
        self.clock.add(started.elapsed(), u64::from(self.layout.params.frame_us) * 1000);
        self.sets += 1;
        tracing::trace!("LE encode thread: SDU set {} ({} SDUs)", self.sets, set.len());
        sink.push(set);
    }
}

#[cold]
fn encode_error(errors: &mut u64, e: Lc3Error) {
    *errors += 1;
    if *errors == 1 || errors.is_multiple_of(1000) {
        tracing::error!("LE encode thread: {e} ({errors} errors)");
    }
}

/// Downmix, resampling and LC3 encoding of a stream (no thread; the LE
/// encode thread drives it, tests call it directly)
pub struct LeEncoder {
    input: InputFormat,
    mix: Mix,
    /// The source's speakers (dwChannelMask; 0: the usual ones)
    mask: u32,
    /// The broadcast mixer, instead of `mix`, with delays and polarity
    mixer: Option<crate::mix::Mixer>,
    /// A broadcast without a matrix: the fronts' EQ and width after the
    /// downmix
    stereo: Option<crate::mix::StereoPost>,
    resampler: LinearResampler,
    frame: FrameEncoder,
    /// The playback EQ (at the capture rate, after the downmix), and room
    /// for a block of stereo audio for it
    eq: Option<crate::eq::EqProcessor>,
    eq_buf: Vec<f32>,
    eq_was_on: bool,
    /// Crossfeed (before the EQ), for a stereo stream to a device only
    xf: Option<crate::crossfeed::CrossfeedProcessor>,
    xf_was_on: bool,
    /// The mixer's equalizers of the outputs were on (for the log)
    out_eq_was_on: bool,
    /// The broadcast's volume, last before resampling; None: none
    gain: Option<crate::gain::GainRamp>,
    /// A round's copy for Developer > Measurements (grown once while used)
    measured: Vec<u8>,
}

impl LeEncoder {
    /// Encoders for the plan's channels, for audio arriving in `input`
    pub fn new(plan: &StreamPlan, input: InputFormat) -> Result<LeEncoder, String> {
        if input.channels == 0 || input.sample_rate == 0 {
            return Err(format!("capture format {} Hz, {} channels", input.sample_rate, input.channels));
        }
        let layout = SduLayout::from_plan(plan)?;
        let mut game = Vec::new();
        let replay = match plan.preset.vendor {
            Some(v) => match le_audio::replay::get() {
                None if v.is_game() => {
                    game = layout.channels.iter().filter_map(|_| crate::game::encoder(v.joint_stereo)).collect();
                    if game.is_empty() {
                        return Err(format!("LE Audio: no {} encoder in this build (le-game-codec feature)", v.name));
                    }
                    tracing::warn!(
                        "LE Audio: {} encoder (experimental: written from observed frames), {} octets per {} us",
                        v.name,
                        layout.params.octets,
                        layout.params.frame_us
                    );
                    None
                }
                None => return Err(format!("LE Audio: no {} encoder (only a developer replay: --le-replay)", v.name)),
                Some(r) => {
                    tracing::info!(
                        "LE Audio: {} replay of {} captured frames per channel ({} channel file(s)) in place of an encoder",
                        v.name,
                        r.channels.first().map_or(0, |c| c.len()),
                        r.channels.len()
                    );
                    Some(le_audio::replay::ReplayCursor::new(r))
                }
            },
            None => None,
        };
        let encoders = if plan.preset.vendor.is_some() {
            Vec::new()
        } else {
            layout
                .channels
                .iter()
                .map(|slot| Lc3ChannelEncoder::new(slot.params))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| {
                    format!(
                        "LE Audio: LC3 encoder configuration failed ({} Hz, {} octets): {e}",
                        layout.params.sample_rate, layout.params.octets
                    )
                })?
        };
        let ns = layout.frame_samples;
        let rate = layout.params.sample_rate;
        tracing::info!(
            "LE Audio: LC3 encoders ready: {rate} Hz, {} us frames ({ns} samples), {} octets, {} channel(s)",
            layout.params.frame_us,
            layout.params.octets,
            layout.channels.len()
        );
        if input.sample_rate != rate {
            tracing::info!("LE Audio: capture at {} Hz, LC3 at {rate} Hz (resampling)", input.sample_rate);
        }
        // Mixed rates: the lower-rate channels decimated, the others
        // delayed as much, so all stay in step
        let mixed = layout.channels.iter().any(|s| s.decimate > 1);
        let rates: Vec<Option<Decimator>> =
            layout.channels.iter().map(|s| mixed.then(|| Decimator::new(s.decimate, ns))).collect();
        if mixed {
            tracing::info!(
                "LE Audio: channels at {:?} Hz (decimated from {rate} Hz, {:.2} ms filter delay on all)",
                layout.channels.iter().map(|s| s.params.sample_rate).collect::<Vec<_>>(),
                Decimator::DELAY as f64 * 1000.0 / f64::from(rate)
            );
        }
        tracing::debug!(
            "LE Audio: input {:?}, {}, SDU lengths {:?} (plan cis ids {:?})",
            input,
            match input.channels {
                1 => "mono on both sides",
                2 => "stereo",
                _ => "downmixed to stereo (ITU-R BS.775)",
            },
            layout.sdu_lens,
            plan.cis.iter().map(|c| c.cis_id).collect::<Vec<_>>()
        );
        for ch in &layout.channels {
            tracing::debug!(
                "LE Audio: channel {:?} -> CIS #{} offset {}, location 0x{:08x}",
                ch.source,
                ch.cis,
                ch.offset,
                ch.allocation
            );
        }
        // The speakers one by one when the plan has rear channels; the
        // source's mask comes with [`LeEncoder::with_channel_mask`]
        let mix = if layout.channels.iter().any(|c| c.source.is_third_lane_on()) {
            Mix::Speakers(speaker_matrix(usize::from(input.channels), 0).0)
        } else {
            Mix::Stereo
        };
        Ok(LeEncoder {
            input,
            mix,
            mask: 0,
            mixer: None,
            stereo: None,
            resampler: LinearResampler::new(input.sample_rate, rate),
            frame: FrameEncoder {
                layout,
                encoders,
                rates,
                lanes: std::array::from_fn(|_| vec![0.0; ns]),
                mono: vec![0.0; ns],
                fill: 0,
                pcm16: vec![0; ns],
                sets: 0,
                errors: 0,
                clock: crate::EncodeClock::default(),
                alone: Arc::new(AtomicBool::new(false)),
                channels: crate::channels::ChannelsHandle::default(),
                side_delay: None,
                replay,
                game,
            },
            eq: None,
            eq_buf: Vec::new(),
            eq_was_on: false,
            xf: None,
            xf_was_on: false,
            out_eq_was_on: false,
            measured: Vec::new(),
            gain: None,
        })
    }

    /// The speakers of the input channels (WAVEFORMATEXTENSIBLE
    /// dwChannelMask; 0 = the usual ones of the channel count). Matters only
    /// to a plan with rear channels. Before [`LeEncoder::with_eq`].
    pub fn with_channel_mask(mut self, mask: u32) -> LeEncoder {
        self.mask = mask;
        if let Mix::Speakers(_) = self.mix {
            let channels = usize::from(self.input.channels);
            let (m, rear) = speaker_matrix(channels, mask);
            tracing::info!(
                "LE Audio: speakers of the source (mask 0x{mask:x}, {channels} ch): {:x?}{}",
                &speakers(channels, mask)[..channels.min(MAX_INPUT)],
                if rear { "" } else { "; no rear speakers, the rear channels carry the front" }
            );
            self.mix = Mix::Speakers(m);
        }
        self
    }

    /// The matrix mixer of `handle` (the broadcast's, the earbuds') instead
    /// of the fixed downmix / speaker matrix: its matrix, delays and
    /// polarity, followed while the stream runs. After
    /// [`LeEncoder::with_channel_mask`].
    pub fn with_mixer(mut self, handle: crate::mix::MixHandle) -> LeEncoder {
        use crate::mix::Outputs;
        let speakers = matches!(self.mix, Mix::Speakers(_));
        let outputs = handle.outputs(self.frame.layout.channels.iter().map(|c| c.source), speakers);
        let channels = usize::from(self.input.channels);
        tracing::info!(
            "LE Audio: matrix mixer: {channels} ch (mask 0x{:x}), {}",
            self.mask,
            match outputs {
                Outputs::Front => "2 outputs",
                Outputs::Rear => "4 outputs",
                Outputs::Sub => "2.1 (the subwoofer's left and right on outputs 3 and 4)",
                Outputs::SubMono => "2.1 (a mono subwoofer on output 6)",
                Outputs::Center => "3.1 (the centre on output 5, a mono subwoofer on output 6)",
                Outputs::Surround => "5.1 (front, rear, the centre on output 5, a mono subwoofer on output 6)",
            }
        );
        self.mixer = Some(crate::mix::Mixer::new(handle, channels, self.mask, outputs, self.input.sample_rate));
        // Room for a block of lanes, for the outputs' equalizers
        self.eq_buf = vec![0.0; self.mix.lanes() * EQ_BLOCK];
        self
    }

    /// A broadcast without a matrix (stereo, mono, split): the fronts' EQ
    /// and stereo width of `handle` after the fixed downmix (no width for a
    /// mono broadcast). Not with a matrix mixer or rear lanes.
    pub fn with_stereo_post(mut self, handle: crate::mix::MixHandle) -> LeEncoder {
        if self.mixer.is_some() || self.mix.lanes() != 2 {
            return self;
        }
        let mono = self.frame.layout.channels.iter().all(|c| c.source == ChannelSource::Mono);
        tracing::info!("LE Audio: the broadcast's EQ{} after the downmix", if mono { "" } else { " and stereo width" });
        self.stereo = Some(crate::mix::StereoPost::new(handle, self.input.sample_rate, !mono));
        self.eq_buf = vec![0.0; 2 * EQ_BLOCK];
        self
    }

    /// The playback EQ of `handle` applied to the audio, while it is on
    pub fn with_eq(mut self, handle: crate::eq::EqHandle) -> LeEncoder {
        let lanes = self.mix.lanes();
        self.eq = Some(crate::eq::EqProcessor::new(handle, self.input.sample_rate, lanes));
        self.eq_buf = vec![0.0; lanes * EQ_BLOCK];
        self
    }

    /// The crossfeed of `handle` applied to the audio while it is on, if
    /// the stream is stereo: after the matrix mixer when it has two outputs
    /// (the earbuds'), none for the broadcast mixer's speakers
    pub fn with_crossfeed(mut self, handle: crate::crossfeed::CrossfeedHandle) -> LeEncoder {
        let lanes = self.mix.lanes();
        let two = self.mixer.as_ref().is_none_or(|m| m.outputs() == crate::mix::Outputs::Front);
        if lanes == 2 && two {
            self.xf = Some(crate::crossfeed::CrossfeedProcessor::new(handle, self.input.sample_rate));
            self.eq_buf = vec![0.0; lanes * EQ_BLOCK];
        }
        self
    }

    /// The device's channel settings of `handle` (swapped, what an earbud
    /// alone plays), followed while the stream runs
    pub fn with_channels(mut self, handle: crate::channels::ChannelsHandle) -> LeEncoder {
        let c = handle.get();
        tracing::info!(
            "LE Audio: channels {}, an earbud alone plays {}",
            if c.swap { "swapped" } else { "as they are" },
            c.alone.key()
        );
        self.frame.channels = handle;
        let rate = self.frame.layout.channels.iter().map(|c| c.params.sample_rate).max().unwrap_or(48000);
        self.frame.side_delay = Some(SideDelay::new(rate));
        self
    }

    /// The volume of `handle` applied to the audio (the broadcast's),
    /// followed while the stream runs
    pub fn with_gain(mut self, handle: crate::gain::GainHandle) -> LeEncoder {
        tracing::info!("LE Audio: broadcast volume, gain {:.3} now", handle.get());
        self.gain = Some(crate::gain::GainRamp::new(handle, self.input.sample_rate));
        self
    }

    pub fn layout(&self) -> &SduLayout {
        &self.frame.layout
    }

    /// An earbud is left alone (true: it plays what the channel settings
    /// say for that) or not any more; [`LePipeline::set_alone`] for a
    /// running pipeline
    pub fn set_alone(&self, on: bool) {
        self.frame.alone.store(on, Ordering::Relaxed);
    }

    /// SDU sets encoded so far
    pub fn sets_encoded(&self) -> u64 {
        self.frame.sets
    }

    /// Captured audio (whole frames of the input format): every LC3 frame
    /// it completes goes to `sink` as one SDU set
    pub fn push(&mut self, raw: &[u8], sink: &dyn SduSink) {
        self.resampler.set_pacing(sink.pacing_ppm());
        let in_ch = usize::from(self.input.channels);
        let t = self.input.sample;
        // Developer > Measurements: the source's channel options, the
        // spectrum (a copy, in a buffer kept for it)
        let mut measured = std::mem::take(&mut self.measured);
        let raw = if crate::measure::active() {
            measured.clear();
            measured.extend_from_slice(raw);
            crate::measure::process(&mut measured, t, in_ch, self.input.sample_rate);
            &measured[..]
        } else {
            raw
        };
        let used = in_ch.min(MAX_INPUT);
        let mut ch = [0.0f32; MAX_INPUT];
        let frames = raw.len() / (in_ch * t.bytes());
        let eq_on = self.eq.as_mut().is_some_and(crate::eq::EqProcessor::active);
        if eq_on != self.eq_was_on {
            self.eq_was_on = eq_on;
            tracing::debug!("LE encode thread: EQ {}", if eq_on { "on" } else { "off" });
        }
        let xf_on = self.xf.as_mut().is_some_and(crate::crossfeed::CrossfeedProcessor::active);
        if xf_on != self.xf_was_on {
            self.xf_was_on = xf_on;
            tracing::debug!("LE encode thread: crossfeed {}", if xf_on { "on" } else { "off" });
        }
        if let Some(m) = self.mixer.as_mut() {
            m.refresh();
        }
        if let Some(p) = self.stereo.as_mut() {
            p.refresh();
        }
        // The broadcast's equalizers of its outputs (the mixer's, or the
        // fronts' without a matrix)
        let out_eq_on = self.mixer.as_mut().is_some_and(crate::mix::Mixer::eq_active)
            || self.stereo.as_mut().is_some_and(crate::mix::StereoPost::eq_active);
        if out_eq_on != self.out_eq_was_on {
            self.out_eq_was_on = out_eq_on;
            tracing::debug!("LE encode thread: the outputs' EQ {}", if out_eq_on { "on" } else { "off" });
        }
        if let Some(g) = self.gain.as_mut() {
            g.refresh();
        }
        let Self { mix, mixer, stereo, resampler, frame, eq, eq_buf, xf, gain, .. } = self;
        let lanes = mix.lanes();
        if eq_on || xf_on || out_eq_on {
            // In blocks: mixed to the lanes, through the crossfeed and
            // the EQs, then resampled
            let mut f0 = 0;
            while f0 < frames {
                let n = (frames - f0).min(EQ_BLOCK);
                for (i, out) in eq_buf[..lanes * n].chunks_exact_mut(lanes).enumerate() {
                    for (c, v) in ch[..used].iter_mut().enumerate() {
                        *v = input_sample(raw, (f0 + i) * in_ch + c, t);
                    }
                    let s = match mixer {
                        Some(m) => m.apply(&ch[..used]),
                        None => mix.apply(&ch[..used]),
                    };
                    out.copy_from_slice(&s[..lanes]);
                }
                if let Some(xf) = xf.as_mut().filter(|_| xf_on) {
                    xf.process(&mut eq_buf[..lanes * n]);
                }
                if let Some(eq) = eq.as_mut().filter(|_| eq_on) {
                    eq.process(&mut eq_buf[..lanes * n]);
                }
                if let Some(m) = mixer.as_mut().filter(|_| out_eq_on) {
                    m.eq_block(&mut eq_buf[..lanes * n], lanes);
                }
                if let Some(p) = stereo.as_mut().filter(|_| out_eq_on) {
                    p.eq_block(&mut eq_buf[..lanes * n]);
                }
                for s in eq_buf[..lanes * n].chunks_exact(lanes) {
                    let mut all = [0.0; LANES];
                    all[..lanes].copy_from_slice(s);
                    if let Some(m) = mixer.as_mut() {
                        m.post(&mut all);
                    }
                    if let Some(p) = stereo.as_mut() {
                        p.post(&mut all);
                    }
                    if let Some(g) = gain.as_mut() {
                        g.apply(&mut all);
                    }
                    if let Some(m) = mixer.as_mut() {
                        m.limit(&mut all);
                    }
                    resampler.process_lanes(&all, &mut |s| frame.add(s, sink));
                }
                f0 += n;
            }
        } else {
            for f in 0..frames {
                for (c, v) in ch[..used].iter_mut().enumerate() {
                    *v = input_sample(raw, f * in_ch + c, t);
                }
                let mut s = match mixer.as_mut() {
                    Some(m) => {
                        let mut s = m.apply(&ch[..used]);
                        m.post(&mut s);
                        s
                    }
                    None => mix.apply(&ch[..used]),
                };
                if let Some(p) = stereo.as_mut() {
                    p.post(&mut s);
                }
                if let Some(g) = gain.as_mut() {
                    g.apply(&mut s);
                }
                if let Some(m) = mixer.as_mut() {
                    m.limit(&mut s);
                }
                resampler.process_lanes(&s, &mut |s| frame.add(s, sink));
            }
        }
        self.measured = measured;
    }

    /// Drops the partly filled frame and the resampler's history (buffered
    /// audio of an old stream)
    pub fn reset(&mut self) {
        self.frame.fill = 0;
        if let Some(d) = self.frame.side_delay.as_mut() {
            d.reset();
        }
        self.frame.rates.iter_mut().flatten().for_each(Decimator::reset);
        self.resampler.reset();
        if let Some(m) = self.mixer.as_mut() {
            m.reset();
        }
        if let Some(p) = self.stereo.as_mut() {
            p.reset();
        }
        if let Some(g) = self.gain.as_mut() {
            g.reset();
        }
    }
}

/// Setup of the LE encode thread
pub struct LePipelineConfig {
    /// The stream (preset and CIS / channel layout)
    pub plan: StreamPlan,
    pub input: InputFormat,
    /// The speakers of the input channels (dwChannelMask; 0 = the usual
    /// ones of the channel count)
    pub channel_mask: u32,
    /// The broadcast mixer (Auracast); None: the fixed downmix / speakers
    pub mix: Option<crate::mix::MixHandle>,
    /// A broadcast without a matrix: its settings' fronts' EQ and width
    /// after the downmix (see [`LeEncoder::with_stereo_post`])
    pub stereo_post: Option<crate::mix::MixHandle>,
    pub buffer: BufferPreset,
    /// The playback EQ, applied before encoding while it is on; None: none
    pub media_eq: Option<crate::eq::EqHandle>,
    /// Crossfeed, before the EQ, while it is on and the stream is stereo;
    /// None: none
    pub crossfeed: Option<crate::crossfeed::CrossfeedHandle>,
    /// The broadcast's volume (Auracast); None: the audio as it comes
    pub gain: Option<crate::gain::GainHandle>,
    /// The device's channel settings (a stream to a device); None: as
    /// planned, an earbud alone gets the mono mix
    pub channels: Option<crate::channels::ChannelsHandle>,
}

/// A running LE encode thread
pub struct LePipeline {
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
    layout: SduLayout,
    alone: Arc<AtomicBool>,
}

impl LePipeline {
    /// Starts the LE encode thread; feed it through the returned
    /// [`CaptureInput`] as the A2DP pipeline
    pub fn start(
        config: LePipelineConfig,
        sink: impl SduSink,
        stats: Arc<LinkStats>,
    ) -> Result<(LePipeline, CaptureInput), String> {
        let LePipelineConfig {
            plan,
            input,
            channel_mask,
            mix,
            stereo_post,
            buffer,
            media_eq,
            crossfeed,
            gain,
            channels,
        } = config;
        let mut encoder = LeEncoder::new(&plan, input)?.with_channel_mask(channel_mask);
        if let Some(h) = mix {
            encoder = encoder.with_mixer(h);
        }
        if let Some(h) = stereo_post {
            encoder = encoder.with_stereo_post(h);
        }
        if let Some(h) = media_eq {
            encoder = encoder.with_eq(h);
        }
        if let Some(h) = crossfeed {
            encoder = encoder.with_crossfeed(h);
        }
        if let Some(h) = gain {
            encoder = encoder.with_gain(h);
        }
        if let Some(h) = channels {
            encoder = encoder.with_channels(h);
        }
        let layout = encoder.layout().clone();
        set_announce_outputs(layout.channels.iter().map(|c| c.source).collect());
        let alone = encoder.frame.alone.clone();
        let ring = buffer.ring_bytes(&input);
        tracing::debug!(
            "LE pipeline: start, buffer {buffer:?}: capture ring {ring} bytes ({} ms)",
            (ring / input.frame_bytes().max(1)) as u64 * 1000 / u64::from(input.sample_rate.max(1))
        );
        let (producer, consumer) = rtrb::RingBuffer::new(ring);
        let control = Control::new();
        let thread = {
            let control = control.clone();
            let stats = stats.clone();
            std::thread::Builder::new()
                .name("le-encode".into())
                .spawn(move || le_encode_thread(encoder, consumer, sink, &stats, &control))
                .map_err(|e| format!("spawning the LE encode thread: {e}"))?
        };
        let capture = CaptureInput {
            producer,
            encode_thread: thread.thread().clone(),
            stats,
            control: control.clone(),
            frame_bytes: input.frame_bytes(),
        };
        Ok((LePipeline { control, thread: Some(thread), layout, alone }, capture))
    }

    pub fn layout(&self) -> &SduLayout {
        &self.layout
    }

    /// An earbud is left alone (true: the other one of its set went away;
    /// it plays what the channel settings say for that) or not any more
    /// (false), from the next frame on
    pub fn set_alone(&self, on: bool) {
        if self.alone.swap(on, Ordering::Relaxed) != on {
            tracing::info!(
                "LE pipeline: {}",
                if on { "an earbud alone: its channel as set" } else { "the planned channels again" }
            );
        }
    }

    /// Drops audio buffered for the old stream (after the stream was set up
    /// again)
    pub fn reset(&self) {
        tracing::debug!("LE pipeline: reset requested");
        self.control.reset.store(true, Ordering::Release);
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }

    /// Stops and joins the encode thread
    pub fn stop(mut self) {
        self.stop_thread();
    }

    fn stop_thread(&mut self) {
        if let Some(t) = self.thread.take() {
            self.control.stop.store(true, Ordering::Release);
            t.thread().unpark();
            let _ = t.join();
            set_announce_outputs(Vec::new());
        }
    }
}

impl Drop for LePipeline {
    fn drop(&mut self) {
        self.stop_thread();
    }
}

fn le_encode_thread(
    mut encoder: LeEncoder,
    mut ring: rtrb::Consumer<u8>,
    sink: impl SduSink,
    stats: &LinkStats,
    control: &Control,
) {
    let _priority = crate::thread_priority();
    let frame_bytes = encoder.input.frame_bytes();
    // ~10 ms rounds, at least 128 frames (as the A2DP encode thread)
    let round_frames = (encoder.input.sample_rate as usize / 100).max(128);
    let mut read_buf = vec![0u8; round_frames * frame_bytes];
    let mut overflow_report = Instant::now();
    tracing::debug!(
        "LE encode thread: running, rounds of {round_frames} frames, priority hook {}",
        _priority.is_some()
    );
    // Debug summary window: start, rounds, frames, rounds behind, sets
    // encoded and errors at its start
    let mut window = (Instant::now(), 0u64, 0u64, 0u64, encoder.frame.sets, encoder.frame.errors);
    while !control.stop.load(Ordering::Acquire) {
        if control.reset.swap(false, Ordering::AcqRel) {
            tracing::debug!("LE encode thread: reset, dropping {} buffered bytes", ring.slots());
            let n = ring.slots();
            if let Ok(chunk) = ring.read_chunk(n) {
                chunk.commit_all();
            }
            encoder.reset();
        }
        control.report_overflows("LE encode thread", &mut overflow_report);
        if window.0.elapsed() >= crate::SUMMARY_INTERVAL {
            tracing::debug!(
                "LE encode thread: last {:.1} s: {} rounds, {} frames, {} behind rounds, {} SDU sets, {} encode \
                 errors; {} sets in total",
                window.0.elapsed().as_secs_f64(),
                window.1,
                window.2,
                window.3,
                encoder.frame.sets - window.4,
                encoder.frame.errors - window.5,
                encoder.frame.sets
            );
            window = (Instant::now(), 0, 0, 0, encoder.frame.sets, encoder.frame.errors);
        }
        let available = ring.slots() / frame_bytes;
        if available == 0 {
            std::thread::park_timeout(Duration::from_millis(10));
            continue;
        }
        window.1 += 1;
        window.2 += available.min(round_frames) as u64;
        window.3 += u64::from(available > round_frames);
        let bytes = available.min(round_frames) * frame_bytes;
        if let Ok(chunk) = ring.read_chunk(bytes) {
            let (a, b) = chunk.as_slices();
            read_buf[..a.len()].copy_from_slice(a);
            read_buf[a.len()..bytes].copy_from_slice(b);
            chunk.commit_all();
        }
        encoder.push(&read_buf[..bytes], &sink);
        encoder.frame.clock.flush(stats);
    }
    tracing::debug!(
        "LE encode thread: stopped after {} SDU sets, {} encode errors",
        encoder.frame.sets,
        encoder.frame.errors
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_announcement_plays_once_on_its_output_only() {
        let mut a = Announcements::new();
        a.set_outputs(vec![ChannelSource::Left, ChannelSource::RearRight]);
        // 4 samples at 8 kHz onto 8-sample frames at 16 kHz: each twice
        assert!(a.add(ChannelSource::RearRight, vec![10, 20, 30, 40], 8000));
        let mut other = [7i16; 8];
        assert!(!a.overlay(ChannelSource::Left, 100, &mut other, 16000));
        assert_eq!(other, [7; 8]);
        let mut pcm = [7i16; 8];
        assert!(a.overlay(ChannelSource::RearRight, 100, &mut pcm, 16000));
        assert_eq!(pcm, [10, 10, 20, 20, 30, 30, 40, 40]);
        // Past its end: silence, then gone (the output's audio again)
        let mut pcm = [7i16; 8];
        assert!(!a.overlay(ChannelSource::RearRight, 101, &mut pcm, 16000));
        let mut pcm = [7i16; 8];
        assert!(!a.overlay(ChannelSource::RearRight, 102, &mut pcm, 16000));
        assert_eq!(pcm, [7; 8]);
    }

    #[test]
    fn an_announcement_needs_its_output_and_ends_with_the_stream() {
        let mut a = Announcements::new();
        assert!(!a.add(ChannelSource::Left, vec![1; 4], 8000));
        a.set_outputs(vec![ChannelSource::Left]);
        assert!(!a.add(ChannelSource::Center, vec![1; 4], 8000));
        assert!(a.add(ChannelSource::Left, vec![1; 4], 8000));
        let mut pcm = [7i16; 8];
        assert!(a.overlay(ChannelSource::Left, 500, &mut pcm, 16000));
        // A new stream counts its sets from 0: the old speech is gone
        a.set_outputs(vec![ChannelSource::Left]);
        let mut pcm = [7i16; 8];
        assert!(!a.overlay(ChannelSource::Left, 0, &mut pcm, 16000));
        assert_eq!(pcm, [7; 8]);
    }

    use le_audio::defs::{LOCATION_FRONT_LEFT, LOCATION_FRONT_RIGHT};
    use le_audio::plan::{ChannelPlan, CisPlan};
    use le_audio::presets::StreamPreset;

    pub(crate) fn preset(rate: u32, frame_us: u16, octets: u16) -> StreamPreset {
        StreamPreset {
            name: "test".into(),
            sampling_hz: rate,
            frame_us,
            octets,
            target_latency: 2,
            framing: 0,
            rtn: 2,
            max_transport_latency_ms: 10,
            presentation_delay_us: 40000,
            vendor: None,
        }
    }

    fn cis(id: u8, channels: &[(u32, ChannelSource)]) -> CisPlan {
        CisPlan {
            device_id: u32::from(id),
            ase_id: id,
            cis_id: id,
            acl: 0x40 + u16::from(id),
            cis_handle: 0x60 + u16::from(id),
            channels: channels.iter().map(|&(allocation, source)| ChannelPlan { allocation, source }).collect(),
            source_ase: None,
            preset: None,
        }
    }

    fn plan(preset: StreamPreset, cis: Vec<CisPlan>) -> StreamPlan {
        StreamPlan {
            preset,
            cig_id: 1,
            phy: 2,
            requested_contexts: 4,
            contexts: 4,
            presentation_delay_us: 40000,
            cis,
            source: None,
            source_note: String::new(),
        }
    }

    const L: (u32, ChannelSource) = (LOCATION_FRONT_LEFT, ChannelSource::Left);
    const R: (u32, ChannelSource) = (LOCATION_FRONT_RIGHT, ChannelSource::Right);
    const MONO: (u32, ChannelSource) = (0, ChannelSource::Mono);

    fn f32_bytes(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    #[test]
    fn downmix_mono_stereo_and_surround() {
        assert_eq!(downmix(&[0.25]), (0.25, 0.25));
        assert_eq!(downmix(&[0.25, -0.5]), (0.25, -0.5));
        // 5.1: FL FR FC LFE BL BR
        let (l, r) = downmix(&[0.1, 0.2, 0.3, 0.4, 0.05, 0.06]);
        assert!((l - (0.1 + MINUS_3DB * 0.3 + MINUS_3DB * 0.05 + 0.5 * 0.4)).abs() < 1e-6);
        assert!((r - (0.2 + MINUS_3DB * 0.3 + MINUS_3DB * 0.06 + 0.5 * 0.4)).abs() < 1e-6);
        // 7.1 adds SL / SR to the back channels
        let (l, r) = downmix(&[0.0, 0.0, 0.0, 0.0, 0.1, 0.2, 0.3, 0.4]);
        assert!((l - MINUS_3DB * 0.4).abs() < 1e-6);
        assert!((r - MINUS_3DB * 0.6).abs() < 1e-6);
        // 3.0: FC only
        let (l, r) = downmix(&[0.0, 0.0, 0.5]);
        assert!((l - 0.3535534).abs() < 1e-6 && (r - 0.3535534).abs() < 1e-6);
    }

    /// The PC audio link's downmix by speaker (speaker_layout::stereo_gains)
    /// has this downmix's coefficients: every channel alone, for the layouts
    /// whose speakers sit where this downmix expects them
    #[test]
    fn the_speaker_downmix_matches_this_one() {
        for (channels, mask) in [(1, 0), (2, 0), (2, 0x3), (3, 0x7), (6, 0x3F), (6, 0x60F), (8, 0x63F), (8, 0)] {
            let gains = speaker_layout::stereo_gains(channels, mask);
            for i in 0..channels {
                let mut ch = [0.0f32; 8];
                ch[i] = 0.75;
                let want = downmix(&ch[..channels]);
                let got = speaker_layout::apply(&gains, &ch[..channels]);
                assert!(
                    (want.0 - got.0).abs() < 1e-6 && (want.1 - got.1).abs() < 1e-6,
                    "{channels} ch, mask 0x{mask:x}, channel {i}: {want:?} vs {got:?}"
                );
            }
        }
    }

    #[test]
    fn resample_passthrough_and_linear() {
        let mut rs = LinearResampler::new(48000, 48000);
        let mut out = Vec::new();
        rs.process(0.5, -0.5, &mut |l, r| out.push((l, r)));
        assert_eq!(out, vec![(0.5, -0.5)]);

        // 2:1 up: two outputs per input, between the previous input and
        // this one (positions 0 and 0.5)
        let mut rs = LinearResampler::new(24000, 48000);
        out.clear();
        for x in [1.0, 2.0, 3.0] {
            rs.process(x, -x, &mut |l, r| out.push((l, r)));
        }
        assert_eq!(out, vec![(0.0, 0.0), (0.5, -0.5), (1.0, -1.0), (1.5, -1.5), (2.0, -2.0), (2.5, -2.5)]);

        // 2:1 down: every other input
        let mut rs = LinearResampler::new(96000, 48000);
        out.clear();
        for x in [1.0, 2.0, 3.0, 4.0, 5.0] {
            rs.process(x, x, &mut |l, _| out.push((l, 0.0)));
        }
        assert_eq!(out.iter().map(|o| o.0).collect::<Vec<_>>(), vec![0.0, 2.0, 4.0]);
    }

    #[test]
    fn resample_pacing_tracks_small_clock_drift() {
        for (ppm, expected) in [(150, 480_072usize), (-150, 479_928usize)] {
            let mut rs = LinearResampler::new(48_000, 48_000);
            rs.set_pacing(ppm);
            let mut count = 0usize;
            for _ in 0..480_000 {
                rs.process(0.0, 0.0, &mut |_, _| count += 1);
            }
            assert!(count.abs_diff(expected) <= 2, "{ppm} ppm produced {count} samples");
        }
    }

    #[test]
    fn resample_pacing_switches_continuously_with_shared_stereo_phase() {
        let mut rs = LinearResampler::new(48_000, 48_000);
        let mut out = Vec::with_capacity(480_200);
        let mut frame = 0usize;
        for ppm in [0, 150, -150, 0] {
            rs.set_pacing(ppm);
            for _ in 0..120_000 {
                let left = frame as f32 * 0.25;
                rs.process(left, left + 10_000.0, &mut |l, r| out.push((l, r)));
                frame += 1;
            }
        }

        for &(left, right) in &out {
            assert!((right - left - 10_000.0).abs() < 0.05, "stereo phase diverged: {left}, {right}");
        }
        for pair in out.windows(2) {
            for delta in [pair[1].0 - pair[0].0, pair[1].1 - pair[0].1] {
                assert!((0.1..=0.55).contains(&delta), "ramp discontinuity: {delta}");
            }
        }
    }

    #[test]
    fn resample_pacing_back_at_zero_passes_the_input_through_again() {
        for ppm in [150, -150] {
            let mut rs = LinearResampler::new(48_000, 48_000);
            let mut out = Vec::new();
            let mut frame = 0usize;
            let mut feed = |rs: &mut LinearResampler, out: &mut Vec<f32>, n: usize| {
                for _ in 0..n {
                    let v = frame as f32 * 0.25;
                    rs.process(v, v, &mut |l, _| out.push(l));
                    frame += 1;
                }
            };
            rs.set_pacing(ppm);
            // A third of a sample off the input samples
            feed(&mut rs, &mut out, 2_222);
            assert!(!rs.passthrough());
            rs.set_pacing(0);
            // Half a sample at most, at 50 ppm
            feed(&mut rs, &mut out, 10_100);
            assert!(rs.passthrough(), "{ppm} ppm");
            for pair in out.windows(2) {
                let delta = pair[1] - pair[0];
                assert!((0.24..=0.26).contains(&delta), "{ppm} ppm: step of {delta}");
            }
            // Bit-exact from here on
            let before = out.len();
            feed(&mut rs, &mut out, 100);
            let last = (frame - 1) as f32 * 0.25;
            assert_eq!((out.len() - before, out.last().copied()), (100, Some(last)));
        }
        // Other rates keep interpolating, at their own rate
        let mut rs = LinearResampler::new(44_100, 48_000);
        rs.set_pacing(150);
        rs.set_pacing(0);
        assert!(!rs.passthrough() && !rs.settling);
    }

    #[test]
    fn resample_44100_to_48000_keeps_the_rate_and_the_tone() {
        let mut rs = LinearResampler::new(44100, 48000);
        let mut out = Vec::new();
        for n in 0..44100 {
            let x = (std::f64::consts::TAU * 1000.0 * n as f64 / 44100.0).sin() as f32 * 0.5;
            rs.process(x, x, &mut |l, _| out.push(l));
        }
        assert!((47999..=48001).contains(&out.len()), "{} samples", out.len());
        // The output is the tone at 48 kHz, one input sample late
        let delay = 48000.0 / 44100.0;
        let mut err = 0.0f64;
        for (n, &y) in out.iter().enumerate().skip(10) {
            let t = (n as f64 - delay) / 48000.0;
            let want = (std::f64::consts::TAU * 1000.0 * t).sin() * 0.5;
            err = err.max((y as f64 - want).abs());
        }
        assert!(err < 0.01, "max error {err}");
    }

    #[test]
    fn layout_orders_channels_by_location_per_cis() {
        // One 2-channel CIS listed right-first, then one mono CIS, then two
        // 1-channel CIS
        let p = plan(preset(48000, 10000, 100), vec![cis(1, &[R, L]), cis(2, &[MONO]), cis(3, &[R]), cis(4, &[L])]);
        let layout = SduLayout::from_plan(&p).unwrap();
        assert_eq!(layout.sdu_lens, vec![200, 100, 100, 100]);
        assert_eq!(layout.frame_samples, 480);
        let slots: Vec<_> = layout.channels.iter().map(|c| (c.cis, c.offset, c.allocation, c.source)).collect();
        assert_eq!(
            slots,
            vec![
                (0, 0, LOCATION_FRONT_LEFT, ChannelSource::Left),
                (0, 100, LOCATION_FRONT_RIGHT, ChannelSource::Right),
                (1, 0, 0, ChannelSource::Mono),
                (2, 0, LOCATION_FRONT_RIGHT, ChannelSource::Right),
                (3, 0, LOCATION_FRONT_LEFT, ChannelSource::Left),
            ]
        );
        assert!(SduLayout::from_plan(&plan(preset(44100, 10000, 100), vec![cis(1, &[L])])).is_err());
        assert!(SduLayout::from_plan(&plan(preset(48000, 10000, 100), vec![])).is_err());
        assert!(SduLayout::from_plan(&plan(preset(48000, 10000, 100), vec![cis(1, &[])])).is_err());
    }

    /// Collects the pushed sets
    #[derive(Clone, Default)]
    struct Collect(Arc<Mutex<Vec<SduSet>>>);

    impl SduSink for Collect {
        fn push(&self, set: SduSet) {
            self.0.lock().unwrap().push(set);
        }
    }

    /// A vendor preset sends the replay's frames, left and right from their
    /// files, one set per 5 ms of audio, and loops. A joint-stereo CIS
    /// (both locations) takes one frame.
    #[test]
    fn a_vendor_preset_sends_the_replayed_frames() {
        let _replay = replay_lock();
        let n = 205;
        let p = plan(le_audio::presets::game_preset(), vec![cis(1, &[L]), cis(2, &[R])]);
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::F32 };
        le_audio::replay::set(None);
        let mut vendor = le_audio::presets::game_preset();
        vendor.vendor = Some(le_audio::presets::VendorCodec { name: "other", ..le_audio::presets::GAME_CODEC });
        vendor.vendor.as_mut().unwrap().codec_id[3] = 9;
        assert!(LeEncoder::new(&plan(vendor, vec![cis(1, &[L])]), input).is_err());
        let frames = |b: u8| (0..3).map(|i| vec![b + i; n]).collect::<Vec<_>>();
        le_audio::replay::set(Some(le_audio::replay::VendorReplay { channels: vec![frames(10), frames(20)] }));
        let mut enc = LeEncoder::new(&p, input).unwrap();
        le_audio::replay::set(None);
        assert_eq!(enc.layout().frame_samples, 240);
        let sink = Collect::default();
        enc.push(&f32_bytes(&vec![0.0; 2 * 240 * 4]), &sink);
        let sets = sink.0.lock().unwrap();
        let firsts: Vec<(u8, u8)> = sets.iter().map(|s| (s[0][0], s[1][0])).collect();
        assert_eq!(firsts, [(10, 20), (11, 21), (12, 22), (10, 20)]);
        assert!(sets.iter().all(|s| s[0].len() == n && s[1].len() == n));
        drop(sets);
        le_audio::replay::set(Some(le_audio::replay::VendorReplay { channels: vec![frames(10), frames(20)] }));
        // The quietest frame of each channel (all equal here: the first)
        assert_eq!(silence_set(&p), vec![vec![10; n], vec![20; n]]);
        // One CIS with both locations and one file: one frame per SDU
        let joint = plan(
            le_audio::presets::game_preset(),
            vec![cis(1, &[(LOCATION_FRONT_LEFT | LOCATION_FRONT_RIGHT, ChannelSource::Mono)])],
        );
        le_audio::replay::set(Some(le_audio::replay::VendorReplay { channels: vec![frames(10)] }));
        let mut enc = LeEncoder::new(&joint, input).unwrap();
        let sink = Collect::default();
        enc.push(&f32_bytes(&vec![0.0; 2 * 240 * 2]), &sink);
        let sets = sink.0.lock().unwrap();
        assert_eq!(sets.iter().map(|s| (s.len(), s[0].len(), s[0][0])).collect::<Vec<_>>(), [(1, n, 10), (1, n, 11)]);
        assert_eq!(silence_set(&joint), vec![vec![10; n]]);
        le_audio::replay::set(None);
    }

    /// The tests that set the process-wide replay, one at a time
    fn replay_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn joint_game_plan() -> StreamPlan {
        plan(
            le_audio::presets::game_preset(),
            vec![cis(1, &[(LOCATION_FRONT_LEFT | LOCATION_FRONT_RIGHT, ChannelSource::Mono)])],
        )
    }

    /// Without a replay, Game Mode has its (experimental) encoder in a
    /// build with the le-game-codec feature: a 1 kHz tone, centred, gives
    /// joint-stereo blocks; its silence is the encoder's silent frame
    #[cfg(feature = "le-game-codec")]
    #[test]
    fn game_mode_encodes_joint_stereo_blocks() {
        let _replay = replay_lock();
        let n = 205;
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::F32 };
        let joint = joint_game_plan();
        let game_silence = le_game_codec::silence_frame(5);
        let p = plan(le_audio::presets::game_preset(), vec![cis(1, &[L]), cis(2, &[R])]);
        le_audio::replay::set(None);
        assert_eq!(silence_set(&p), vec![game_silence.clone(); 2]);
        let mut enc = LeEncoder::new(&joint, input).unwrap();
        let tone: Vec<f32> = (0..240 * 4)
            .flat_map(|i| {
                let x = 0.25 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin();
                [x, x]
            })
            .collect();
        let sink = Collect::default();
        enc.push(&f32_bytes(&tone), &sink);
        let sets = sink.0.lock().unwrap();
        assert!(sets.len() >= 3);
        for set in sets.iter() {
            assert_eq!((set.len(), set[0].len()), (1, n));
            assert!(set[0].chunks(41).all(|b| b[..2] == [0xEE, 0x10]));
        }
        assert_ne!(sets[2][0], game_silence);
        assert_eq!(silence_set(&joint), vec![game_silence]);
    }

    /// Game Mode's one-channel form (earbuds of one channel each): one
    /// 108-byte frame per earbud and 300 samples, 12- and 13-step blocks in
    /// turn, each earbud its own side
    #[cfg(feature = "le-game-codec")]
    #[test]
    fn game_mode_encodes_one_channel_frames_per_earbud() {
        let _replay = replay_lock();
        use le_game_codec::mono;
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::F32 };
        let p = plan(le_audio::presets::game_tws_preset(), vec![cis(1, &[L]), cis(2, &[R])]);
        le_audio::replay::set(None);
        assert_eq!(silence_set(&p), vec![mono::silence_frame(); 2]);
        let mut enc = LeEncoder::new(&p, input).unwrap();
        assert_eq!(enc.layout().frame_samples, mono::FRAME_SAMPLES);
        // A tone on the left, nothing on the right
        let tone: Vec<f32> = (0..300 * 8)
            .flat_map(|i| [0.25 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin(), 0.0])
            .collect();
        let sink = Collect::default();
        enc.push(&f32_bytes(&tone), &sink);
        let sets = sink.0.lock().unwrap();
        assert!(sets.len() >= 6);
        let (mut dl, mut dr) = (mono::Decoder::new(), mono::Decoder::new());
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for (i, set) in sets.iter().enumerate() {
            assert_eq!((set.len(), set[0].len(), set[1].len()), (2, mono::FRAME_BYTES, mono::FRAME_BYTES));
            for sdu in set.iter() {
                assert!(sdu.chunks(mono::BLOCK_BYTES).all(|b| b[..2] == [0xEE, 0x04 | (i as u8 & 1)]));
            }
            assert_eq!(dl.decode(&set[0], &mut left), 0);
            assert_eq!(dr.decode(&set[1], &mut right), 0);
        }
        let rms = |x: &[f32]| (x[600..].iter().map(|v| v * v).sum::<f32>() / (x.len() - 600) as f32).sqrt();
        assert!(rms(&left) > 0.15 && rms(&right) < 1e-3, "{} {}", rms(&left), rms(&right));
    }

    /// A build without the le-game-codec feature has no Game Mode encoder:
    /// the stream fails to start (a replay still works)
    #[cfg(not(feature = "le-game-codec"))]
    #[test]
    fn without_the_feature_game_mode_has_no_encoder() {
        let _replay = replay_lock();
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::F32 };
        le_audio::replay::set(None);
        let err = LeEncoder::new(&joint_game_plan(), input).err().unwrap();
        assert!(err.contains("le-game-codec feature"), "{err}");
        assert_eq!(silence_set(&joint_game_plan()), vec![vec![0; 205]]);
    }

    /// Mono on: the left and the right CIS carry the mono mix (as a mono
    /// channel's own encoder gives it), off again: their own channels
    #[test]
    fn mono_switch_gives_every_channel_the_mix() {
        let rate = 48000;
        let p = plan(preset(rate, 10000, 100), vec![cis(1, &[L]), cis(2, &[R])]);
        let input = InputFormat { sample_rate: rate, channels: 2, sample: SampleType::F32 };
        let encode = |mono: bool| {
            let mut enc = LeEncoder::new(&p, input).unwrap();
            enc.set_alone(mono);
            let sink = Collect::default();
            let pcm: Vec<f32> = (0..480).flat_map(|n| [(n as f32 * 0.13).sin() * 0.5, 0.0]).collect();
            enc.push(&f32_bytes(&pcm), &sink);
            let sets = sink.0.lock().unwrap().clone();
            assert_eq!(sets.len(), 1);
            sets[0].clone()
        };
        let mono = encode(true);
        assert_eq!(mono[0], mono[1], "both earbuds get the same mix");
        let mut reference =
            Lc3ChannelEncoder::new(Lc3Params { sample_rate: rate, frame_us: 10000, octets: 100 }).unwrap();
        let m: Vec<i16> = (0..480).map(|n| to_i16(0.5 * (n as f32 * 0.13).sin() * 0.5)).collect();
        let mut fm = [0u8; 100];
        reference.encode(&m, &mut fm).unwrap();
        assert_eq!(mono[0], fm.to_vec());
        let stereo = encode(false);
        assert_ne!(stereo[0], stereo[1], "a tone on the left, silence on the right");
    }

    /// Each CIS's SDU carries its channels' frames in location order: what
    /// encoding the left / right / mono audio by hand gives
    /// The lanes of one input frame through the matrix of `mask`
    fn lanes(channels: usize, mask: u32, frame: &[f32]) -> [f32; LANES] {
        Mix::Speakers(speaker_matrix(channels, mask).0).apply(frame)
    }

    #[test]
    fn a_rear_at_half_the_rate_is_decimated_in_step_with_the_front() {
        let rl = (0, ChannelSource::RearLeft);
        let mut rear = cis(3, &[rl]);
        rear.preset = Some(preset(24000, 10000, 60));
        let p = plan(preset(48000, 10000, 120), vec![cis(1, &[L]), cis(2, &[R]), rear]);
        let layout = SduLayout::from_plan(&p).unwrap();
        assert_eq!((layout.params.sample_rate, layout.frame_samples), (48000, 480));
        assert_eq!(layout.sdu_lens, [120, 120, 60]);
        let decim: Vec<_> = layout.channels.iter().map(|s| (s.params.sample_rate, s.decimate)).collect();
        assert_eq!(decim, [(48000, 1), (48000, 1), (24000, 2)]);
        assert_eq!(silence_set(&p).iter().map(Vec::len).collect::<Vec<_>>(), [120, 120, 60]);
        // Another frame duration cannot share the stream
        let mut odd = p.clone();
        odd.cis[2].preset = Some(preset(24000, 7500, 45));
        assert!(SduLayout::from_plan(&odd).is_err());

        // The encoder: sets of 120 / 120 / 60 octets
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::F32 };
        let mut enc = LeEncoder::new(&p, input).unwrap();
        let sink = Collect::default();
        let tone: Vec<f32> = (0..4800).flat_map(|i| [(i as f32 * 0.13).sin() * 0.3, 0.0]).collect();
        enc.push(&f32_bytes(&tone), &sink);
        let sets = sink.0.lock().unwrap();
        assert_eq!(sets.len(), 10);
        assert!(sets.iter().all(|s| s.iter().map(Vec::len).eq([120, 120, 60])));
    }

    #[test]
    fn the_decimator_passes_the_band_and_stops_above_it_with_the_delay_of_the_others() {
        let ns = 480;
        let level = |hz: f64, factor: usize| {
            let mut d = Decimator::new(factor, ns);
            let mut out = vec![0i16; ns / factor];
            let mut peak = 0i16;
            for f in 0..20 {
                let frame: Vec<f32> = (0..ns)
                    .map(|i| (0.5 * (2.0 * std::f64::consts::PI * hz * (f * ns + i) as f64 / 48000.0).sin()) as f32)
                    .collect();
                d.process(&frame, &mut out);
                if f >= 2 {
                    peak = peak.max(out.iter().copied().map(i16::abs).max().unwrap());
                }
            }
            f64::from(peak) / (0.5 * 32767.0)
        };
        assert!((level(1000.0, 2) - 1.0).abs() < 0.02, "1 kHz passes");
        assert!((level(9000.0, 2) - 1.0).abs() < 0.05, "9 kHz passes");
        assert!(level(18000.0, 2) < 0.01, "18 kHz (would alias) is stopped");
        // An impulse: both paths delay it by the same 31 samples at 48 kHz
        let mut imp = vec![0.0f32; ns];
        imp[100] = 1.0;
        let mut full = Decimator::new(1, ns);
        let mut out = vec![0i16; ns];
        full.process(&imp, &mut out);
        assert_eq!(out.iter().position(|&s| s != 0), Some(100 + Decimator::DELAY));
        let mut half = Decimator::new(2, ns);
        let mut out = vec![0i16; ns / 2];
        half.process(&imp, &mut out);
        let peak = out.iter().enumerate().max_by_key(|(_, s)| s.abs()).unwrap().0;
        // Output m holds input 2m+1 delayed: the peak lands where 131 does
        assert!((2 * peak + 1).abs_diff(100 + Decimator::DELAY) <= 1, "peak at {peak}");
    }

    #[test]
    fn speakers_by_the_channel_mask() {
        let h = MINUS_3DB;
        // 5.1 (back): FL FR FC LFE BL BR
        let f = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        let l = lanes(6, 0x3F, &f);
        assert!((l[0] - (0.1 + h * 0.3 + 0.5 * 0.4)).abs() < 1e-6);
        assert!((l[1] - (0.2 + h * 0.3 + 0.5 * 0.4)).abs() < 1e-6);
        assert_eq!((l[2], l[3]), (0.5, 0.6));
        // 5.1 (side): the same places are SL / SR
        assert_eq!(&lanes(6, 0x60F, &f)[2..4], &[0.5, 0.6]);
        // 7.1: back and side both make the rear
        let f = [0.0, 0.0, 0.0, 0.0, 0.1, 0.2, 0.3, 0.4];
        let l = lanes(8, 0x63F, &f);
        assert!((l[2] - h * (0.1 + 0.3)).abs() < 1e-6 && (l[3] - h * (0.2 + 0.4)).abs() < 1e-6);
        assert_eq!((l[0], l[1]), (0.0, 0.0));
        // Quad
        assert_eq!(lanes(4, 0x33, &[0.1, 0.2, 0.3, 0.4]), [0.1, 0.2, 0.3, 0.4, 0.0, 0.0]);
        // Stereo: no rear, the rear plays the front
        assert_eq!(lanes(2, 0x3, &[0.1, 0.2]), [0.1, 0.2, 0.1, 0.2, 0.0, 0.0]);
        assert!(!speaker_matrix(2, 0x3).1 && speaker_matrix(6, 0x3F).1);
        // Mono: everywhere
        assert_eq!(lanes(1, 0x4, &[0.5]), [0.5; LANES]);
        // No mask, or one that does not match: the usual one of the count
        assert_eq!(lanes(6, 0, &[0.0, 0.0, 0.0, 0.0, 0.5, 0.6])[2..4], [0.5, 0.6]);
        assert_eq!(lanes(4, 0x3, &[0.1, 0.2, 0.3, 0.4]), [0.1, 0.2, 0.3, 0.4, 0.0, 0.0]);
        // 5.1: the centre and the LFE also on lanes of their own
        let l = lanes(6, 0x3F, &[0.0, 0.0, 0.3, 0.4, 0.0, 0.0]);
        assert_eq!((l[CENTER_LANE], l[SUB_LANE]), (0.3, 0.4));
    }

    #[test]
    fn rear_channels_take_the_speakers_and_the_stereo_plan_the_downmix() {
        let rate = 24000;
        let rl = (0, ChannelSource::RearLeft);
        let rr = (0, ChannelSource::RearRight);
        let quad = plan(preset(rate, 10000, 60), vec![cis(1, &[L]), cis(1, &[R]), cis(1, &[rl]), cis(1, &[rr])]);
        let input = InputFormat { sample_rate: rate, channels: 6, sample: SampleType::F32 };
        let enc = LeEncoder::new(&quad, input).unwrap().with_channel_mask(0x60F);
        assert_eq!(enc.mix, Mix::Speakers(speaker_matrix(6, 0x60F).0));
        assert_eq!(enc.mix.lanes(), LANES);
        let stereo = plan(preset(rate, 10000, 60), vec![cis(1, &[L, R])]);
        let enc = LeEncoder::new(&stereo, input).unwrap().with_channel_mask(0x60F);
        assert_eq!(enc.mix, Mix::Stereo);

        // Each rear SDU carries its own speaker: a tone on side left only
        let mut enc = LeEncoder::new(&quad, input).unwrap().with_channel_mask(0x60F);
        let sink = Collect::default();
        let tone: Vec<f32> = (0..2 * 240).map(|n| (n as f32 * 0.13).sin() * 0.5).collect();
        let pcm: Vec<f32> = tone.iter().flat_map(|&x| [0.0, 0.0, 0.0, 0.0, x, 0.0]).collect();
        enc.push(&f32_bytes(&pcm), &sink);
        let sets = sink.0.lock().unwrap();
        assert_eq!(sets.len(), 2);
        let params = Lc3Params { sample_rate: rate, frame_us: 10000, octets: 60 };
        let mut silent = Lc3ChannelEncoder::new(params).unwrap();
        let mut left = Lc3ChannelEncoder::new(params).unwrap();
        let mut quiet = [0u8; 60];
        silent.encode(&[0; 240], &mut quiet).unwrap();
        let mut toned = [0u8; 60];
        let l: Vec<i16> = tone[..240].iter().map(|&x| to_i16(x)).collect();
        left.encode(&l, &mut toned).unwrap();
        assert_eq!(sets[0].len(), 4);
        assert_eq!(&sets[0][2][..], &toned, "rear left");
        assert_eq!(&sets[0][3][..], &quiet, "rear right");
        assert_eq!(&sets[0][0][..], &quiet, "front left");
    }

    /// A broadcast without a matrix: the width of the broadcast's settings
    /// after the downmix (0: the two sides the same); not with rear lanes
    #[test]
    fn a_stereo_broadcast_takes_the_width_after_the_downmix() {
        let rate = 24000;
        let input = InputFormat { sample_rate: rate, channels: 2, sample: SampleType::F32 };
        let h = crate::mix::MixHandle::default();
        h.set(crate::mix::MixSettings { width: [0.0, 0.0], ..Default::default() });
        let stereo = plan(preset(rate, 10000, 60), vec![cis(1, &[L, R])]);
        let mut enc = LeEncoder::new(&stereo, input).unwrap().with_stereo_post(h.clone());
        assert!(enc.stereo.is_some());
        let sink = Collect::default();
        let pcm: Vec<f32> = (0..2 * 240).flat_map(|n| [(n as f32 * 0.13).sin() * 0.5, 0.1]).collect();
        enc.push(&f32_bytes(&pcm), &sink);
        let sets = sink.0.lock().unwrap();
        assert_eq!(sets.len(), 2);
        let sdu = &sets[1][0];
        assert_eq!(sdu[..60], sdu[60..], "left and right alike");
        let rl = (0, ChannelSource::RearLeft);
        let quad = plan(preset(rate, 10000, 60), vec![cis(1, &[L, R]), cis(1, &[rl])]);
        assert!(LeEncoder::new(&quad, input).unwrap().with_stereo_post(h).stereo.is_none());
    }

    #[test]
    fn sdus_carry_the_channels_in_location_order() {
        let rate = 48000;
        let p = plan(preset(rate, 10000, 100), vec![cis(1, &[R, L]), cis(2, &[MONO])]);
        let input = InputFormat { sample_rate: rate, channels: 2, sample: SampleType::F32 };
        let mut enc = LeEncoder::new(&p, input).unwrap();
        let sink = Collect::default();
        // Left: a tone, right: silence, for 3 frames and a bit
        let frames = 3 * 480 + 100;
        let tone: Vec<f32> = (0..frames).map(|n| (n as f32 * 0.13).sin() * 0.5).collect();
        let pcm: Vec<f32> = tone.iter().flat_map(|&l| [l, 0.0]).collect();
        // In uneven pieces, as capture delivers them
        let bytes = f32_bytes(&pcm);
        for piece in bytes.chunks(8 * 333) {
            enc.push(piece, &sink);
        }
        assert_eq!(enc.sets_encoded(), 3);
        let sets = sink.0.lock().unwrap();
        assert_eq!(sets.len(), 3);

        // Reference: the same frames encoded per channel directly
        let params = Lc3Params { sample_rate: rate, frame_us: 10000, octets: 100 };
        let mut left = Lc3ChannelEncoder::new(params).unwrap();
        let mut right = Lc3ChannelEncoder::new(params).unwrap();
        let mut mono = Lc3ChannelEncoder::new(params).unwrap();
        for (f, set) in sets.iter().enumerate() {
            let frame = &tone[f * 480..(f + 1) * 480];
            let l: Vec<i16> = frame.iter().map(|&x| to_i16(x)).collect();
            let m: Vec<i16> = frame.iter().map(|&x| to_i16(0.5 * x)).collect();
            let (mut fl, mut fr, mut fm) = ([0u8; 100], [0u8; 100], [0u8; 100]);
            left.encode(&l, &mut fl).unwrap();
            right.encode(&[0; 480], &mut fr).unwrap();
            mono.encode(&m, &mut fm).unwrap();
            assert_eq!(set.len(), 2);
            assert_eq!(&set[0][..100], &fl, "frame {f}: front left first");
            assert_eq!(&set[0][100..], &fr, "frame {f}: front right second");
            assert_eq!(&set[1][..], &fm, "frame {f}: mono CIS");
            assert_ne!(fl, fr);
        }
    }

    #[test]
    fn integer_input_and_reset() {
        let p = plan(preset(16000, 7500, 30), vec![cis(1, &[MONO])]);
        let input = InputFormat { sample_rate: 16000, channels: 1, sample: SampleType::I16 };
        let mut enc = LeEncoder::new(&p, input).unwrap();
        let sink = Collect::default();
        assert_eq!(enc.layout().frame_samples, 120);
        enc.push(&[0u8; 2 * 100], &sink);
        enc.reset();
        enc.push(&[0u8; 2 * 100], &sink);
        assert_eq!(enc.sets_encoded(), 0, "the reset dropped the first 100 samples");
        enc.push(&[0u8; 2 * 20], &sink);
        assert_eq!(enc.sets_encoded(), 1);
        assert_eq!(sink.0.lock().unwrap()[0], silence_set(&p));
        assert!(LeEncoder::new(&p, InputFormat { channels: 0, ..input }).is_err());
    }

    #[test]
    fn a_channel_shift_delays_one_side_only() {
        assert_eq!(shift_delays(0), [0, 0]);
        assert_eq!(shift_delays(5_000), [5_000, 0]);
        assert_eq!(shift_delays(-300), [0, 300]);
    }

    #[test]
    fn mono_is_the_mix_on_both_sides_with_the_shift_kept() {
        let mut d = SideDelay::new(48000);
        (d.samples, d.mono) = ([1, 0], true);
        let mut s = [0.0; LANES];
        (s[0], s[1]) = (0.8, 0.2);
        assert_eq!(d.apply(&s)[..2], [0.0, 0.5]);
        assert_eq!(d.apply(&[0.0; LANES])[..2], [0.5, 0.0]);
    }

    #[test]
    fn a_side_is_played_later_by_its_delay() {
        let mut d = SideDelay::new(48000);
        d.samples = [3, 0];
        let out: Vec<[f32; 2]> = (1..=6)
            .map(|i| {
                let mut s = [0.0; LANES];
                (s[0], s[1]) = (i as f32, i as f32);
                let o = d.apply(&s);
                [o[0], o[1]]
            })
            .collect();
        assert_eq!(out, [[0.0, 1.0], [0.0, 2.0], [0.0, 3.0], [1.0, 4.0], [2.0, 5.0], [3.0, 6.0]]);
        // The longest delay fits the line
        d.samples = [7680, 7680];
        d.reset();
        assert_eq!(d.apply(&[1.0; LANES])[..2], [0.0, 0.0]);
        for _ in 1..7680 {
            assert_eq!(d.apply(&[0.0; LANES])[..2], [0.0, 0.0]);
        }
        assert_eq!(d.apply(&[0.0; LANES])[..2], [1.0, 1.0]);
    }

    #[test]
    fn i16_and_i32_scale_like_float() {
        assert_eq!(input_sample(&16384i16.to_le_bytes(), 0, SampleType::I16), 0.5);
        assert_eq!(input_sample(&(-0x4000_0000i32).to_le_bytes(), 0, SampleType::I32), -0.5);
        assert_eq!(input_sample(&0.25f32.to_le_bytes(), 0, SampleType::F32), 0.25);
        assert_eq!(to_i16(2.0), 32767);
        assert_eq!(to_i16(-2.0), -32767);
        assert_eq!(to_i16(0.5), 16384); // 16383.5: ties to even
        assert_eq!(to_i16(1.5 / 32767.0), 2); // 1.5: ties to even
    }

    #[test]
    fn spare_sets_are_used() {
        let p = plan(preset(48000, 10000, 100), vec![cis(1, &[L]), cis(2, &[R])]);
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::F32 };
        let mut enc = LeEncoder::new(&p, input).unwrap();
        let queue = Arc::new(Mutex::new(SduQueue::new()));
        queue.lock().unwrap().configure(2, silence_set(&p));
        let spares_before = std::iter::from_fn(|| queue.lock().unwrap().spare()).count();
        queue.lock().unwrap().configure(2, silence_set(&p));
        enc.push(&f32_bytes(&vec![0.1; 2 * 480 * 2]), &queue);
        let q = queue.lock().unwrap();
        assert_eq!(q.len(), 2);
        assert_eq!(q.stats().sets_pushed, 2);
        drop(q);
        let spares_after = std::iter::from_fn(|| queue.lock().unwrap().spare()).count();
        assert_eq!(spares_after, spares_before - 2);
    }

    #[test]
    fn silence_set_has_one_sdu_per_cis() {
        let p = plan(preset(48000, 7500, 75), vec![cis(1, &[L, R]), cis(2, &[MONO])]);
        let s = silence_set(&p);
        assert_eq!(s.iter().map(Vec::len).collect::<Vec<_>>(), vec![150, 75]);
        let mut frame = [0u8; 75];
        codec::lc3::silence_frame(Lc3Params { sample_rate: 48000, frame_us: 7500, octets: 75 }, &mut frame).unwrap();
        assert_eq!(&s[0][..75], &frame);
        assert_eq!(&s[0][75..], &frame);
        assert_eq!(&s[1][..], &frame);
        // An unusable plan still gives one (zero) SDU per CIS
        let bad = plan(preset(44100, 10000, 100), vec![cis(1, &[L, R])]);
        assert_eq!(silence_set(&bad), vec![vec![0u8; 200]]);
    }

    #[test]
    fn a_source_only_cis_gets_no_sdu() {
        // A conversational plan: CIS 2 carries a microphone only
        let mic = cis(2, &[]);
        let p = plan(preset(48000, 10000, 100), vec![cis(1, &[L, R]), mic, cis(3, &[MONO])]);
        let layout = SduLayout::from_plan(&p).unwrap();
        assert_eq!(layout.sdu_lens, [200, 100]);
        assert_eq!(layout.channels.iter().map(|c| c.cis).collect::<Vec<_>>(), [0, 0, 1]);
        assert_eq!(silence_set(&p).len(), 2);
        // Microphones only: nothing to send
        let p = plan(preset(48000, 10000, 100), vec![cis(2, &[])]);
        assert!(SduLayout::from_plan(&p).is_err());
    }

    /// The thread: captured audio in, SDU sets out, stop joins
    #[test]
    fn encode_thread_runs() {
        let p = plan(preset(48000, 7500, 75), vec![cis(1, &[L, R])]);
        let input = InputFormat { sample_rate: 48000, channels: 2, sample: SampleType::I16 };
        let queue = Arc::new(Mutex::new(SduQueue::new()));
        queue.lock().unwrap().configure(2, silence_set(&p));
        let stats = Arc::new(LinkStats::default());
        let config = LePipelineConfig {
            plan: p,
            input,
            channel_mask: 0,
            mix: None,
            stereo_post: None,
            buffer: BufferPreset::Standard,
            media_eq: None,
            crossfeed: None,
            gain: None,
            channels: None,
        };
        let (pipeline, mut capture) = LePipeline::start(config, queue.clone(), stats.clone()).unwrap();
        assert_eq!(pipeline.layout().sdu_lens, vec![150]);
        // 4 frames of 7.5 ms
        capture.push(&vec![0u8; 4 * 360 * 4]);
        let start = std::time::Instant::now();
        while queue.lock().unwrap().len() < 4 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        pipeline.stop();
        assert_eq!(queue.lock().unwrap().len(), 4);
        assert_eq!(stats.capture_frames.load(Ordering::Relaxed), 4 * 360);
        // Each set timed against its 7.5 ms of audio
        let enc = stats.encode.totals();
        assert_eq!((enc.calls, enc.audio_ns), (4, 4 * 7_500_000));
        assert!(enc.busy_ns > 0);
        let p = plan(preset(44100, 7500, 75), vec![cis(1, &[L])]);
        let config = LePipelineConfig {
            plan: p,
            input,
            channel_mask: 0,
            mix: None,
            stereo_post: None,
            buffer: BufferPreset::Standard,
            media_eq: None,
            crossfeed: None,
            gain: None,
            channels: None,
        };
        assert!(LePipeline::start(config, queue, stats).is_err());
    }

    /// The EQ off or flat: the SDUs are bit for bit those without an EQ;
    /// on, they differ
    #[test]
    fn eq_off_is_bit_identical_and_on_changes_the_sdus() {
        let p = plan(preset(48000, 10000, 100), vec![cis(1, &[L, R])]);
        let input = InputFormat { sample_rate: 44100, channels: 2, sample: SampleType::I16 };
        let audio: Vec<u8> =
            (0..4410 * 2).flat_map(|n| (((n as f32 * 0.07).sin() * 30000.0) as i16).to_le_bytes()).collect();
        let run = |eq: Option<crate::eq::EqHandle>| {
            let mut enc = LeEncoder::new(&p, input).unwrap();
            if let Some(h) = eq {
                enc = enc.with_eq(h);
            }
            let sink = Collect::default();
            for piece in audio.chunks(4 * 441) {
                enc.push(piece, &sink);
            }
            sink.0.lock().unwrap().clone()
        };
        let plain = run(None);
        assert_eq!(plain.len(), 10);
        let off = crate::eq::EqHandle::default();
        off.set(crate::eq::EqSettings::new(false, &[dsp::EqBand::peaking(500.0, 9.0, 1.0)]));
        assert_eq!(run(Some(off)), plain);
        let flat = crate::eq::EqHandle::default();
        flat.set(crate::eq::EqSettings::new(true, &[dsp::EqBand::peaking(500.0, 0.0, 1.0)]));
        assert_eq!(run(Some(flat)), plain);
        let on = crate::eq::EqHandle::default();
        on.set(crate::eq::EqSettings::new(true, &[dsp::EqBand::peaking(500.0, 9.0, 1.0)]));
        assert_ne!(run(Some(on)), plain);
    }
}
