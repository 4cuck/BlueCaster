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
        let (at, id) = open_at(host, addr, vendor, places, false, || {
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
/// `refused_ends`: a refused open tries no further place (the service may
/// be another app's at the moment: never open a second one beside it).
pub(super) fn open_at(
    host: &BtHost,
    addr: [u8; 6],
    vendor: &'static str,
    places: &[Place],
    refused_ends: bool,
    sink: impl Fn() -> RfcommSink,
) -> Option<(usize, u32)> {
    let mut opened = Err(RfcommError::ServiceNotFound);
    let mut at = 0;
    for (i, place) in places.iter().enumerate() {
        let go_on = match opened {
            Err(RfcommError::ServiceNotFound) => true,
            Err(RfcommError::Refused(_)) => !refused_ends,
            _ => false,
        };
        if !go_on {
            break;
        }
        at = i;
        opened = match *place {
            Place::Service(uuid) => {
                let Some(uuid) = bt_host::parse_uuid(uuid) else { continue };
                host.rfcomm_open(addr, uuid, sink())
            }
            Place::Uuid(uuid) => host.rfcomm_open(addr, uuid, sink()),
            Place::Channel(channel) => host.rfcomm_open_channel(addr, channel, sink()),
        };
    }
    opened
        .inspect_err(|e| {
            tracing::info!("{vendor}: no control channel ({e:?}), the earbuds' mode stays as it is");
        })
        .ok()
        .map(|o: RfcommOpened| (at, o.id))
}

impl Drop for Channel<'_> {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.host.rfcomm_close(self.id).wait();
        }
    }
}
