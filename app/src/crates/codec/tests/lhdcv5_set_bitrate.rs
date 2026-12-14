//! LHDC V5 at a bit rate set in developer mode (#897): any rate, not only
//! the encoder's table, within the sink's limits, with ABR off. Its own test
//! binary, as the override is global.

#![cfg(feature = "lhdcv5")]

use codec::dev::{DevOverrides, set_overrides};
use codec::lhdcv5::LhdcV5Encoder;
use codec::{Encoder, EncoderConfig, Pcm, PeerParams, Quality};

/// 96 kHz / 24-bit over the media MTU of the OPPO Enco X3 in #897 (667:
/// 665 for the encoder)
fn config(abr: bool, peer: PeerParams) -> EncoderConfig {
    EncoderConfig { sample_rate: 96000, channels: 2, quality: Quality::High, mtu: 667, bits_per_sample: 24, abr, peer }
}

/// Encodes half a second of a tone; returns (frames, bytes) of every packet
fn packets(enc: &mut LhdcV5Encoder) -> Vec<(u32, usize)> {
    let n = enc.pcm_frames_per_encode();
    let pcm: Vec<i32> =
        (0..n * 2).map(|i| ((((i / 2) as f64 * 0.0654).sin() * 0.5 * f64::from(i32::MAX)) as i32) & !0xFF).collect();
    let mut out = vec![0u8; enc.max_output_bytes()];
    let mut got = Vec::new();
    for _ in 0..(48_000 / n) {
        let r = enc.encode(Pcm::I32(&pcm), &mut out).unwrap();
        if r.bytes > 0 {
            got.push((r.frames, r.bytes));
        }
    }
    got
}

fn with_rate(kbps: u32) {
    set_overrides(DevOverrides { lhdcv5_bitrate_kbps: kbps, ..Default::default() });
}

#[test]
fn a_set_rate_between_table_steps_keeps_two_frames_per_packet() {
    // 530 kbps: two 332-byte frames in each 664-byte packet (#897's own
    // measurement); 540 kbps: frames of 338 bytes, one per packet
    for (kbps, frames, bytes) in [(530, 2, 664), (540, 1, 338)] {
        with_rate(kbps);
        let mut enc = LhdcV5Encoder::new(&config(false, PeerParams::default())).unwrap();
        assert_eq!(enc.bitrate_kbps(), kbps);
        let got = packets(&mut enc);
        assert!(got.len() > 10, "{kbps} kbps: {} packets", got.len());
        assert!(got.iter().all(|&p| p == (frames, bytes)), "{kbps} kbps: packets {:?}", &got[..4]);
    }
    set_overrides(DevOverrides::default());

    // The sink's maximum still applies (P7 0x20: 500 kbps), and ABR is off
    with_rate(530);
    let peer = PeerParams { lhdcv5_bitrate_limits: 0x20, ..Default::default() };
    let enc = LhdcV5Encoder::new(&config(true, peer)).unwrap();
    assert_eq!(enc.bitrate_kbps(), 500);
    assert!(enc.bitrate_capped());
    assert!(!enc.abr_active());
    set_overrides(DevOverrides::default());
}
