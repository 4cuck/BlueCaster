//! The RFCOMM channel to earbuds' own control service, over the link the stack
//! has to them. Closed when dropped.

use std::sync::mpsc;
use std::time::Instant;

use bt_host::{BtHost, RfcommError, RfcommEvent, RfcommOpened, RfcommSink};

/// Where a control service is looked for, tried in order
#[derive(Debug, Clone, Copy)]
pub enum Place {
    Service(&'static str),
    Channel(u8),
    /// A service UUID read from the device's SDP records (big endian)
    Uuid([u8; 16]),
    /// A GATT service of the earbuds over Bluetooth LE ([`super::gatt`]):
    /// only the noise control session opens it
    Gatt(super::gatt::GattPlace),
    /// Such a service at the LE address the earbuds advertise it from
    GattAdvertised(super::gatt::Advertised),
}

/// What came of waiting for data
pub(super) enum Received {
    Data(Vec<u8>),
    Timeout,
    /// The earbuds went away, or restart
    Closed,
}

pub(super) struct Channel<'a> {
    host: &'a BtHost,
    id: u32,
    events: mpsc::Receiver<RfcommEvent>,
    /// For the log
    vendor: &'static str,
    closed: bool,
}

impl<'a> Channel<'a> {
    pub(super) fn open(host: &'a BtHost, addr: [u8; 6], vendor: &'static str, places: &[Place]) -> Option<Channel<'a>> {
        Channel::open_from(host, addr, vendor, places).map(|(_, c)| c)
    }

    /// As [`Channel::open`], with the index into `places` of the place that
    /// opened: a caller that finds nothing of its own there tries the places
    /// after it
    pub(super) fn open_from(
        host: &'a BtHost,
        addr: [u8; 6],
        vendor: &'static str,
        places: &[Place],
    ) -> Option<(usize, Channel<'a>)> {
        let (tx, events) = mpsc::channel();
        let (at, id) = open_at(host, addr, vendor, places, || {
            let tx = tx.clone();
            Box::new(move |_, event| tx.send(event).is_ok())
        })?;
        Some((at, Channel { host, id, events, vendor, closed: false }))
    }

    /// False: not sent, and the channel counts as closed
    pub(super) fn send(&mut self, data: Vec<u8>) -> bool {
        let sent = self.host.rfcomm_send(self.id, data).wait().is_ok();
        self.closed |= !sent;
        sent
    }

    /// The channel closed, or a send failed
    pub(super) fn closed(&self) -> bool {
        self.closed
    }

    pub(super) fn receive(&mut self, deadline: Instant) -> Received {
        let left = deadline.saturating_duration_since(Instant::now());
        match self.events.recv_timeout(left) {
            Ok(RfcommEvent::Data(data)) => Received::Data(data),
            Ok(RfcommEvent::Closed(reason)) => {
                tracing::info!("{}: control channel closed ({reason:?})", self.vendor);
                self.closed = true;
                Received::Closed
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Received::Timeout,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.closed = true;
                Received::Closed
            }
        }
    }
}

/// Opens the channel at the first place that has one; its events go to the
/// sink `sink` makes. The index into `places` of the place that opened, and
/// the channel's id; None: no channel (logged).
pub(super) fn open_at(
    host: &BtHost,
    addr: [u8; 6],
    vendor: &'static str,
    places: &[Place],
    sink: impl Fn() -> RfcommSink,
) -> Option<(usize, u32)> {
    let tried = try_places(places, |_| false, false, |place| open_place(host, addr, place, sink()));
    if tried.opened.is_none() {
        let e = tried.error.unwrap_or(RfcommError::ServiceNotFound);
        tracing::info!("{vendor}: no control channel ({e:?}), the earbuds' mode stays as it is");
    }
    tried.opened
}

/// Opens one place; None: a service UUID that does not parse
pub(super) fn open_place(
    host: &BtHost,
    addr: [u8; 6],
    place: &Place,
    sink: RfcommSink,
) -> Option<Result<u32, RfcommError>> {
    let opened = match *place {
        Place::Service(uuid) => host.rfcomm_open(addr, bt_host::parse_uuid(uuid)?, sink),
        Place::Uuid(uuid) => host.rfcomm_open(addr, uuid, sink),
        Place::Channel(channel) => host.rfcomm_open_channel(addr, channel, sink),
        Place::Gatt(_) | Place::GattAdvertised(_) => return None,
    };
    Some(opened.map(|o: RfcommOpened| o.id))
}

/// BTstack's status when a channel of ours to that server channel exists
/// already (another app's, over the IPC passthrough)
const ALREADY_OPEN: u8 = 0x71;
/// BTstack's status when the device refused the channel (it answered DM):
/// its service takes one client, and another holds it
const DEVICE_REFUSED: u8 = 0x0D;

/// Whether an open failed because someone else holds the channel. Every
/// other refusal (an SDP query that failed or was busy, a link that could
/// not carry RFCOMM) says nothing about the place.
pub(super) fn held(e: RfcommError) -> bool {
    matches!(e, RfcommError::Refused(ALREADY_OPEN | DEVICE_REFUSED))
}

