---
title: Headset microphone (developer note)
layout: default
nav_exclude: true
english_only: true
---

# Headset microphone (developer note)

These notes cover headset mode for classic (HFP) and LE Audio devices.

- **Status**: available to all users since `feat/headset-mic-for-all`. It
  used to require developer mode.
- **Verified**: classic HFP (mSBC, Auto) on real hardware; LE Audio only on
  the emulator. See [Verified](#verified) and the hardware checklist at the
  end.

The feature was written in parallel parts. The first sections describe the
contract between the parts as the API stands now. [As
implemented](#as-implemented) covers what each part does beyond that
contract.

| Part | Area |
|------|------|
| W1 | Transport and HFP AG |
| W2 | voice-link |
| W3 | Classic session |
| W4 | LE Audio |
| W5 | UI and settings |
| W6 | Integration |

## What the feature is

"Headset mode" makes the headphones' microphone available to Windows. It also
sends the PC's audio to the headphones over the same voice link.

- **Classic devices (HFP)**:
  - The A2DP stream is suspended.
  - An HFP audio connection (eSCO/SCO) is opened on the existing service
    level connection, and both directions run over it.
  - The codec is negotiated: LC3-SWB (32 kHz), mSBC (16 kHz) or CVSD
    (8 kHz), in that preference order.
  - Playback is mono call quality while headset mode is on. This is inherent
    to HFP.
- **LE Audio devices**:
  - The unicast stream becomes bidirectional (a conversational
    configuration).
  - The sink ASEs keep playing LC3 at the media preset.
  - A source ASE sends the microphone to the PC on the same CIS (or on a
    separate CIS).
  - Playback quality does not change.

The microphone audio is **rendered** to a Windows output device the user
picks, such as a virtual audio cable (VB-CABLE's "CABLE Input").
Applications then see the cable's capture side ("CABLE Output") as a
microphone.

{: .note }
BlueCaster has no audio driver. Without a signed kernel driver, rendering to
a virtual cable is the only option.

## Settings and IPC (crate `ipc`, core `state.rs`, UI)

Per device, in `Profile` (`app/src/crates/ipc/src/protocol.rs`), all with
`#[serde(default)]`:

| Field | Type | Meaning |
|---|---|---|
| `headset_mic` | `String` | Headset mode for this device: `"off"` (default), `"on"`, `"auto"` (see [Auto mode](#auto-mode)); anything else reads as off. |
| `mic_device_id` | `String` | Render endpoint id that receives the microphone. Empty = none chosen (headset mode stays off and the UI says so). |
| `mic_device_name` | `String` | Friendly name, for display when the device is missing. |
| `mic_muted` | `bool` | Muted from the chip: no voice link, as with `"off"`, but `headset_mic` is kept for unmuting (`Profile::headset_mic_mode` reads Off). Choosing a mode under Input Source (Audio Devices) unmutes. |

### `VoiceStatus`

In `StreamStatus`: `voice: Option<VoiceStatus>`
(`#[serde(default)] #[ts(optional = nullable)]`), where

```rust
pub struct VoiceStatus {
    /// "cvsd" | "msbc" | "lc3_swb" | "lc3"
    pub codec: String,
    /// "hfp" | "le"
    pub link: String,
    /// Sampling rate of the voice link in Hz (8000 / 16000 / 32000 / 48000 ...)
    pub rate: u32,
    /// Microphone output device in use (id), empty for a WAV file
    pub mic_device_id: String,
}
```

- `voice` is `Some` only while a voice link carries audio. Classic: the HFP
  audio connection is up and armed. LE: the microphone path runs.
- The core clears it on Idle / Error / Reconnecting, as it does the battery
  level.

### The mode in the core

- The core's `bt_host::HeadsetMic` carries the mode from that point on.
  It is re-exported as `bluecaster_core::HeadsetMic`: `Off`, `On`, `Auto`,
  `parse(&str)`, `as_str()`, `is_on()`.
- The core's stored profile (`profiles.json`) keeps the string, and writes it
  only when it is not off.
- A `true` / `false` saved by the first development builds is read as on /
  off.
- The IPC value is normalized when saved: anything else is stored as off.

### When headset mode is in force

Headset mode is **in force** (`state.rs` `headset_mic_in_force`) when all of
these hold:

- the profile's mode is not off;
- the microphone is not muted (`mic_muted`);
- `mic_device_id` is not empty.

Developer mode is no longer required (it was until
`feat/headset-mic-for-all`).

- `state.rs` `start_profile` then sets `StreamRequest::headset_mic` (the
  mode) / `mic_output = Some(mic_device_id)`.
- For an LE Audio entry, it sets the same in `LeRequest::headset_mic` /
  `mic_output` (`set_headset_mic`; never for a broadcast).
- LE Audio on On asks for the conversational configuration at every
  connect. Its sinks then take the microphone's preset (32_2_2 by default)
  for as long as the stream runs. An explicit preset and GMAP low latency
  keep theirs (issue #641).
- LE Audio on Auto starts in the media configuration and adds the
  microphone only while an app records ([Auto mode](#auto-mode)).
- The stack offers voice (`voice_wanted`) for On and Auto alike.

### Saving a change

A `profile.save` of the profile in use that changes only `headset_mic` /
`mic_device_*` takes one of these paths (`headset_change`):

| Path | When | What happens |
|------|------|--------------|
| `Unused` | The output changed while headset mode is off | The stream is left unchanged |
| `InPlace` | A classic stream is streaming | `Service::set_headset_mic(mode, mic_output) -> bool` (`VoiceChange { mode, mic_output }`). `false` restarts the profile, as any other change does: no classic stream is streaming, or the stack was started without voice and the mode turns on or to auto |
| `Restart` | LE Audio entries, or a stream still connecting | The stream restarts |

### Feedback loop check

- `mic_output_conflicts(source, mic_id, default_output_id) -> Option<&'static
  str>` (pure, `profiles.rs`) returns `"error.headset_mic_loop"` when the
  microphone's render endpoint is:
  - the captured virtual / output device, or
  - the default output while System Loopback is captured.
- `Profile::mic_device_conflicts` calls it with the profile's source.
- Both sessions call it through `voice::mic_conflict` with the source they
  actually capture.
- The app (`state.rs` `drop_mic_note`) removes a microphone note from the
  stream's message once the voice link opens or an in-place headset change is
  accepted. The notes are this one, `status.headset_mic_failed` and
  `status.headset_mic_output_failed`.
  - The app then restores the message the note replaced (a codec fallback
    reason).
  - The session reports the note again if the new output still fails.

### CLI

In `app/src/core/src/cli.rs`, "Headset microphone":

- **`--headset-mic [on|auto]`**: headset mode once streaming; without a
  value, on. In an `--le-audio` run: the conversational configuration.
- **`--mic-output <name|path.wav>`**: a render device by id or part of its
  friendly name, or a WAV file to write. Defaults to the Windows default
  output.
- **`--voice-codec <cvsd|msbc|lc3_swb>`** and **`--mic-rate <hz>`**: see
  [Choosing the microphone's codec](#choosing-the-microphones-codec-issue-86).
- **`--headset-mic-toggle <on_s>,<off_s>[,<on_s>,<off_s>...]`** (development /
  testing): turns headset mode on and off at those times (in seconds) during a
  classic stream, through `Service::set_headset_mic`. `Service::set_voice_offered` makes the
  stack offer voice from the start.

### Language keys

In all 8 files. Hints stay under 120 characters.

| Key | Text |
|-----|------|
| `ui.headset_mic` | "Headset microphone" |
| `ui.headset_mic_hint` | |
| `ui.mic_output` | "Microphone output" |
| `ui.headset_mic_quality` | The quality warning: classic devices play at call quality, LE Audio devices at the microphone's preset |
| `ui.headset_mic_no_output` | No output device chosen |
| `status.voice_codec` | "Voice: %s" |
| `codec.cvsd`, `codec.msbc`, `codec.lc3_swb` | Codec names ("lc3" shows as plain "LC3") |
| `error.headset_mic_loop` | The feedback-loop refusal, a status message |
| `status.headset_mic_failed`, `status.headset_mic_output_failed` | |

## Choosing the microphone's codec (issue #86)

With Auto-select (`Settings.auto_codec`) off, the user chooses the
microphone's codec on the Codecs screen. With Auto-select on, the choice
stays in the profile but is not used (as with the A2DP codec).

Profile fields, both `#[serde(default)]` and written only when set:

| Field | Meaning |
|---|---|
| `voice_codec` | Classic devices: `"cvsd"`, `"msbc"`, `"lc3_swb"`; `""` = none chosen (Auto). The best call codec the voice link may use. |
| `mic_rate` | LE Audio: the microphone's sampling rate in Hz; 0 = none chosen (Auto). |

### HFP

`Profile::voice_codec_in_force` -> `StreamRequest::voice_codec`.

- The session passes the codec to the stack once at startup
  (`HeadsetMode::offer_codecs` -> `BtHost::voice_codec(Some(hfp_id))`).
  `Voice::start` applies it again before each audio connection.
- `bt_host::voice::ag_codecs(max)` limits the AG's codecs to the chosen one
  and those below it. Ids are the quality order: LC3-SWB 3 > mSBC 2 > CVSD 1.
  They are set with `hfp_ag_init_codecs` through
  `bluecaster_hfp_ag_set_codecs`.
- BTstack then suggests (+BCS) the best of these that the headphones listed,
  or CVSD if there is none. If the headphones lack a codec, the next lower
  one is used.
- A codec negotiated earlier on the same service level connection would be
  reused: `hfp_ag_setup_audio_connection` skips +BCS once
  `HFP_CODECS_EXCHANGED`. So the shim sets `HFP_CODECS_RECEIVED_LIST` on an
  idle connection to force a new negotiation.
- The SDP record keeps listing every codec.
- A stack without voice (battery only) is left unchanged.
- **Saving**: a save that changes only the call codec takes the in-place path
  of headset mode (`only_headset_mic_differs`,
  `Service::set_headset_mic(mode, output, voice_codec)`).
  - The session offers the new codecs, and closes any link that is up (or
    opening) with a different codec.
  - The next tick reopens the link; A2DP plays in between.
  - Turning Auto-select on or off does the same for the profile in use
    (`mic_choice_matters`).

### LE Audio

`Profile::mic_rate_in_force` -> `LeRequest::mic_rate` ->
`le_audio::plan::StreamRequest::source_rate`.

- `plan_source` takes the first fitting source preset at that rate, or the
  first fitting preset at any rate if there is none (logged).
- `SourcePlan::rates` lists the rates of the fitting presets in the order
  they are tried (Auto's first). The session reports them as
  `StreamStatus.mic_rates` (`ServiceEvent::MicRates`).
- A change sets up the stream again (`HeadsetChange::Restart`), as does
  toggling Auto-select while a rate is chosen.
- The microphone is always mono; there is no channel choice.

### UI, CLI and emulator

- **UI** (`screens/codecs.rs`): the call codec cards are shown while the call
  link is open. They work like the A2DP cards:
  - with Auto-select off, the user picks one;
  - with Auto-select on, they offer to turn Auto-select off;
  - the card marked as chosen is the codec in use.
- **LE Audio in the UI**: a device with an active microphone gets a
  **Microphone** heading and an LC3 card.
  - The card's "..." picks the rate from `mic_rates`; Auto uses the first
    rate.
  - Mono is read-only.
  - With Auto-select on, the card shows the rate in use.
- **CLI**: `--voice-codec`, `--mic-rate`.
- **Emulator**:
  - `run_test.py --voice lc3swb-msbc`: the HF offers LC3-SWB, mSBC is chosen;
  - `--le-audio mic-rate-16k`: 16 kHz chosen from 16 / 32 kHz.

## Auto mode

`"auto"` opens the microphone only while an application is recording from
the microphone output. Otherwise the stream plays at full quality: A2DP on
classic devices, the media configuration on LE Audio devices.

- **What pairs**: `win_sys::audio_policy::capture_sessions_active(render_id)
  -> windows::core::Result<Option<bool>>`, through
  `audio_capture::mic_capture_active(id) -> Result<Option<bool>,
  CaptureError>` (which initialises COM itself).
  - First choice: the active capture endpoints in the microphone output's
    container (`PKEY_Device_ContainerId`, e.g. a USB headset's own
    microphone).
  - When there are none: those of the same adapter
    (`PKEY_DeviceInterface_FriendlyName`: "VB-Audio Virtual Cable" for both
    "CABLE Input" and "CABLE Output").
  - The null container `{00000000-0000-0000-ffff-ffffffffffff}` (internal and
    software devices share it) and an all-zero one match nothing. Otherwise
    every built-in microphone would pair with the cable.
  - `Some(true)`: an audio session on one of them is
    `AudioSessionStateActive` (an app has started capturing), excluding this
    process's own sessions.
  - `None`: no capture endpoint pairs. Logged once as a warning and treated
    as nobody recording.
  - An error (the output is gone) is also treated as nobody recording and
    logged once.
- **Who records**: when Auto turns on, the log names each recording session's
  executable (file name only) and capture endpoint
  (`audio_capture::mic_recorders` over
  `audio_policy::capture_session_recorders`). This distinguishes an app from
  a Windows meter or "Listen to this device".
- **The watcher** (`voice.rs` `Watcher`, the default): a dedicated thread
  checks every 50 ms (`AUTO_WATCH_EVERY`) through
  `audio_policy::CaptureSessions`.
  - The paired capture endpoints and their session managers are looked up
    once, so a check takes ~0.5 ms instead of ~1.2 ms.
  - It applies the hysteresis below and wakes the session on each change.
  - On hardware (XM4, 5 cycles), Auto detected a recording 52-76 ms after it
    started (150-190 ms with the tick).
- **The poll** (Developer > Stream > Codec settings > Microphone "Auto: look for
  recording apps only every 200 ms", `DevOverrides::auto_mic_tick_poll`):
  checks on every session tick (200 ms; `AUTO_POLL`, a full look-up each
  time), as BlueCaster did before the watcher.
  - Windows reports a recording's start and end immediately (measured with
    the `watch_capture` win-sys example). So the only delay comes from the
    check and the hysteresis below.
  - The output is resolved once per mode or output change, not on every poll.
- A WAV `mic_output` always counts as being recorded (the CLI's test path).
- **Hysteresis**: the first poll that sees a recording turns the voice link
  on. The stream returns to A2DP only after the polls have seen no recording
  for 500 ms (`AUTO_IDLE`).
  - Previously 2 s, then 1 s, until issue #86 asked for switching back to be
    as fast as switching to the microphone.
  - So an app that reopens the device does not bounce the link.
  - When Auto closes the link, the status returns to plain Streaming (no
    message). `StreamStatus.voice` is None while Auto is idle.
- **A slow stream after a voice link** (`bt_host::esco_watch`): the bit rate
  is lowered (`StreamStatus.slow_link`, the warning under the codec).
  - It stays lowered until the next voice link, or until the user changes
    another stream setting.
  - BlueCaster no longer retries the full bit rate on a timer, or opens its
    own voice link to fix it.
- **`held_off`** (after a failure or a refusal) is cleared only by a mode or
  output change, not by Auto switching on and off.
- **Hanging up**: if the headphones hang up in Auto, the link stays closed
  until recording stops. The next recording then reopens it. In On, hanging
  up ends headset mode for the request, as before.
- **LE Audio** (`le_stream.rs`, issue #86): the same `AutoWatch` (the
  watcher thread or the poll) runs on the LE session's tick.
  - `stream_request` asks for the conversational configuration only for
    On. Auto connects without the microphone (`mic_live` false).
  - A recording seen: the stream is set up again with the microphone on
    the same links (`stream_to`, the path of a stalled CIS). The ASEs are
    released and configured again; the sound pauses for that time.
  - No recording for `LE_AUTO_IDLE` (3 s, on top of `AUTO_IDLE`): set up
    again without it. Longer than classic because every switch is a gap
    in the sound.
  - No switch while a set member is looked for, rejoins, or the stream is
    lost or being rebuilt. A reconnect uses the current state (with the
    microphone while an app records).
  - The earbuds refuse the stream with the microphone: the existing
    fallback plays on without it (`mic_refused`, "status.headset_mic_failed"),
    and Auto stops asking for the rest of the session. No set-up loop.
  - The `mic_conflict` check runs once at the start, as for On: an output
    that feeds the stream leaves the microphone off.
  - A profile on Auto that gets a cable keeps Auto (`give_mic`); before,
    an LE Audio profile went Off so the microphone would not open by itself.
  - Unit-tested: `auto_adds_the_microphone_at_once_and_removes_it_after_a_pause`.
    Not tested on LE Audio hardware.
- **The emulator** cannot test the detection: there are no Windows capture
  sessions there.
  - `run_test.py --voice cvsd-auto` runs `--headset-mic auto` with a WAV
    output. It checks Auto's "an application records" log line in addition
    to the cvsd checks.
  - The pairing rule and the hysteresis are unit-tested
    (`capture_endpoints_pair_by_container_then_adapter`,
    `auto_turns_on_at_once_and_off_after_two_idle_seconds`).
  - The ignored `win-sys` test `print_capture_sessions` prints each output's
    pairing and result on a real PC. Record "CABLE Output" to see
    `Some(true)`.

## Voice audio plumbing (crate `app/src/crates/voice-link`)

- `#![forbid(unsafe_code)]`.
- Dependencies: `wasapi`, `audio-capture` (for `Format`, `Sink`,
  `render_devices`), `rtrb`, `tracing`, `btstack-sys` / `lc3-sys` (codecs),
  `win-sys` (COM apartment, MMCSS), `thiserror`.
- `voice_link` is in `OWN_TARGETS` in `app/src/core/src/logging.rs`.

```rust
/// PCM going to the Windows render endpoint (the headset microphone).
pub struct Renderer { .. }
impl Renderer {
    /// Opens the render endpoint `device_id` ("" = the default output;
    /// WASAPI shared, event-driven, autoconvert on, MMCSS "Audio" thread
    /// "voice-render"), consuming mono i16 at `rate` Hz. Silence until
    /// `prefill_ms` is queued and on underrun; drift control (below).
    pub fn open(device_id: &str, rate: u32, prefill_ms: u32) -> Result<Renderer, RenderError>;
    /// The producer side: lock-free, callable from the BTstack or decode
    /// thread. The first call hands out the queue's producer; a later one
    /// is detached and only counts its pushes as overflow.
    pub fn producer(&self) -> PcmProducer;
    pub fn stats(&self) -> RenderStats;
    pub fn ended(&self) -> bool;              // device removed or failed
    pub fn end_error(&self) -> Option<&str>;
}
pub struct PcmProducer { .. }
impl PcmProducer { pub fn push(&mut self, mono_i16: &[i16]) -> usize /* frames accepted */; }
/// The same queue without a device (tests, tools)
pub fn pcm_channel(capacity: usize) -> (PcmProducer, PcmConsumer);
/// The microphone into a mono 16-bit WAV file ("voice-wav" writer thread)
pub struct WavSink { .. }
impl WavSink {
    pub fn create(path: &Path, rate: u32) -> io::Result<WavSink>;
    pub fn producer(&mut self) -> Option<PcmProducer>; // once
}

/// Capture -> mono i16 at a fixed rate, for the uplink (audio_capture::Sink;
/// the capture is opened at `preferred_rate = rate`, a windowed-sinc
/// resampler covers a capture that still differs)
pub struct UplinkSink { .. }
impl UplinkSink { pub fn new(rate: u32, capacity_ms: u32) -> (UplinkSink, UplinkConsumer); }
impl UplinkConsumer {
    /// Pops up to `out.len()` mono samples; zeros when short (an underrun).
    /// Never blocks.
    pub fn pop(&mut self, out: &mut [i16]) -> usize;
}

/// HFP voice codecs over SCO payloads
pub enum VoiceCodec { Cvsd, Msbc, Lc3Swb } // rate(), from_hfp_id(), hfp_id(), name()
pub struct VoiceEncoder { .. } // new(codec), fill(&mut UplinkConsumer, &mut [u8]), stats()
pub struct VoiceDecoder { .. } // new(codec), decode(payload, status, &mut PcmProducer), stats()
```

### Codecs

The codec primitives come from `btstack-sys` (`btstack_sys::voice`, C glue in
`csrc/voice_codecs.c`), except LC3-SWB.

| Codec | Primitives | Encoder output |
|-------|------------|----------------|
| CVSD | `CvsdPlc` (`btstack_cvsd_plc`, in pieces of at most 60 samples) | 16-bit LE PCM |
| mSBC | `MsbcEncoder` / `MsbcDecoder`: the Bluedroid SBC encoder / decoder through BTstack's instance API, mSBC mode. The decoder does H2 sync and `btstack_sbc_plc` itself | H2 header + 57-byte frame + 1 padding byte per 120 samples |
| LC3-SWB | `lc3_sys::{Lc3Encoder, Lc3Decoder}` (32 kHz, 7.5 ms, 58 octets), with H2 framing / sync in Rust (`voice_link::h2`) | H2 header + 58-byte frame per 240 samples |

- The Bluedroid encoder is always compiled. Feature `sbc-reference` adds only
  `csrc/sbc_reference.c`.
- Any packet status flag other than 0 is concealed.

## Microphone output, shared by both paths (core `voice.rs`)

```rust
pub enum MicTarget { Device { id: String, name: String }, Wav(PathBuf) }
impl MicTarget {
    pub fn device_id(&self) -> &str;     // "" for a file
    pub fn nth(&self, n: u32) -> MicTarget; // x.wav, x-2.wav, ... for later LE streams
}
/// id, friendly-name part, ".wav" path; None / "": the default output.
/// None when there is no output device at all.
pub fn resolve_mic_output(spec: Option<&str>) -> Option<MicTarget>;
/// profiles::mic_output_conflicts against the default output now
pub fn mic_conflict(target: &MicTarget, source: &SourceRequest) -> Option<&'static str>;
pub enum MicOutput { Device(Renderer), Wav(WavSink) }
impl MicOutput {
    /// Renderer at `rate`, prefill 40 ms, or the WavSink
    pub fn open(target: &MicTarget, rate: u32) -> Result<MicOutput, String>;
    pub fn producer(&mut self) -> Option<PcmProducer>;
    pub fn ended(&self) -> Option<String>;
}
```

- **Classic session**: opens the output at the HFP codec's rate once the audio
  connection is up.
- **LE session**: opens it at the microphone's LC3 rate when the stream starts
  (`le_stream::LeMicPath`). The le-decode thread's `PcmOut` is a small adapter
  around the `PcmProducer`.

## SCO transport (crates `hci-transport`, `win-sys`, `btstack-sys`)

`btstack_config.h` has `ENABLE_SCO_OVER_HCI`, `ENABLE_HFP_WIDE_BAND_SPEECH`,
`ENABLE_HFP_SUPER_WIDE_BAND_SPEECH`.

{: .warning }
`ENABLE_SCO_OVER_HCI` is not harmless. BTstack has no run-time switch for
the commands it adds to HCI init.

With `ENABLE_SCO_OVER_HCI`, BTstack's HCI init sends:

- Write Synchronous Flow Control Enable and Write Default Erroneous Data
  Reporting, to every controller that lists them (hci.c, the init step
  `HCI_INIT_WRITE_SYNCHRONOUS_FLOW_CONTROL_ENABLE` and the one after it);
- BCM Write SCO PCM Int (SCO routed over HCI), to Broadcom controllers.

### SCO hidden

**SCO hidden** (`btstack-sys/src/transport.rs`) is the default for every run.

- The transport clears those two supported-commands bits (octet 10 bit 4,
  octet 18 bit 3) in the controller's Read Local Supported Commands answer,
  before BTstack sees it. LE hidden does the same for LE.
- So a stack without voice initializes exactly as it did before this
  feature.
- `Stack::set_sco_hidden(false)` (bt-host, before HCI init, when
  `HostConfig::voice`) reveals them.
- extern/btstack is not patched.
- The Broadcom command depends only on the manufacturer and is still sent
  (see the hardware checklist).

### `HciBackend`

`HciBackend` (`btstack-sys/src/transport.rs`):

```rust
/// BTstack's set_sco_config: voice setting and number of SCO connections.
/// The USB backend starts/stops the isochronous pipes here.
fn set_sco_config(&mut self, voice_setting: u16, connections: u8) {}
/// An "H2" (USB isochronous) transport: BTstack then sizes SCO payloads to
/// 3 ms of audio and uses the transport's HCI_EVENT_SCO_CAN_SEND_NOW.
fn is_h2(&self) -> bool { false }
/// SCO data can flow now (USB: interface 1 claimed and its pipes run);
/// read when an audio connection comes up, after set_sco_config
fn sco_ready(&self) -> bool { true }
```

- USB is an H2 transport **only when the stack offers voice**:
  `UsbTransport::with_sco(HostConfig::voice)` (bt-host `backend()`).
- Without voice, interface 1 is not claimed and the backend is a plain async
  one, as before this feature.
- `Stack::transport_is_h2()` and `Stack::sco_ready()` expose both values to
  bt-host.

### shim.c and the Rust API

- shim.c keeps `transport_sync` / `transport_async` for non-H2 backends. It
  adds `transport_h2` (`"H2_BLUECASTER"`), chosen by `is_h2()` at install.
- Before any SCO can-send request, shim.c registers a SCO packet handler that
  forwards to Rust as `SOURCE_SCO`.
- The TCP backend carries packet type 3 both ways.
- Rust API (`btstack-sys/src/stack.rs`):
  - `hfp_ag_init(voice)`: voice = codec negotiation, eSCO S4; false = the
    battery-only AG;
  - `sco_send`, `sco_request_can_send_now`, `sco_packet_length`,
    `hfp_ag_audio_connect`, `hfp_ag_audio_release`.
- `sco_send` copies into HCI's outgoing buffer. Call it only on
  `HCI_EVENT_SCO_CAN_SEND_NOW`.
- The voice AG's SDP record gets its wide band speech / LC3-SWB bits, even
  though `hfp_ag_create_sdp_record_with_codecs` tests the HF's codec
  negotiation bit (7) instead of the AG's (9). shim.c adds bit 7 only to the
  features it passes to the record builder.

## HFP audio (crate `bt-host`)

`HostConfig::voice` offers codec negotiation, mSBC, LC3-SWB and eSCO S4 in the
HFP AG; off = the battery-only AG.

- `Service::host_config` sets it when the starting classic request is in
  headset mode, after `set_headset_mic(true, ..)`, or with
  `set_voice_offered`.
- `ensure_host` restarts a running stack without voice when voice is wanted.

```rust
pub enum VoiceEvent {
    Established { codec: u8, sco_handle: u16, rx_len: u16, tx_len: u16 },
    Released,
    Failed { status: u8 },
}
impl BtHost {
    pub fn voice_start(&self, tx: Box<dyn VoiceTx>, rx: Box<dyn VoiceRx>) -> Result<(), HostError>;
    pub fn voice_stop(&self) -> Result<(), HostError>;
    pub fn voice_enabled(&self) -> bool;
    /// What voice_start would answer, opening nothing
    pub fn voice_check(&self) -> Result<(), HostError>;
    /// An audio connection the headphones opened gets tx / rx
    pub fn voice_attach(&self, tx: Box<dyn VoiceTx>, rx: Box<dyn VoiceRx>) -> Result<(), HostError>;
}
pub trait VoiceTx: Send { fn fill(&mut self, out: &mut [u8]); }
pub trait VoiceRx: Send { fn packet(&mut self, payload: &[u8], status: u8); }
pub enum HostError { NotEnabled, NotConnected, Busy, Refused(u8), NoAnswer }
```

`voice_start` fails with:

| Error | When |
|-------|------|
| `NotConnected` | Until the service level connection is up (callers retry) |
| `NotEnabled` | Without `HostConfig::voice` |
| `Busy` | While the headphones' own audio connection is open |
| `Refused(0xFF)` (`NO_SCO_PATH`) | The controller cannot carry SCO over the transport (see [below](#the-sco-path-is-checked-before-btstack-sizes-a-packet)) |

- `VoiceTx::fill` gets `sco_packet_length - 3` bytes on every SCO
  can-send-now (TCP / emulator: 60; USB H2: 48 / 24).
- `VoiceRx::packet` gets every received payload.
- `Released` comes once, after whichever comes first:
  - `voice_stop`;
  - a release by the headphones;
  - the SCO link's HCI Disconnection Complete;
  - the service level connection going down.

### Frames start on a frame boundary of the link (#86)

**The problem**: over USB, a transparent SCO packet carries 24 bytes, while an
mSBC / LC3-SWB frame is 60. The session arms the encoder a few packets after
the link is up. So the first frame used to start 0, 12, 24, 36 or 48 bytes
into a frame, at a different offset on every link.

**The fix**: `ShellTx` (core `voice.rs`) counts the bytes sent since the
link's first one. It sends zeros up to the next multiple of 60 before the
encoder's first byte. It does so again after zeros for a busy slot, or after
a packet that was not sent (`VoiceTx::unsent`).

- The link's last log line reports:
  - the stream offset when the frames started;
  - how often they were realigned to a boundary;
  - how many packets of zeros were sent while the slot was busy.
- "SCO link: ..." has the interval and retransmission window of Synchronous
  Connection Complete.
- The emulator sends 60 bytes per packet, so its frames always start on a
  boundary. A unit test covers the 24-byte case.

### The SCO path is checked before BTstack sizes a packet

**Why**: on an H2 transport, `hci_get_sco_packet_length_for_connection`
asserts that the controller's SCO data packet length holds 3 ms of audio.
That is 24 samples × 2 bytes for 16-bit CVSD = 48, and 24 for transparent
mSBC / LC3-SWB. `HAVE_ASSERT` aborts the process.

**How**: bt-host reads the length from the Read Buffer Size answer
(`btstack_sys::events::read_buffer_size`, seen by `HostApp::handle_hci`
during HCI init; the emulator reports 60 × 8). `voice::sco_fits(h2, codec,
len)` decides:

- **`voice_start` / `voice_check`**: `Refused(NO_SCO_PATH)` on H2 when no
  codec fits (length below 24, 0, or Read Buffer Size not seen). HeadsetMode
  gives up with `status.headset_mic_failed`.
- **Our own `Established`**: when the negotiated codec does not fit, or
  `sco_ready()` is false (the pipes did not start):
  - the audio connection is released;
  - `Failed { status: NO_SCO_PATH }` is sent;
  - `sco_packet_length` and `sco_send` are never called for it.
- **The headphones' own `Established`**: reported as before but marked
  unusable. Nothing is sent, and `voice_attach` answers `Refused`.
- **Ten failed `sco_send`s in a row** (or a packet length of 3 or less):
  `Failed { status }` once, and no more can-send-now requests. The caller
  closes the link (HeadsetMode: back to A2DP).
- **A `voice_stop` whose release BTstack refuses** (status != 0): no RELEASED
  would follow, so the state is cleared and `Released` is sent immediately.
  The same applies to the release triggered by the A2DP signaling release.

Not covered: the USB SCO thread may stop later (unplug, I/O errors). The
transport then stops issuing send tokens without any send failing. The link
stays silent until it is switched off or the whole adapter fails.

## LE Audio source ASEs (crates `le-audio`, `bt-host/src/le`, `pipeline`, core `le_stream.rs`)

- **Reading the device**: `read_device` reads Source PAC and Source Audio
  Locations, and subscribes to source ASE notifications
  (`LeDevice::source_pacs`, `source_locations`).
- **The plan**: `plan::StreamRequest::conversational` adds a source direction
  to the plan.
  - On the first sink CIS of each device: `CisPlan::source_ase:
    Option<SourceDir { ase_id, channels, allocation, octets }>`.
  - A set member with source ASEs only gets a source-only CIS.
  - `StreamPlan::source: Option<SourcePlan>`.
  - `source_note` says why a requested microphone is missing; the stream then
    plays without it.
- **Source presets**: `32_2_1, 32_1_1, 24_2_1, 24_1_1, 16_2_1, 16_1_1`, those
  with the sink preset's frame duration first.
  - With a high-reliability sink preset (`48_6_2` etc.), the `_2` twin with
    the same rate and octets (`32_2_2`) is used, so the CIG keeps a single
    latency class. A 10 ms microphone made the controller pick a 10 ms ISO
    interval, and EarFun refused the second CIS (#86).
  - GMAP (UGTs with the Source feature) puts `32_1_gs, 32_2_gs, 48_1_gs,
    48_2_gs` first.
- **Contexts**: Conversational (GMAP: Game + Conversational) on the source
  ASEs, and alongside Media on the sink ASEs where available.
- **CIG**: `max_sdu_p_to_c`, `rtn_p_to_c`, `phy_p_to_c`, the P->C SDU
  interval.
  - Both directions ask for the larger of the two presets' max transport
    latency. Each is still capped by its ASEs' preference.
  - Why: with 95 ms for `32_2_2` next to 100 ms for `48_6_2`, a MediaTek
    MT7925 switched from the 30 ms ISO interval it uses for media (98 ms
    transport latency) to 10 ms, and EarFun earbuds refused the second CIS
    (#86).
- **Retry**: if a stream with the microphone fails, it is set up again
  without the microphone on a new link (`le_stream.rs`). On the same link,
  the EarFun earbuds left ASE 2 in Enabling after refusing the CIS.
- **ASE states**: source ASEs go through Config Codec / QoS / Enable. The
  client writes Receiver Start Ready once all CIS are up, and Receiver Stop
  Ready on Disable. `IsoSender` gets only CIS with a C->P direction.
- **Receive**: `LeCore::on_iso` routes HCI ISO data packets to `IsoRx` (a
  ring producer, `le/iso_recv.rs`). `LeStreamStarted::rx:
  Option<LeRxHandle>` holds the consumer, the streams and the LC3 parameters.
- **Decode**: `pipeline::le_rx` ("le-decode" thread):
  - per source CIS, a sequence-number jitter buffer (prefill two SDU
    intervals);
  - one LC3 decoder per channel, with PLC;
  - a mono mix, one frame per call into a `PcmOut`;
  - data-driven: it has no clock.
- **TMAS / GMAS**: TMAS always claims Call Gateway + UMS (0x0005), and GMAS
  UGG Features 0x07 (static GATT values).

## As implemented

### USB SCO (W1)

Compile-tested only. `UsbTransport` is an H2 transport and ports BTstack's
`platform/windows/hci_transport_h2_winusb.c`.

- **Interface 1** is claimed through nusb at open. nusb is vendored as 0.2.8
  plus `Interface::winusb_handle()` (see `app/src/crates/nusb/SOURCE.txt`),
  wired by `[patch.crates-io]`.
- **Alternate settings**: `set_sco_config` selects alternate setting 1/2/3
  (8-bit voice) or 2/4/5 (16-bit) for one to three links. It then starts a
  `usb-sco` thread.
- **The `usb-sco` thread**:
  - keeps 8 isochronous reads of 3 ms in flight (`WinUsb_ReadIsochPipeAsap`,
    continuing the stream);
  - reassembles the IN byte stream into SCO packets;
  - sends each outgoing SCO packet as one `WinUsb_WriteIsochPipeAsap`, up to
    20 queued or in flight (60 ms);
  - issues `HCI_EVENT_SCO_CAN_SEND_NOW` while there is room;
  - stops with no link left, and alternate setting 0 is selected.
- **WinUSB calls** are in `win-sys/src/usb_isoch.rs`. Their OVERLAPPEDs set
  the low bit of `hEvent`, so nusb's completion port never sees them.
- **Only a stack with voice** gets an H2 USB transport (`with_sco`; `is_h2`
  is read at install, before open) and claims interface 1.
- **Without a claimable interface 1**:
  - SCO is refused (`can_send`) and dropped (`send`, still reported as sent
    so BTstack's buffer is freed);
  - `sco_ready()` is false, so bt-host gives up the audio connection at
    Established instead of letting it stall without send tokens.
- **Packet counts**:
  - high speed adapters: one packet per 2^(bInterval-1) microframes, rounded
    to whole 1 ms frames (bInterval 1: 24 packets per 3 ms read);
  - full speed (most adapters): 3 packets per read;
  - unknown speed counts as full speed.

Unit tests: alternate setting choice, packet sizes, SCO reassembly (also
across failed isochronous packets), send token accounting, packet counts for
both speeds.

### voice-link (W2, W3, W6)

- **`Renderer` queue**: max(4 x prefill, 250 ms).
- **`RenderStats`**: `{ frames_written, silence_frames, underruns, overflow,
  dropped, duplicated, queued }` (frames = mono samples at the voice rate).
- **Drift control** (`drift.rs`, renderer and uplink alike):
  - compares the trough of the queue level over 200 ms against the prefill,
    ± the tolerance (renderer: one device period; uplink: 10 ms);
  - at most 0.25 % correction per window;
  - a trough more than twice the tolerance below the prefill triggers one
    re-prime (`Adjust::Reprime`);
  - the first window after (re)priming moves the level to the prefill plus
    half the tolerance in one step (at most a tolerance's worth).
  - Why the one-step move: a late input block then only lowers the trough, so
    the level keeps headroom below the target, and a loaded machine no longer
    causes small corrective steps. Before it, the CVSD uplink on the emulator
    repeated 4 samples every 200 ms after the start, audible as clicks.
- **`UplinkConsumer`** sends zeros until 30 ms are queued (at the start and
  after an underrun). `queued()`, `stats() -> UplinkStats`, `rate()`.
- **`voice_link::h2`**: `H2Framer`, `H2Sync` (a port of BTstack's
  `hfp_h2_sync`: bad or unsynchronised bytes come out as one `Bad` per 60).
- **Logs**: 10 s debug summaries "voice link: render ...", "voice link:
  uplink ...", "voice link: downlink ...".

### Headset mode in a classic session (W3; `crates/core/src/voice.rs`, `HeadsetMode`, driven from `stream.rs`)

#### Events

- The host-events thread queues `HostEvent::Voice` for the session
  (`Inner::take_voice_events`) and wakes its tick.
- `take_voice_change()` is polled like `take_source_change()`.
- The session emits `ServiceEvent::Voice(Option<ipc::VoiceStatus>)`.
  `on_service_event` sets `StreamStatus.voice` from it.

#### Switching on

On each tick while the link is healthy, until it works or BlueCaster gives
up:

1. `host.voice_check()`:
   - NotConnected is retried for up to 20 s (the service level connection
     comes after A2DP);
   - Busy waits for the headphones' own Established;
   - anything else (NotEnabled, Refused: no SCO path) gives up with
     `status.headset_mic_failed`.
2. Resolve the output (a device enumeration, not on every tick of the wait).
3. Refuse with `error.headset_mic_loop` if `mic_conflict` reports a loop. This
   is a Streaming status message; the stream continues.
4. Stop the capture and the encode thread.
5. `host.stop_stream()` (AVDTP Suspend, link kept).
6. `host.voice_start(tx, rx)`.

#### Arming

- tx / rx are shells around `Arc<Mutex<Option<..>>>` slots. They send silence
  and drop packets until armed.
- On `Established{codec}`, the session thread:
  - opens the `MicOutput` at the codec rate;
  - opens a capture of the current source at `preferred_rate = codec rate`
    into an `UplinkSink` (200 ms);
  - installs encoder + uplink and decoder + producer under the lock.
- The BTstack thread only uses `try_lock`. Contention happens only while
  arming / disarming and costs one packet of silence.
- The armed path allocates nothing.

#### Switching off and failures

These end the voice link:

- Off;
- `Released`;
- `Failed`: before Established, bt-host has already closed the link; after
  Established, SCO stopped flowing (`voice_stop`);
- no Established within 10 s;
- the render device ending;
- an output that does not open.

The steps:

1. `voice_stop` (when asked for).
2. Disarm.
3. `host.start_stream()` + a fresh encoder and pipeline + the A2DP capture
   again (`A2dpSide::resume`, the steps a reconnect takes).

- If the resume fails, the session ends with its error.
- Failures report `status.headset_mic_failed` /
  `status.headset_mic_output_failed`, and keep headset mode off until the
  next change.
- **Released by the headphones while on**: back to A2DP, and the request is
  cleared (as if switched off). So a headset that hangs up is not reopened in
  a loop. Saving the setting again or starting a new stream reopens it.

#### An audio connection the headphones open

If the headphones open the audio connection themselves (a voice assistant or
call button) while headset mode is on (with no conflict), BlueCaster takes it
over (`voice_attach`) and arms it. Otherwise the decision depends on the
stack:

- **Started with voice** (headset mode in force, `host.voice_enabled()`):
  `voice_stop` closes it, since nothing would use it.
- **Started without voice** (headset mode off, or muted): it is **left
  alone** and logged once per session ("no headset mode, left alone").
  - Before this branch, BTstack accepted such links and BlueCaster ignored
    them.
  - Closing them would break the headphones' own button for every user.
  - Without voice the transport is not H2, so BTstack's SCO length assert
    cannot fire for it.

#### Link loss, source changes and saving

- **Link loss while on**: the voice link is dropped, the A2DP capture is
  restarted, and the normal reconnect rebuilds the pipeline. Headset mode
  stays requested, so the reconnected stream opens the voice link again.
  Stale voice events are dropped after the reconnect.
- **Session end**: `voice_stop`, no resume.
- **While on**:
  - a source change restarts only the uplink capture;
  - a bitpool change only updates the encoder config A2DP resumes with;
  - the A2DP capture's reopen / app-attach logic is paused.
- **Application source**: one that was not running when the link came up, or
  has exited since (its process is gone or the capture ended), is checked for
  at most once a second (`app_recheck_due`). The uplink captures it again
  once it is running; silence until then. A process whose capture failed is
  not retried.
- **`Service::set_headset_mic`** waits for the service's `control` lock. So a
  brief holder, such as another in-place change, no longer turns the save
  into a profile restart.
  - When no stream is streaming, it returns false immediately.
  - So a start or stop in progress (which holds `control` until the old
    session has ended) is waited for only if it begins between that check and
    taking the lock.
  - The session thread itself never takes `control`, so there is no deadlock
    with it.
- **Off clears `voice_wanted`**: the running stack keeps offering voice
  (`ensure_host` restarts only when voice is wanted and missing), but a stack
  started later does not.
- **Logs**: "voice: ..." (switching, codec, "A2DP suspended / resumed", a
  10 s summary, "voice: <codec> link down after N s: ..."), plus voice-link's
  own summaries.

### LE Audio microphone (W4, W6; `crates/core/src/le_stream.rs`)

- **Before the stream is set up**, `le_mic_target(headset_mic, mic_output,
  source)` resolves the output and runs the feedback-loop check.
  - With no output device (`status.headset_mic_output_failed`) or a conflict
    (`error.headset_mic_loop`), the stream runs without the microphone. No
    conversational configuration is requested.
  - The stream then shows that message as the Streaming status.
- **After each (re)start**, `start_mic` opens the output at the microphone's
  rate and starts the le-decode thread into it.
  - `MicTarget::nth`: a stream set up again writes `x-2.wav`, ...
  - The session reports `VoiceStatus { codec: "lc3", link: "le", rate,
    mic_device_id }`, and None when the microphone stops (link loss, session
    end).
  - An output that does not open, or a render device that goes away later,
    stops only the microphone (`status.headset_mic_output_failed`). The
    stream continues.
- **Stopping**: the decode thread first (so everything received is decoded),
  then the output (so a WAV file is finalized).
- **CLI**: the LE flow (`cli.rs` `le_run`) uses the same `le_mic_target` /
  `start_mic` and prints "Microphone: LC3 at N Hz -> <target>".

## Emulator (tools/emu)

### HFP

`emu_sink.py --hfp [cvsd|msbc|lc3swb]` adds an HF role (`hfp_audio.py`:
`HfpEmuController`, `HfSide`; Bumble `HfProtocol`, HF SDP record, codec
list).

- It accepts the AG's audio connection, sinks SCO and sends a 1.5 kHz tone
  back.
- For mSBC / LC3-SWB, the tone is four frames from BlueCaster's own encoders
  (`tools/emu/voice_frames.py`). They are generated by `cargo run -p
  voice-link --example emu_voice_frames` and checked by
  `voice-link/tests/emu_frames.rs`.

Emulator facts:

- **BTstack's non-H2 SCO path on TCP**:
  - The emulated controller lists Write Synchronous Flow Control Enable.
    (`hfp_audio.py` would turn it on and send Number Of Completed Packets per
    SCO packet.)
  - But its features say "no BR/EDR" (octet 4 bit 5, Bumble's default), so
    `hci_classic_supported()` is false during HCI init.
  - BTstack therefore skips its classic init steps, the SCO commands
    included. The HCI captures have no 0x0C2F / 0x0C5B, with or without
    voice.
  - BTstack then paces SCO by the packets it receives (`sco_tx_ready`), which
    the controller sends in its 7.5 ms interval.
  - Packets per second each way: 267 (CVSD), 133 (mSBC, LC3-SWB).
  - So the emulator cannot show the SCO init commands. Its captures do show
    SCO hidden at work: octet 10 of Read Local Supported Commands as BTstack
    saw it is 0xF4 with voice, 0xE4 without.
- **eSCO only** on the bus. Synchronous Connection Complete reports interval
  12 slots, window 2, 60-byte packets. BTstack picks S4 (CVSD) and T2 (mSBC,
  LC3-SWB).
- **HF variants**:
  - `cvsd`: no codec negotiation;
  - `msbc`: offers CVSD + mSBC;
  - `lc3swb`: offers CVSD + mSBC + LC3-SWB.

### `run_test.py --voice`

`run_test.py --voice [cvsd|msbc|lc3swb|cvsd-roundtrip|cvsd-auto]` (base port
+ 400) runs `--headset-mic --mic-output <out>/mic.wav`. It checks:

- the negotiated codec in both logs;
- SCO both ways in both captures;
- "Voice: <codec> at <rate> Hz" in BlueCaster's output;
- the sink's verdict on what BlueCaster sent. cvsd: the test tone mixed to
  mono in 90 % of the 20 ms blocks of the last 3 s. msbc / lc3swb: H2 frames
  in sequence;
- that mic.wav contains the HF's 1.5 kHz tone.

`cvsd-roundtrip` runs `--headset-mic-toggle 3,6`. It also checks:

- "voice: A2DP resumed";
- A2DP media for at least 2 s after the last SCO packet;
- the test tone in the last second the sink decoded.

`msbc-reopen` runs `--headset-mic-toggle 3,6,9,12` with the same checks and
expects two audio connections. The second connection skips codec
negotiation, and a busy controller once blocked it permanently (issue #944).

### LE

- `emu_le_audio_sink.py --mic [SINKS]` (1-based sink numbers, default all)
  and `--mic-rates` add a Source PAC, source contexts and a source ASE.
- The source ASE sends a 1 kHz tone (frames from the ignored test
  `mic_frames` in `app/src/crates/codec/src/lc3.rs`).
- `run_test.py --le-audio` cases `mic-stereo`, `mic-earbuds`, `mic-mono-16k`
  run `--headset-mic --mic-output <out>/mic.wav`. They check:
  - the planned microphone preset;
  - Receiver Start / Stop Ready;
  - the SDU counts at every stage;
  - mic.wav against BlueCaster's "LE Audio: microphone: N frames out", and the
    tone in it.
- `bluecaster_decode` reports a microphone as "=== Microphone N" ("Mic ..."
  labels, a mono WAV per CIS).

## Verified

### On the emulator

On the emulator only, 2026-11-08 (W6, after the integration).

`cargo test --workspace` covers the output resolution, the LE microphone
through `WavSink`, the profile's LE request and the drift control. With the
drift control, a late capture block every 250 ms needs no step after priming.

| Run | Result |
|-----|--------|
| `--voice` | 4/4. cvsd: ~1565 SCO packets each way in 6 s, the test tone ratio 0.500. msbc / lc3swb: ~782 H2 frames in sequence. mic.wav 1500 Hz at amplitude 0.244 (cvsd, msbc) / 0.260 (lc3swb). cvsd-roundtrip: A2DP resumed, both test tones in the last second |
| `--le-audio` | 44/44. 41 in the full run: `mcp-control`, `mcp-unsupported`, `gmap-media-context` failed with late SDUs only on the playback path under load, and passed on their retry. The `mic-*` cases now write through voice-link's `WavSink`: 515 SDUs from the headset, mic.wav 5.11 s with the 1 kHz tone, no gaps |
| Default codec set | 90/90. 88 in the full run: `oppo-hi-res-on` and `oppo-drop` showed RTP timestamp steps once and passed on their retry |
| `--scan` | 2/2 |
| `--link` | 8/8 |

### After the review fixes (2026-11-08)

The review fixes: H2 only with voice, SCO length check, SCO hidden, release /
failure paths, the headphones' own link left alone without voice.

| Run | Result |
|-----|--------|
| `--voice` | 4/4. cvsd ~1568 SCO packets each way, 0 send errors. msbc / lc3swb 789 H2 frames in sequence. cvsd-roundtrip A2DP resumed, both tones in the last second. "controller buffers: ACL 8 x 1021 bytes, SCO 8 x 60 bytes" parsed in every run |
| `--le-audio mic-stereo stereo` | 2/2 |
| `--codecs sbc` | 1/1 |
| `--link` | 8/8 |

- `cargo test --workspace` covers the Read Buffer Size parser, `sco_fits` /
  `check` decisions, the SCO link's disconnection, SCO hidden's bits, the
  uplink's application look-up timing and `set_headset_mic` waiting for
  `control`.
- None of the new failure paths (short SCO buffer, pipes not running, failed
  sends, refused release) can be reached on the emulator.

### On hardware (2026-11-08): TP-Link UB500 (RTL8761BU, WinUSB) + WH-1000XM4

The first real run used `bluecaster-core --cli -u 2357:0604 -d <XM4> -c sbc
--test-tone --headset-mic --mic-output ...`. Logs and `.pklg` captures are
in `C:\BC-mic-target\hw\run5..run10`.

- **HCI init with voice**: interface 1 claimed, "controller buffers: ACL 6 x
  1021 bytes, SCO 12 x 255 bytes". Without voice, the same adapter and
  headphones stream as with beta.3 (`run2-novoice.log`).
- **HFP**: the WH-1000XM4 offers CVSD + mSBC (`AT+BAC=1,2`) and takes
  `+BCS:2`.
  - The eSCO comes up in ~80 ms as **mSBC**: voice setting 0x0043, packet type
    0x0040 = EV3, 12 slots, 60-byte air packets, 27-byte HCI packets.
  - No call state and no call UI on the headphones.
- **USB SCO**: alt 1 (9-byte isochronous packets), ~333 packets/s each way.
  - 0 USB errors, 0 failed isochronous packets, 0 send errors over 30 s (9872
    sent / 9854 received).
  - The eSCO link marks ~4 % of the received packets as possibly invalid /
    lost (`status != 0`, "N bad").
  - The mSBC PLC concealed 13-46 frames per run.
- **Microphone**: a 16 kHz mono WAV with room noise (`mic1.wav`, 29.4 s).
  Rendering to "CABLE Input (VB-Audio Virtual Cable)" at 16 kHz: 0 underruns
  / overflows, no drift steps in 12 s.
- **Round trip** (`--headset-mic-toggle 4,16`): A2DP suspended, mSBC for
  12 s, A2DP resumed at SBC 357 kbps.
- **Auto** (`--headset-mic auto --mic-output "CABLE Input"`, `run11.log`):
  the `hold_capture` example recorded from "CABLE Output" for 12 s, paused
  3 s, then recorded 5 s.
  - The link came up within a second of the recording starting (mSBC, open in
    89 / 71 ms).
  - The link went back to A2DP 2.3 s after the recording ended, twice in a
    row.
  - A2DP resumed at SBC 357 kbps each time.

The run led to two fixes:

1. **The codec negotiation raced the headphones' own commands.**
   - Right after the service level connection, the XM4 sends `AT+NREC=0`,
     `AT+CLIP=1`, `AT+XAPL=...`, `AT+VGS=6`, `AT+IPHONEACCEV=...` within
     ~250 ms.
   - BTstack's AG enforces half duplex: a command that arrives while its own
     OK is pending gets `ERROR` (hfp_ag.c "Received a command while ok
     pending").
   - When `+BCS:2` went out in that burst, the XM4's `AT+BCS=2` got the
     `ERROR`. No SCO followed, and headset mode gave up after `OPEN_TIMEOUT`
     (`run5.log`).
   - Fix: `Voice::check` now answers `HostError::Settling` until the service
     level connection is `SLC_SETTLE` (1 s) old **and** no HFP event came for
     `HF_QUIET` (500 ms). The core waits for the next tick.
   - The `AT+IPHONEACCEV` after `+XAPL` still gets an `ERROR` (as in beta.3:
     BTstack's answer to XAPL keeps OK pending). The XM4 sends its battery
     level again later.
2. **SetCurrentAlternateSetting answered ERROR_BUSY (170) once.**
   - This happened when the SCO came up 4 s into A2DP streaming (`run8.log`).
     An HCI command, a control transfer on the same device, was probably in
     flight.
   - Fix: `select_alt` now tries up to 10 times, 10 ms apart
     (`SCO_ALT_TRIES`, `SCO_ALT_RETRY`). Later runs did not hit the error.

### The first second of the microphone (2026-11-13, issue #86)

The report: "Switching is fast, but right after it the microphone does not
come through for about a second."

How it was measured:

- Auto, UB500 + WH-1000XM4, mSBC;
- recording CABLE Output with the `level_capture` win-sys example (the level
  of each 50 ms);
- the link-down summary's `first sound after ...` (the decoder's first
  non-zero sample, and the packets by HCI status until then);
- 3 cycles, with identical results.

| From the recording's start | What |
|---|---|
| ~0.15 s | Auto detects it (session tick; ~0.06 s with the watcher added since) |
| ~0.26 s | eSCO up, microphone rendered to the cable |
| +0.54 s | ~180 packets with status 2 (no data received): the headphones send nothing |
| +0.27 s | ~90 good packets of digital silence |
| ~1.1–1.2 s | the microphone's sound reaches the cable |

- About 0.8 s of this is the headphones' microphone starting up after the
  audio connection opens.
- BlueCaster's share (detection, link, render) is about 0.25 s.
- Neither "call active" (`+CIEV: 2,1` before the audio connection) nor voice
  recognition (`+BVRA: 1`) made the microphone start sooner. Both gave the
  same ~180-210 packets of status 2 and ~0.27 s of silence, 3 cycles each.
  They were tried with a temporary result-code call in the shim, not kept.

## Not verified / hardware checklist

Checked so far on the UB500 + WH-1000XM4 (mSBC, full speed, one link):

- 0 (Realtek with and without voice)
- 1, 2, 3, 4, 8
- 11 (mSBC only)
- 12 (accepted, no call UI)
- 13 (one on/off cycle, and Auto's two record / stop cycles)
- 14 (12 s, not an hour)

Still open, in this order:

### HCI init (every user, `ENABLE_SCO_OVER_HCI` is compiled in)

0. The user's adapters still initialize and stream A2DP, each **without**
   and **with** developer headset mode. Adapters: RTL8761BU, Intel,
   MediaTek.
   - Without (SCO hidden): the init must match 3.0.0-beta.3, with no Write
     Synchronous Flow Control Enable / Write Default Erroneous Data Reporting
     in the HCI capture.
   - With: both commands sent if listed. A Command Complete with an error is
     fine; a controller that does not answer stalls init.
   - A Broadcom adapter gets BCM Write SCO PCM Int (0xFC1C) in both cases:
     check that one still initializes.
   - Headphones that open an audio connection themselves (a voice assistant
     button) with headset mode off: BlueCaster does not close the connection
     (it logs "left alone" once), and the button works as in 3.0.0-beta.3.

### USB SCO (`hci-transport/src/usb.rs`)

1. Interface 1 can be claimed (debug line "interface 1 claimed for SCO").
   Adapters with WinUSB on a usbccgp child are untested.
2. SetCurrentAlternateSetting(1/2) and RegisterIsochBuffer after it succeed
   ("USB: SCO on interface 1 alt N" with the pipe sizes). WinUSB's
   MaximumBytesPerInterval is 9 / 17.
3. IN: about 333 SCO packets/s per link (the 10 s "USB: SCO last ..." debug
   line), with the right handle and length (24 bytes transparent, 48 CVSD
   16-bit).
   - The microphone decodes cleanly.
   - Failed isochronous packets and gaps (stream continuation falling back to
     ASAP).
4. OUT: a 3+24 / 3+48 byte write takes 3 frames ("USB: SCO out:").
   - Writes complete without ERROR_INVALID_PARAMETER.
   - The headset hears the PC without underruns or overruns.
   - Tokens come about every 3 ms.
5. Link up / down several times, two links (alt 2 to 4), close during SCO:
   no "did not return" errors, alt 0 selected, the next open works (no error
   5).
6. High speed adapters: the read packet counts and especially writes (WinUSB
   may reject writes that are not whole frames).
7. Unplug during SCO ends the thread cleanly.
8. The controller's SCO buffer length ("controller buffers: ... SCO N x L
   bytes" debug line): L >= 48 for CVSD, >= 24 for mSBC / LC3-SWB. Otherwise
   headset mode is refused / the link is given up (`NO_SCO_PATH`), instead of
   BTstack's H2 assert aborting the process.
9. Latency of the 20-slot OUT ring (60 ms). Lower `SCO_OUT_SLOTS` if it is
   too high.
10. Whether controllers align SCO IN to 3-packet boundaries (how fast the
    reassembly recovers after a lost packet).

### Classic headphones (HFP)

11. Codec negotiation with real headphones: LC3-SWB / mSBC / CVSD chosen as
    expected, eSCO S4 / T2 accepted, the fallback to CVSD
    (`sco_for_msbc_failed`).
12. Opening the audio connection without a call: accepted, refused, or a
    call UI on the headphones. Headphones that close it right away end
    headset mode for that request.
13. Switching on and off while streaming (A2DP suspend / resume) several
    times. Link loss while on (the reconnect opens the voice link again).

### Render and capture (both paths)

14. The microphone in a real virtual cable (VB-CABLE "CABLE Input"):
    audible in an app recording "CABLE Output", no clicks. Over an hour, the
    drift control's dropped / repeated counts stay near the clock difference
    ("voice link: render last 10 s" debug lines).
15. The feedback-loop refusal with the cable captured (Virtual Device
    source), and with System Loopback while the cable is the default output.
16. The render device removed while in use: the classic session goes back to
    A2DP, the LE stream continues without the microphone, both with
    `status.headset_mic_output_failed`.
17. The uplink capture of every source kind at 8 / 16 / 32 kHz (Windows'
    conversion).

### LE Audio headsets

18. A real headset or earbuds with a source ASE: the conversational plan,
    Receiver Start / Stop Ready, the microphone rendered at 16 / 24 / 32 kHz
    (and 48 kHz with GMAP `_gs` presets), playback quality unchanged.
19. Two earbuds with a microphone each (the mono mix aligned by arrival).

### UI

20. Audio Devices' Input Source (switch and picker) with real devices. The
    "Voice: ..." line in the sidebar and tray, and the chip's tooltip on Home
    and in the flyout, for both kinds.

## Open questions / risks

- **WinUSB isochronous** is verified on one full speed adapter (RTL8761BU,
  alt 1, one mSBC link). Not verified: high speed adapters, CVSD (alt 2 /
  48-byte packets), two links, and the Intel / MediaTek loaders with voice.
- **No call state**: the AG opens HFP audio with
  `hfp_ag_establish_audio_connection` and no call state. The WH-1000XM4
  accepts it silently. Other headphones may refuse or show a call UI, and
  those would need a call state from the AG.
- **CCP**: the LE conversational stream does not follow CCP's call state.
- **Clock drift**: an LE headset's clock difference is absorbed only by the
  renderer's drift control (the le-decode thread has no clock). A WAV file
  has no drift control at all: it records whatever arrives.

## UI: Off / Auto / On and the mute chip

### Modes

- On is a developer-mode mode (issue #86, 2026-11-18: no use case for users).
- The UI offers `headsetModes(developer)`: Off / Auto outside developer mode.
- `headsetMode(p, developer)` and the core's `headset_mic_in_force(p,
  debug_mode)` take a saved On as Auto.
- The saved value stays, so turning developer mode on brings On back.
- Turning developer mode on or off switches a classic stream of such a
  profile in place (`SettingsSet`).
- LE Audio on Auto opens its microphone only while an app records, as
  classic devices do.
- The CLI's `--headset-mic on` is not gated.

### Input Source (Audio Devices)

Each device's Input Source on Audio Devices (`ui/input_source.rs`, issue #86
round 35; previously on Codecs):

- **Mode**: a `Segmented` Off / Auto / On on the right of its label saves
  `headset_mic` (and `mic_muted: false`).
- **Picker**: always shown below (disabled for Off), so switching does not
  shift the layout.
  - It names each render endpoint by its paired capture endpoint
    (`AudioDevice.capture_name`, `audio_policy::paired_capture_names`: "CABLE
    Output").
  - It lists only virtual endpoints with a capture side (not the 16-ch cable
    outside developer mode).
  - It disables the output source's own device, to prevent a loop.
- A classic device without a profile shows Auto with VB-CABLE. This is what
  the core's `default_mic_output` assigns to a new profile.

### The mute chip

Home's device card and the flyout's state line (`headset_chip` in
`ui/stream.rs`):

- **When shown**: a mute toggle for a profile with `mic_device_id` and Auto /
  On.
- **Look**: an icon only, at a fixed size (round 35: its text made the card
  jump). Accent outline, or `mic_off` while muted.
- **Click**: saves `mic_muted`.
- **States**:
  - dashed while Auto has no voice link (`waiting`);
  - `linked` while `StreamStatus.voice` is up for that profile. Its tooltip
    then names the voice codec (`CodecBadge voice={false}` there; the sidebar
    keeps `VoiceCodec`);
  - `warn` for a stream message in `MIC_NOTES` (loop, refused, output
    failed), with the text as tooltip. `statusText` keeps the card's status
    plain.
- **Muting** closes the voice link (a classic device goes back to A2DP
  quality), through the same `headset_change` path as Off.

### Saving and keys

- Both save through `save_headset_mic` (`screens/codecs.rs`), i.e.
  `profile.save` of the device's profile.
- Keys:
  - `capture.input_source`;
  - `ui.headset_mic_off` / `_auto` / `_on`;
  - `ui.mic_output` (the picker's name);
  - `ui.headset_mic_mute` / `_unmute` (the chip's name and tooltip).

## Volume on the voice link (bt-host `app.rs`, `voice.rs`)

Headphones play the voice link at their HFP speaker gain (0..15). A2DP's
AVRCP absolute volume does not affect that gain. Before this change, a
classic device played the call link at whatever gain it last had (often
low), and the volume keys had no effect on it.

Now, while an audio connection is open (`Voice::audio_acl`):

- **Volume to gain**: `HostApp::sync_speaker_gain` sends `+VGS`
  (`hfp_ag_set_speaker_gain`, shim `bluecaster_hfp_ag_set_speaker_gain`) for
  the volume:
  - when the audio connection comes up (the pending request, the last volume,
    or the restore volume);
  - on every `BtHost::request_volume` (Windows' volume keys through volume
    sync);
  - on every AVRCP volume change.
- **Mapping**: `voice::speaker_gain` (0..127 to 0..15, rounded) and back
  `voice::gain_volume`. One round trip gives the same gain (unit test).
- BTstack sends `+VGS` only when the gain differs from the last gain either
  side sent.
- **Gain to volume**: `AT+VGS` from the headphones
  (`HFP_SUBEVENT_SPEAKER_VOLUME`, their buttons) sets the volume:
  - `controls.volume`;
  - `HostEvent::Volume` (Windows follows through volume sync);
  - an AVRCP absolute volume, so A2DP comes back at the same level.
- A gain that already matches the current volume is ignored.
- A gain received without an audio connection is only logged. The XM4 sends
  one right after the service level connection.

Not verified on hardware yet: whether a device applies `+VGS` while it also
takes AVRCP absolute volume during the call link.

{: .note }
"The PC's audio is quieter with the microphone on": Windows' Sound control
panel > Communications lowers other apps while an app opens a communications
stream. The default is "reduce other sounds by 80 %" ("When Windows detects
communications activity"). That lowered mix is what loopback captures.
BlueCaster does not change that setting.

## Microphone test (Diagnostics > Microphone)

The test records up to 10 s (`mic_test::MAX_MS`) from the classic stream's
headset microphone and plays it back to the headphones.

- **IPC** (`ipc::Method`):
  - `mic_test.record` / `stop` / `play` / `status` -> `MicTestState { phase,
    level, recorded_ms, max_ms, played_ms, error }`;
  - `mic_test.end` -> null.
  - `phase`: idle, starting (the voice link opens), recording, recorded,
    playing.
  - `level`: the peak (0..1) since the last response. It is the microphone's,
    or the recording's during playback.
  - Errors of `record`: `mic_test.not_streaming`, `mic_test.le_audio` (keys
    `error.mic_test_*`).
  - `error`: the reason a running test ended. It uses the same status keys as
    headset mode: `status.headset_mic_failed`, ...
- **Core** (`crates/core/src/mic_test.rs`, `MicTest` in `Inner`): the phase
  machine.
  - `wanted()` makes the classic session's `HeadsetMode` hold the voice link
    (`wanted() = mode_wanted() || test`).
  - Without headset mode, the link opens to `MicTarget::Test`
    (`MicOutput::Test`: a queue nobody reads, no render device).
  - With headset mode, the link opens to the mode's own output, as always.
  - If headset mode then wants the test link, the link switches to the mode's
    output (`change_output`).
  - Every tick reports `link_up(rate)` / `link_down`. The first `link_up`
    while starting begins the recording.
  - A link lost while recording, recorded or playing ends the test with an
    error.
  - `give_up` and `leave` with a message also end it (`MicTest::fail`).
- **A stack without voice**: `Service::mic_test_record` answers `Ok(true)`.
  - `MicTest::needs_voice` makes `host_config` / `ensure_host` start the next
    stack with voice.
  - `state.rs` restarts the profile in use. The test waits in the starting
    phase for up to 45 s.
  - After the test, the running stack keeps voice; the next one starts
    without it.
- **Keepalive**: the window polls `mic_test.status` every 70 ms while a test
  runs.
  - A test that is not polled for 5 s ends (the window was closed).
  - The tab sends `mic_test.end` when it closes.
- **Tap** (`voice_link::MicTap`):
  - `PcmProducer::set_tap` feeds it every decoded microphone sample (atomic
    peak, recording `try_lock`ed so the BTstack thread never waits).
  - `UplinkConsumer::set_tap` lets a playback replace the uplink's samples
    after the capture's own pop; its queue stays primed.
  - The playback is mono at the voice rate, so it plays at call quality, just
    as a call would sound on the headphones.
- **UI** (`screens/diagnostics/mic_panel.rs`):
  - Record / Stop, Play / Stop;
  - a 48-segment bar on a dB scale (floor -54 dBFS, peak hold), accent while
    recording, green while playing;
  - without a stream, `quality.not_streaming` shows and Record is disabled.
- **Not covered**:
  - LE Audio entries (their microphone path would need its own tap and a
    playback into the LC3 encoder);
  - the emulator run of the test (only unit tests and the UI test);
  - hardware.

## Microphone processing (gain, noise suppression, gate, compressor)

A chain on the decoded microphone, before apps get it: gain -> noise
suppression -> noise gate -> compressor -> limiter (ceiling -1 dBFS). The
compressor takes one amount: a higher amount lowers the threshold (-12 to
-30 dB), raises the ratio (1.5 to 8) and adds make-up gain, so full scale
stays put and quieter speech comes up. The compressor adds no delay. The chain comes from
Easy-MIC-Booster (same author, MIT OR Apache-2.0).

- Off by default.
- With everything off, the samples are not touched: no float conversion,
  bit-identical (unit tested).

### Setting

`Profile.mic_processing` (`ipc::MicProcessing`):

| Field | Range |
|-------|-------|
| `enabled` | Off bypasses the chain and keeps the values |
| `gain_db` | -12..24 |
| `suppression` | 0 (off)..100 % |
| `gate_db` | -80 (off)..-20 |
| `compressor` | 0 (off)..100 % |

- Written to profiles.json only when not all off. `merge_profile` clamps.
- An older file's `noise_suppression: false` reads as suppression 0. A file
  without `enabled` is on when any value was set. A missing
  `compressor` reads as 0 (off).
- **Live changes**: a `profile.save` that changes only `mic_processing`
  (`only_mic_processing_differs`) keeps the stream.
  - `Service::set_mic_processing` stores it in the running request and in
    `Inner::mic_dsp` (`voice_link::MicDsp`, atomics).
  - The chain reads it on every block, so a change applies within one render
    period.
- `Service::start` applies the request's own (`StreamRequest.mic_processing`
  from `Profile::to_request`).
- CLI: `--mic-gain <dB>`, `--mic-noise-suppression`.

### Where it runs

- `PcmProducer::set_processing` hands a `Processor` to whoever reads the
  queue:
  - the render thread (`Feeder::step`, after the prefill / drift control,
    before `upmix`);
  - or the WAV writer (`PcmConsumer::pop`).
- Not on the pushing thread: on the BTstack thread the SCO sends wait for it.
  Noise suppression there cost about 2 % of the packets sent (emulator, msbc:
  658 instead of 675 in 5 s).
- The microphone test's tap moves with it (after the processing), so the test
  records what apps hear.
- The test-only link (`MicTarget::Test`, headset mode off, a queue nobody
  reads) gets no processing and keeps its tap on the push.

### Rates

- Gain, gate and limiter run at the voice rate (8, 16, 32 kHz HFP; LE Audio's
  16..48 kHz).
- RNNoise (`nnnoiseless`, BSD-3-Clause, about 0.6 % of one core with
  everything on) needs 480-sample frames at 48 kHz. `dsp::denoise::Denoiser`:
  1. collects 10 ms at the voice rate;
  2. resamples it to 48 kHz (`dsp::resample::BlockResampler`, exact rational
     polyphase, 32 taps at the lower rate);
  3. denoises;
  4. mixes with the delayed dry signal by the strength;
  5. resamples back.
- Rates without whole 10 ms (none in use) get no noise suppression.

### Latency added

- Limiter: 1.5 ms whenever anything is on.
- Noise suppression adds a 10 ms block, RNNoise's 10 ms frame and the
  resamplers' look-ahead: 22 ms at 16 kHz (352 samples), 24 ms at 8 kHz,
  20 ms at 48 kHz.
- Turning noise suppression on or off shifts the timing once (a short click).
  Turning the strength does not.

### UI, emulator and open points

- **UI**: `ui/mic_processing.rs` under Input Source while it is not Off. Gain,
  Noise suppression (+ Strength), Noise gate (left end: Off). Sliders save
  when let go.
- **Emulator**: `run_test.py --voice msbc-gain` (`--mic-gain 6`: mic.wav's
  tone 6 dB louder). With `--mic-noise-suppression`, the steady 1.5 kHz test
  tone is removed (as noise), so no case checks it.
- **Not verified**: real headsets (the sound of noise suppression on CVSD's
  narrow band, the gate's hold on speech), CPU on slow ARM64 machines.
