//! BlueCaster's core, shared by the resident process (tray, IPC for the UI) and
//! the command line: the streaming state machine, the Bluetooth stack's
//! lifecycle, and the settings, profiles and devices of the settings folder
//! (v1's files, read and written in their format).

#![forbid(unsafe_code)]

pub mod adapter;
pub mod adapter_health;
pub mod asha;
mod asha_stream;
pub mod assist_child;
pub mod auracast_assist;
pub mod auracast_last;
pub mod broadcast_volume;
pub mod compat;
pub mod crossfeed;
pub mod default_input;
pub mod devices;
pub mod driver_packages;
pub mod environment;
mod health;
pub mod hid;
mod idle_suspend;
pub mod le_channels;
pub mod le_gatt_check;
pub mod le_sets;
mod le_stream;
pub mod link;
mod loss_resync;
pub mod matrix_mix;
pub mod measure;
pub mod measure_mic;
pub mod media_eq;
pub mod messages;
mod mic_test;
pub mod migrate;
pub mod multi_out;
pub mod paths;
pub mod pc_link;
pub mod pc_link_keys;
pub mod profiles;
mod rate_test;
mod service;
pub mod service_data;
pub mod settings;
pub mod sink;
pub mod sink_child;
pub mod stream;
pub mod surround_rear;
pub mod vendor;
mod voice;

pub use hid::{HidCounts, HidDevice};
pub use le_stream::{
    BROADCAST_PRESET_HQ, BROADCAST_PRESET_MQ, BROADCAST_PRESET_SQ, LeAudioPath, LeAudioTo, LeMicPath, LeStreamDetails,
    broadcast_config, duplex_failed_line, le_mic_target, le_silence_set, le_stats_line, manual_game_duplex,
    short_frames_failed_line, split_failed_line, start_mic,
};
pub use messages::{CodecStop, CodecStopKind, Msg};
pub use service::{
    IdleListen, LeCliOptions, OUTPUT_IS_STREAM, ScannedDevice, Service, ServiceEvent, ServiceOptions, VoiceChange,
    is_start_error, preflight_remedy,
};
pub use stream::{
    AacDetails, AacDeviceCaps, AptxAdaptiveDetails, CodecDetails, CodecDeviceCaps, KnownCodecs, SbcDetails,
    SbcDeviceCaps, SourceInfo, SourceRequest, StreamInfo, StreamRequest, StreamState, VolumeSync,
};
pub use voice::{HeadsetMic, MicOutput, MicTarget, apply_mic_processing, mic_conflict, resolve_mic_output};
pub use voice_link::{MicDsp, VoiceCodec};
pub mod diag;
pub mod firmware;
mod game_tuning;
pub mod mute_output;
pub mod probe_report;
pub mod receiver;
pub mod update;
pub mod volume_sync;