/// What came of trying places in turn ([`try_places`])
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Tried {
    /// The index of the place that opened, and the channel's id
    pub opened: Option<(usize, u32)>,
    /// Places the device's SDP lists no such service at
    pub missing: Vec<usize>,
    /// What the last failed place other than a missing service gave
    pub error: Option<RfcommError>,
}

/// Tries `places` in order, but those `skip` says, until one opens (`open`;
/// None: a place that cannot be opened at all). A missing service, a busy or
/// failed SDP query or no answer go on to the next place; no link ends the
/// search, and so does a place someone else holds when `held_ends` (never
/// open a second channel beside another app's).
pub(super) fn try_places(
    places: &[Place],
    skip: impl Fn(usize) -> bool,
    held_ends: bool,
    mut open: impl FnMut(&Place) -> Option<Result<u32, RfcommError>>,
) -> Tried {
    let mut tried = Tried::default();
    for (i, place) in places.iter().enumerate().filter(|&(i, _)| !skip(i)) {
        match open(place) {
            None => {}
            Some(Ok(id)) => {
                tried.opened = Some((i, id));
                break;
            }
            Some(Err(RfcommError::ServiceNotFound)) => tried.missing.push(i),
            Some(Err(e)) => {
                tried.error = Some(e);
                if e == RfcommError::NotConnected || (held_ends && held(e)) {
                    break;
                }
            }
        }
    }
    tried
}

/// Sends on a control link, an RFCOMM channel or a GATT one; false: not
/// sent
pub(super) fn send(host: &BtHost, id: u32, data: Vec<u8>) -> bool {
    if super::gatt::is_gatt(id) { super::gatt::send(host, id, data) } else { host.rfcomm_send(id, data).wait().is_ok() }
}

/// Closes a control link, an RFCOMM channel or a GATT one
pub(super) fn close(host: &BtHost, id: u32) {
    if super::gatt::is_gatt(id) {
        super::gatt::disconnect(host, id);
    } else {
        let _ = host.rfcomm_close(id).wait();
    }
}

impl Drop for Channel<'_> {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.host.rfcomm_close(self.id).wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: [Place; 3] = [Place::Channel(1), Place::Channel(2), Place::Channel(3)];

    /// `try_places` over [`PLACES`], each place giving its result
    fn tried(results: [Result<u32, RfcommError>; 3], skip: &[usize], held_ends: bool) -> (Tried, Vec<u8>) {
        let mut asked = Vec::new();
        let t = try_places(
            &PLACES,
            |i| skip.contains(&i),
            held_ends,
            |p| {
                let Place::Channel(c) = *p else { unreachable!() };
                asked.push(c);
                Some(results[c as usize - 1])
            },
        );
        (t, asked)
    }

    #[test]
    fn an_sdp_failure_busy_or_no_answer_goes_on_to_the_next_place() {
        use RfcommError::*;
        // A failed SDP query (BTstack's SDP_QUERY_INCOMPLETE), busy, no answer
        for e in [Refused(0x81), Refused(0x84), Busy, NoAnswer] {
            let (t, asked) = tried([Err(e), Err(ServiceNotFound), Ok(7)], &[], true);
            assert_eq!(t, Tried { opened: Some((2, 7)), missing: vec![1], error: Some(e) }, "{e:?}");
            assert_eq!(asked, [1, 2, 3]);
        }
    }

    #[test]
    fn a_place_someone_holds_ends_the_search() {
        use RfcommError::*;
        // Another channel of ours to it, or the device refused it
        for e in [Refused(ALREADY_OPEN), Refused(DEVICE_REFUSED)] {
            assert!(held(e));
            let (t, asked) = tried([Err(ServiceNotFound), Err(e), Ok(7)], &[], true);
            assert_eq!(t, Tried { opened: None, missing: vec![0], error: Some(e) });
            assert_eq!(asked, [1, 2]);
            // A codec switch's one-off open goes on, as before
            let (t, _) = tried([Err(ServiceNotFound), Err(e), Ok(7)], &[], false);
            assert_eq!(t.opened, Some((2, 7)));
        }
        assert!(!held(Refused(0x84)) && !held(NoAnswer));
        // No link: no place can open
        let (t, asked) = tried([Err(NotConnected), Ok(7), Ok(8)], &[], false);
        assert_eq!((t.opened, asked.len()), (None, 1));
    }

    #[test]
    fn places_skipped_are_not_opened() {
        use RfcommError::*;
        let (t, asked) = tried([Ok(5), Err(NoAnswer), Ok(7)], &[0], true);
        assert_eq!(t.opened, Some((2, 7)));
        assert_eq!(asked, [2, 3]);
        // Every place missing: nothing opened, no other error
        let (t, _) = tried([Err(ServiceNotFound); 3], &[], true);
        assert_eq!(t, Tried { opened: None, missing: vec![0, 1, 2], error: None });
    }
}
