//! Classic devices whose LE side has LE Audio but does not advertise it
//! (issue #814: vivo TWS 5 Pro earbuds advertise only vivo's data and Swift
//! Pair). When their classic pairing gave their LE keys (cross-transport key
//! derivation), a short LE connection with those keys reads their GATT
//! services before the classic stream starts. Earbuds that list the Published
//! Audio Capabilities and Audio Stream Control services get an LE Audio side,
//! saved with the classic one as one device that connects over classic first,
//! as before. Once per device and bond: the record keeps the outcome
//! ([`Record`]), and a few failed tries end them. A device not seen
//! advertising is not connected to: a few seconds, not more, for a device
//! that gives LE keys but does not use LE. A link that goes down while it is
//! set up is connected again, a few times within one look (issue #814: an
//! Intel AX211 lost 3 of 4 links to vivo earbuds that way).
//!
//! A device that lists the Broadcast Audio Scan service without PACS and
//! ASCS (Avantree Harmony A2: classic for playing, BASS for joining a
//! broadcast) is an Auracast receiver only: the record keeps that it has
//! BASS ([`Record::bass`]), and the Auracast assistant lists it
//! ([`crate::auracast_assist::candidates`]).
//!
//! Never without stored keys, and never a pairing: a connection without keys
//! would pair over LE, and the link key derived from that pairing could
//! replace the classic one (issues #710, #767).

use std::time::{Duration, Instant};

use bt_host::{BtHost, LeAddr, LeKeys};

/// How long the device's adverts are looked for: the address it advertises
/// with now (a private one, or its identity)
const FIND_TIMEOUT: Duration = Duration::from_secs(4);
/// How long the LE link and its service discovery may take
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// Connections within one look, when the link goes down as it is set up
const CONNECT_ATTEMPTS: u32 = 3;
/// The wait before connecting again
const RECONNECT_PAUSE: Duration = Duration::from_secs(1);
/// The whole look, at most (a connection started later has too little time)
const TOTAL: Duration = Duration::from_secs(20);
/// A connection is not started with less time left than this
const CONNECT_MIN: Duration = Duration::from_secs(2);
/// Tries that failed (no advert, no link, no encryption) before the device
/// is no longer looked at
pub const MAX_TRIES: u8 = 3;
/// [`Record::bond`] of a device whose pairing gave no LE keys: no
/// generation ([`bt_host::LeKeys::generation`]) is ever this, so keys given
/// later start the record anew
pub const NO_KEYS: u32 = u32::MAX;

// GATT services that tell LE Audio
const PACS: u16 = 0x1850;
const ASCS: u16 = 0x184E;
const BASS: u16 = 0x184F;

/// What came of a look
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Its services list PACS and ASCS
    LeAudio,
    /// Its services were read, without them
    NoLeAudio,
    /// Its services were read, without PACS and ASCS but with BASS: an
    /// Auracast receiver only
    BroadcastSink,
    /// No services read: counted as a try
    Failed,
    /// Not tried (a stop, another LE connection being set up): not counted
    Skipped,
}

