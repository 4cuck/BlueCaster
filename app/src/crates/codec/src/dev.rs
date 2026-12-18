//! Developer-mode overrides for finding out why a sink stays silent (issue
//! #87): the UI's Developer screen sets them, the encoders and the media
//! path read them when a stream is set up. All off (the default) changes
//! nothing; the core clears them while developer mode is off.

use std::sync::RwLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DevOverrides {
    /// RTP marker bit set on every packet (RTP codecs)
    pub rtp_marker: bool,
    /// Log the first bytes of the first media packets
    pub packet_dump: bool,
    /// AAC: the bit rate field of the configuration is 0 (unknown)
    pub aac_config_bitrate0: bool,
    /// AAC: encoder bit rate in kbit/s; 0 = the quality's
    pub aac_bitrate_kbps: u32,
    /// AAC: no AACENC_PEAK_BITRATE
    pub aac_no_peak: bool,
    /// AAC: no afterburner
    pub aac_no_afterburner: bool,
    /// AAC: the StreamMuxConfig of 2.0.2 and before (AudioMuxVersion 0,
    /// implicit signaling) instead of Android's and PipeWire's
    pub aac_latm_v0: bool,
    /// Auto-select streams the codec it picks with that codec's own
    /// settings (its card's "..."), not Auto's defaults (issue #86)
    pub auto_codec_settings: bool,
    /// A sample rate and bit depth on Auto follow the captured output's
    /// format (Windows' default format of the device) instead of 48 kHz,
    /// as far as the codec and the device take it (issue #86)
    pub match_source: bool,
    /// Every codec runs up to the quality's bit rate whatever maximum the
    /// sink lists (LHDC V5, AAC, Opus 05, the SBC bitpool; issue #237).
    /// Saved under its old name by 2.0.2-beta.17, when it was LHDC V5's
    #[serde(alias = "lhdcv5_ignore_sink_max")]
    pub ignore_sink_max: bool,
    /// Longest a media packet waits in the send queue before it is dropped,
    /// in ms (QUEUE_WAIT_MIN..=QUEUE_WAIT_MAX); 0 = the default (350 ms).
    /// Takes effect when the next stream starts
    pub queue_max_wait_ms: u32,
    /// Audio waits unencoded while the send queue is backed up, so it goes
    /// out at the bit rate ABR has lowered to meanwhile (issue #279)
    pub encode_at_send: bool,
    /// A link slow after a voice link keeps the full bit rate (the encoder
    /// is not lowered; bt_host::esco_watch, issue #86)
    pub keep_bitrate_on_slow_link: bool,
    /// Headset mode's Auto looks for recording apps on the session's tick
    /// (200 ms), as before its watcher thread (50 ms, woken at once)
    pub auto_mic_tick_poll: bool,
    /// ABR past Android's policy (#600): LHDC V5 climbs above 400 kbps, up
    /// to the sink's and the MTU's maximum; LDAC climbs one quality step
    /// per second of a drained queue instead of libldac's 2 to 6 s
    pub abr_extended: bool,
    /// The most ACL packets of the media link the controller may hold
    /// before the next media packet is handed to it (1..=
    /// [`CONTROLLER_MEDIA_MAX`]); 0 = whatever its buffers take. Packets
    /// held back wait in the send queue, where the oldest are dropped
    pub controller_media_max: u8,
    /// Silence fill runs half a device period behind, so that the first
    /// packet of audio after it does not repeat time the silence covered
    pub silence_behind: bool,
    /// Seconds of continuous silence before suspending A2DP (0 = off)
    pub idle_suspend_secs: u32,
    /// LHDC V5: encoder bit rate in kbit/s, any rate in
    /// [`LHDCV5_KBPS`], not only the encoder's table (issue #897); 0 = the
    /// quality's. Turns ABR and the queue guard off
    pub lhdcv5_bitrate_kbps: u32,
    /// Opus: encoder bit rate in kbit/s ([`OPUS_KBPS`]); 0 = the quality's
    pub opus_bitrate_kbps: u32,
    /// Opus 05: the same as [`Self::opus_bitrate_kbps`]
    pub opus05_bitrate_kbps: u32,
    /// The controller keeps A2DP audio it could not deliver in time and
    /// sends it late, as with BLUECASTER_MEDIA_FLUSH_MS=0 (bt_host's media
    /// flush, #897). Applies to the links opened afterwards
    pub media_flush_off: bool,
}

/// Range of [`DevOverrides::aac_bitrate_kbps`]
pub const AAC_KBPS: std::ops::RangeInclusive<u32> = 32..=512;
/// Range of [`DevOverrides::lhdcv5_bitrate_kbps`]: the encoder's lowest
/// table rate to the most it takes
pub const LHDCV5_KBPS: std::ops::RangeInclusive<u32> = 64..=1000;
/// Range of [`DevOverrides::opus_bitrate_kbps`]: libopus' own
pub const OPUS_KBPS: std::ops::RangeInclusive<u32> = 6..=510;

