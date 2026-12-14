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
//! that gives LE keys but does not use LE.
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
/// Tries that failed (no advert, no link, no encryption) before the device
/// is no longer looked at
pub const MAX_TRIES: u8 = 3;

// GATT services that tell LE Audio
const PACS: u16 = 0x1850;
const ASCS: u16 = 0x184E;

/// What came of a look
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Its services list PACS and ASCS
    LeAudio,
    /// Its services were read, without them
    NoLeAudio,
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
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

impl Record {
    /// The record after a look with the bond `bond`; None: unchanged
    pub fn after(record: Option<&Record>, bond: u32, outcome: Outcome) -> Option<Record> {
        let tries = record.filter(|r| r.bond == bond).map_or(0, |r| r.tries);
        match outcome {
            Outcome::LeAudio | Outcome::NoLeAudio => Some(Record { done: true, tries, bond }),
            Outcome::Failed => {
                let tries = tries.saturating_add(1);
                Some(Record { done: tries >= MAX_TRIES, tries, bond })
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

/// The outcome of the GATT services read (16-bit UUIDs)
pub fn outcome_of(services: &[u16]) -> Outcome {
    if services.is_empty() {
        Outcome::Failed
    } else if services.contains(&PACS) && services.contains(&ASCS) {
        Outcome::LeAudio
    } else {
        Outcome::NoLeAudio
    }
}

/// Connects to the device over LE with the stored keys and reads its
/// services. `seen`: the address it advertises with, when a scan just saw it;
/// else it is looked for first, and not connected to when it does not
/// advertise (a failed try).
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
    if stopped() {
        return Outcome::Skipped;
    }
    let device = match host.le_connect_with_keys(at, CONNECT_TIMEOUT) {
        Ok(d) => d,
        Err(e) if stopped() || e == bt_host::LE_CONNECT_BUSY => {
            tracing::info!("LE Audio check: not done ({e})");
            return Outcome::Skipped;
        }
        Err(e) => {
            tracing::info!("LE Audio check: no LE link to read the services ({e})");
            return Outcome::Failed;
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
        for o in [Outcome::LeAudio, Outcome::NoLeAudio] {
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
        let done = Record { done: true, tries: 2, bond: 1 };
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
    fn the_record_reads_back_and_old_files_have_none() {
        let r = Record { done: true, tries: 0, bond: 5 };
        let text = serde_json::to_string(&r).unwrap();
        assert_eq!(text, r#"{"done":true,"bond":5}"#);
        assert_eq!(serde_json::from_str::<Record>(&text).unwrap(), r);
        // A test build's mark of the keys is not read
        let old: Record = serde_json::from_str(r#"{"done":true,"keys":12345}"#).unwrap();
        assert_eq!(old, Record { done: true, tries: 0, bond: 0 });
    }
}