/// What a device's look came to, kept with its codecs
/// ([`crate::stream::KnownCodecs::le_gatt`]) until that record is cleared
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Record {
    /// Looked at for good: its LE Audio side found, or none
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// Tries that failed so far
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tries: u8,
    /// The generation of the LE bond it was looked at with
    /// ([`bt_host::LeKeys::generation`]): a new bond (a new pairing) looks
    /// again. Never anything of the keys: this file goes into diagnostics.
    #[serde(default)]
    pub bond: u32,
    /// Its services list BASS; None: not read (failed tries, records of
    /// older versions)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bass: Option<bool>,
    /// Kept by a version that looks for BASS too: the LE scan looks again
    /// at a device whose older record read its services without it
    /// ([`due_for_bass`])
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bass_looked: bool,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

impl Record {
    /// The record after a look with the bond `bond`; None: unchanged
    pub fn after(record: Option<&Record>, bond: u32, outcome: Outcome) -> Option<Record> {
        let tries = record.filter(|r| r.bond == bond).map_or(0, |r| r.tries);
        match outcome {
            Outcome::LeAudio | Outcome::NoLeAudio | Outcome::BroadcastSink => Some(Record {
                done: true,
                tries,
                bond,
                bass: Some(outcome == Outcome::BroadcastSink),
                bass_looked: true,
            }),
            Outcome::Failed => {
                let tries = tries.saturating_add(1);
                Some(Record { done: tries >= MAX_TRIES, tries, bond, bass: None, bass_looked: true })
            }
            Outcome::Skipped => None,
        }
    }
}

/// Whether the device is due a look with the bond `bond`: never looked
/// at, or with another bond, or fewer than [`MAX_TRIES`] failed tries
pub fn due(record: Option<&Record>, bond: u32) -> bool {
    record.is_none_or(|r| r.bond != bond || !r.done)
}

/// [`due`], or its services were read by a version that did not look for
/// BASS (the LE scan's look only: the look before a classic stream does
/// not run again for every saved device, and devices whose tries ran out
/// stay done)
pub fn due_for_bass(record: Option<&Record>, bond: u32) -> bool {
    due(record, bond) || record.is_some_and(|r| !r.bass_looked && r.tries < MAX_TRIES)
}

/// What decides whether a look runs
#[derive(Debug, Clone, Copy, Default)]
pub struct Gates {
    /// LE Audio runs (not while Windows shares the adapter)
    pub le_ready: bool,
    /// The adapter can stream LE Audio (ISO buffers)
    pub iso: bool,
    /// Another device streams to it over classic
    pub sinks_in_use: bool,
    pub stopped: bool,
    /// Its classic pairing gave LE keys with an LTK
    pub keys: bool,
    /// Its LE keys name another address than its classic one
    pub other_identity: bool,
    /// Its LE Audio side is saved already
    pub le_side_saved: bool,
    /// An LE link is up or a broadcast runs
    pub le_busy: bool,
    /// The record does not say it was looked at ([`due`])
    pub due: bool,
}

impl Gates {
    /// Why no look runs; None: it runs
    pub fn blocked(&self) -> Option<&'static str> {
        if !self.le_ready {
            Some("LE Audio is not running")
        } else if !self.iso {
            Some("the adapter cannot stream LE Audio")
        } else if self.sinks_in_use {
            Some("another device streams to it")
        } else if self.stopped {
            Some("stopped")
        } else if !self.keys {
            Some("no LE keys from its pairing")
        } else if self.le_side_saved {
            Some("its LE Audio side is saved")
        } else if !self.due {
            Some("looked at already")
        } else if self.other_identity {
            Some("its LE keys name another address")
        } else if self.le_busy {
            Some("another LE link is in use")
        } else {
            None
        }
    }
}

/// A failed connection worth another within the look: the link did not come
/// up, or went down while it was set up or secured. Never a device that
/// wants to pair or refuses the stored key.
pub fn retryable(error: &str) -> bool {
    [bt_host::LE_SECURING_CUT, bt_host::LE_LINK_DOWN, bt_host::LE_NO_LINK, bt_host::LE_CONNECT_TIMED_OUT]
        .iter()
        .any(|e| error.starts_with(e))
}

/// Which look a device gets now
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    None,
    /// vivo's: game mode on first ([`crate::vendor::vivo`])
    Vivo,
    /// vivo earbuds that gave no LE keys: game mode on, then their adverts
    /// looked at for LE Audio; never an LE connection (a failed try)
    VivoAdverts,
    /// The look alone
    General,
}

/// The look a device gets: `due` by its record, `forced` (developer mode's
/// option for vivo earbuds; theirs only), `keys`: its pairing gave LE keys,
/// `vivo`: they are vivo's earbuds (asked only when a look may run). vivo
/// earbuds get the look only after game mode, so none records "no LE
/// Audio" without it; without keys only their adverts are looked at, and
/// other devices without keys get nothing.
pub fn step(due: bool, forced: bool, keys: bool, vivo: impl FnOnce() -> bool) -> Step {
    if !due && !forced {
        return Step::None;
    }
    match (vivo(), keys) {
        (true, true) => Step::Vivo,
        (true, false) => Step::VivoAdverts,
        (false, true) if due => Step::General,
        (false, _) => Step::None,
    }
}

/// The outcome of the GATT services read (16-bit UUIDs)
pub fn outcome_of(services: &[u16]) -> Outcome {
    if services.is_empty() {
        Outcome::Failed
    } else if services.contains(&PACS) && services.contains(&ASCS) {
        Outcome::LeAudio
    } else if services.contains(&BASS) {
        Outcome::BroadcastSink
    } else {
        Outcome::NoLeAudio
    }
}