/// A bit rate override within `range`, 0 (off) kept
pub fn clamp_kbps(kbps: u32, range: std::ops::RangeInclusive<u32>) -> u32 {
    if kbps == 0 { 0 } else { kbps.clamp(*range.start(), *range.end()) }
}

/// The most [`DevOverrides::controller_media_max`] may be
pub const CONTROLLER_MEDIA_MAX: u8 = 32;

/// Range of [`DevOverrides::queue_max_wait_ms`] (ms)
pub const QUEUE_WAIT_MIN: u32 = 50;
pub const QUEUE_WAIT_MAX: u32 = 2000;

impl DevOverrides {
    pub fn is_default(&self) -> bool {
        *self == DevOverrides::default()
    }
}

static CURRENT: RwLock<DevOverrides> = RwLock::new(DevOverrides {
    rtp_marker: false,
    packet_dump: false,
    aac_config_bitrate0: false,
    aac_bitrate_kbps: 0,
    aac_no_peak: false,
    aac_no_afterburner: false,
    aac_latm_v0: false,
    auto_codec_settings: false,
    match_source: false,
    ignore_sink_max: false,
    queue_max_wait_ms: 0,
    encode_at_send: false,
    keep_bitrate_on_slow_link: false,
    auto_mic_tick_poll: false,
    abr_extended: false,
    controller_media_max: 0,
    silence_behind: false,
    idle_suspend_secs: 0,
    lhdcv5_bitrate_kbps: 0,
    opus_bitrate_kbps: 0,
    opus05_bitrate_kbps: 0,
    media_flush_off: false,
});

/// The bit rate test's rate (issue #897): one codec's encoder bit rate in
/// kbps while the test runs, on top of the saved overrides and never saved
static TEST_KBPS: RwLock<Option<(crate::CodecKind, u32)>> = RwLock::new(None);

/// The overrides in force: the saved ones, with the bit rate test's rate
/// in place of its codec's
pub fn overrides() -> DevOverrides {
    let mut o = *CURRENT.read().unwrap_or_else(|e| e.into_inner());
    if let Some((kind, kbps)) = test_kbps() {
        with_kbps(&mut o, kind, kbps);
    }
    o
}

/// `kind`'s bit rate field of `o` set to `kbps`; false for a codec without
/// one
pub fn with_kbps(o: &mut DevOverrides, kind: crate::CodecKind, kbps: u32) -> bool {
    use crate::CodecKind;
    let field = match kind {
        CodecKind::Aac => &mut o.aac_bitrate_kbps,
        CodecKind::LhdcV5 => &mut o.lhdcv5_bitrate_kbps,
        CodecKind::Opus => &mut o.opus_bitrate_kbps,
        CodecKind::Opus05 => &mut o.opus05_bitrate_kbps,
        _ => return false,
    };
    *field = kbps;
    true
}

/// The range of `kind`'s bit rate field, for the codecs that have one
pub fn kbps_range(kind: crate::CodecKind) -> Option<std::ops::RangeInclusive<u32>> {
    use crate::CodecKind;
    match kind {
        CodecKind::Aac => Some(AAC_KBPS),
        CodecKind::LhdcV5 => Some(LHDCV5_KBPS),
        CodecKind::Opus | CodecKind::Opus05 => Some(OPUS_KBPS),
        _ => None,
    }
}

/// The bit rate test's rate in force, if any
pub fn test_kbps() -> Option<(crate::CodecKind, u32)> {
    *TEST_KBPS.read().unwrap_or_else(|e| e.into_inner())
}

/// Sets the bit rate test's rate (None: the saved overrides alone again).
/// Read when an encoder is created, as the overrides are.
pub fn set_test_kbps(rate: Option<(crate::CodecKind, u32)>) {
    let mut cur = TEST_KBPS.write().unwrap_or_else(|e| e.into_inner());
    if *cur != rate {
        match rate {
            Some((kind, kbps)) => tracing::info!("bit rate test: {kind} at {kbps} kbps"),
            None => tracing::info!("bit rate test: saved bit rates in force again"),
        }
        *cur = rate;
    }
}

/// Sets the overrides; logs when they change
pub fn set_overrides(o: DevOverrides) {
    let mut cur = CURRENT.write().unwrap_or_else(|e| e.into_inner());
    if *cur != o {
        if o.is_default() {
            tracing::info!("developer overrides: off");
        } else {
            tracing::warn!("developer overrides: {o:?}");
        }
        *cur = o;
    }
}