/// Connects to the device over LE with the stored keys and reads its
/// services. `seen`: the address it advertises with, when a scan just saw it;
/// else it is looked for first, and not connected to when it does not
/// advertise (a failed try). A link that goes down as it is set up is
/// connected again ([`retryable`]), [`CONNECT_ATTEMPTS`] times at most
/// within [`TOTAL`]: one try for the record however many.
pub fn look(host: &BtHost, keys: &LeKeys, seen: Option<LeAddr>, stopped: &dyn Fn() -> bool) -> Outcome {
    let start = Instant::now();
    let at = match seen {
        Some(a) => a,
        None => match host.le_find_any_quietly(&[keys.identity_addr], FIND_TIMEOUT) {
            Some((_, r)) => r.addr,
            None if stopped() => return Outcome::Skipped,
            None => {
                tracing::info!("LE Audio check: the device does not advertise over LE");
                return Outcome::Failed;
            }
        },
    };
    let mut attempt = 0;
    let device = loop {
        attempt += 1;
        if stopped() {
            return Outcome::Skipped;
        }
        let left = TOTAL.saturating_sub(start.elapsed());
        match host.le_connect_with_keys(at, CONNECT_TIMEOUT.min(left)) {
            Ok(d) => break d,
            Err(e) if stopped() || e == bt_host::LE_CONNECT_BUSY => {
                tracing::info!("LE Audio check: not done ({e})");
                return Outcome::Skipped;
            }
            Err(e)
                if retryable(&e)
                    && attempt < CONNECT_ATTEMPTS
                    && TOTAL.saturating_sub(start.elapsed()) >= RECONNECT_PAUSE + CONNECT_MIN =>
            {
                tracing::info!("LE Audio check: no LE link ({e}), connecting again ({attempt} of {CONNECT_ATTEMPTS})");
                let until = Instant::now() + RECONNECT_PAUSE;
                while Instant::now() < until && !stopped() {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            Err(e) => {
                tracing::info!("LE Audio check: no LE link to read the services ({e}, attempt {attempt})");
                return Outcome::Failed;
            }
        }
    };
    let services: Vec<u16> = host.le_services(device).iter().map(|s| s.uuid16).filter(|&u| u != 0).collect();
    host.le_disconnect(device);
    let outcome = outcome_of(&services);
    tracing::info!(
        "LE Audio check: {} GATT services {services:04X?} in {} ms: {outcome:?}",
        services.len(),
        start.elapsed().as_millis()
    );
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Gates {
        Gates { le_ready: true, iso: true, keys: true, due: true, ..Gates::default() }
    }

    #[test]
    fn a_device_never_looked_at_is_due() {
        assert!(due(None, 7));
    }

    #[test]
    fn found_or_not_ends_the_looks() {
        for o in [Outcome::LeAudio, Outcome::NoLeAudio, Outcome::BroadcastSink] {
            let r = Record::after(None, 7, o).unwrap();
            assert!(r.done);
            assert!(!due(Some(&r), 7));
        }
    }

    #[test]
    fn three_failed_connections_end_the_looks() {
        let mut r = None;
        for n in 1..=MAX_TRIES {
            assert!(due(r.as_ref(), 7), "try {n}");
            r = Record::after(r.as_ref(), 7, Outcome::Failed);
            assert_eq!(r.unwrap().tries, n);
        }
        assert!(!due(r.as_ref(), 7));
    }

    #[test]
    fn a_skipped_look_changes_nothing() {
        let r = Record { tries: 1, bond: 7, ..Record::default() };
        assert_eq!(Record::after(Some(&r), 7, Outcome::Skipped), None);
    }

    #[test]
    fn a_new_bond_looks_again_from_the_start() {
        let done = Record { done: true, tries: 2, bond: 1, bass: Some(false), bass_looked: true };
        assert!(due(Some(&done), 2));
        assert_eq!(Record::after(Some(&done), 2, Outcome::Failed).unwrap().tries, 1);
    }

    #[test]
    fn ascs_and_pacs_both_tell_le_audio() {
        assert_eq!(outcome_of(&[0x1800, 0x1850, 0x184E, 0x1846]), Outcome::LeAudio);
        assert_eq!(outcome_of(&[0x1800, 0x1850]), Outcome::NoLeAudio);
        assert_eq!(outcome_of(&[0x1800, 0x184E]), Outcome::NoLeAudio);
        assert_eq!(outcome_of(&[]), Outcome::Failed);
    }

    #[test]
    fn bass_without_pacs_and_ascs_is_a_broadcast_sink() {
        assert_eq!(outcome_of(&[0x1800, 0x1801, 0x184F]), Outcome::BroadcastSink);
        // LE Audio earbuds with BASS too stay LE Audio
        assert_eq!(outcome_of(&[0x1850, 0x184E, 0x184F]), Outcome::LeAudio);
        let r = Record::after(None, 7, Outcome::BroadcastSink).unwrap();
        assert_eq!(r.bass, Some(true));
        assert!(!due(Some(&r), 7));
        assert_eq!(Record::after(None, 7, Outcome::NoLeAudio).unwrap().bass, Some(false));
    }

    #[test]
    fn a_record_of_an_older_version_is_looked_at_again_for_bass_from_the_scan_only() {
        let old: Record = serde_json::from_str(r#"{"done":true,"bond":5}"#).unwrap();
        assert!(!due(Some(&old), 5));
        assert!(due_for_bass(Some(&old), 5));
        // Its tries ran out: done for both
        let failed: Record = serde_json::from_str(r#"{"done":true,"tries":3,"bond":5}"#).unwrap();
        assert!(!due(Some(&failed), 5));
        assert!(!due_for_bass(Some(&failed), 5));
        // A failed try of the scan's look counts on
        let r = Record::after(Some(&old), 5, Outcome::Failed).unwrap();
        assert_eq!((r.tries, r.done, r.bass_looked), (1, false, true));
        // Looked at once: done for the scan too
        let r = Record::after(Some(&old), 5, Outcome::NoLeAudio).unwrap();
        assert!(!due_for_bass(Some(&r), 5));
    }

    #[test]
    fn the_gates() {
        assert_eq!(open().blocked(), None);
        type Close = fn(&mut Gates);
        let cases: [(Close, &str); 9] = [
            (|g| g.le_ready = false, "LE Audio is not running"),
            (|g| g.iso = false, "the adapter cannot stream LE Audio"),
            (|g| g.sinks_in_use = true, "another device streams to it"),
            (|g| g.stopped = true, "stopped"),
            (|g| g.keys = false, "no LE keys from its pairing"),
            (|g| g.le_side_saved = true, "its LE Audio side is saved"),
            (|g| g.due = false, "looked at already"),
            (|g| g.other_identity = true, "its LE keys name another address"),
            (|g| g.le_busy = true, "another LE link is in use"),
        ];
        for (close, why) in cases {
            let mut g = open();
            close(&mut g);
            assert_eq!(g.blocked(), Some(why));
        }
    }

    #[test]
    fn a_link_lost_while_set_up_is_connected_again_a_refusal_is_not() {
        assert!(retryable(&format!("{} (0x3e)", bt_host::LE_SECURING_CUT)));
        assert!(retryable(&format!("{} (0x08)", bt_host::LE_LINK_DOWN)));
        assert!(retryable(bt_host::LE_NO_LINK));
        assert!(retryable(bt_host::LE_CONNECT_TIMED_OUT));
        assert!(!retryable(bt_host::LE_PAIRING_NOT_ASKED));
        assert!(!retryable(&format!("{} (0x06)", bt_host::LE_PAIRING_NOT_ASKED)));
        assert!(!retryable("encryption failed (0x05)"));
        assert!(!retryable(bt_host::LE_CONNECT_BUSY));
    }

    #[test]
    fn vivo_earbuds_get_game_mode_first_never_the_look_alone() {
        assert_eq!(step(true, false, true, || true), Step::Vivo);
        assert_eq!(step(true, false, true, || false), Step::General);
        // Developer mode's option: vivo earbuds only
        assert_eq!(step(false, true, true, || true), Step::Vivo);
        assert_eq!(step(false, true, true, || false), Step::None);
        // Not due: whose earbuds they are is not asked
        assert_eq!(step(false, false, true, || panic!("asked")), Step::None);
    }

    #[test]
    fn without_le_keys_only_vivo_earbuds_get_their_adverts_looked_at() {
        assert_eq!(step(true, false, false, || true), Step::VivoAdverts);
        assert_eq!(step(true, false, false, || false), Step::None);
        assert_eq!(step(false, true, false, || true), Step::VivoAdverts);
        // Keys given later: another bond, a look from the start
        let r = Record::after(None, NO_KEYS, Outcome::Failed);
        assert!(due(r.as_ref(), 1));
    }

    #[test]
    fn earbuds_marked_by_beta_1_are_looked_at_again_with_game_mode() {
        // 3.1.7-beta.1 marked them after a failed look, with no record of
        // its own
        let old: crate::stream::KnownCodecs = serde_json::from_str(r#"{"keys":["sbc"],"vivo_checked":true}"#).unwrap();
        assert!(old.le_audio_asked && old.le_gatt.is_none());
        let due = due(old.le_gatt.as_ref(), 1);
        assert!(due);
        assert_eq!(step(due, false, true, || true), Step::Vivo);
    }

    #[test]
    fn the_record_reads_back_and_old_files_have_none() {
        let r = Record { done: true, tries: 0, bond: 5, bass: Some(true), bass_looked: true };
        let text = serde_json::to_string(&r).unwrap();
        assert_eq!(text, r#"{"done":true,"bond":5,"bass":true,"bass_looked":true}"#);
        assert_eq!(serde_json::from_str::<Record>(&text).unwrap(), r);
        // A test build's mark of the keys is not read
        let old: Record = serde_json::from_str(r#"{"done":true,"keys":12345}"#).unwrap();
        assert_eq!(old, Record { done: true, tries: 0, bond: 0, bass: None, bass_looked: false });
    }
}
