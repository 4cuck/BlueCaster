//! Pairing: the receiving PC's side ([`Desk`], part of its receive loop)
//! and the sending PC's ([`pair`], a blocking call for a worker thread).
//! The exchange is in [`crate::wire`].
//!
//! The receiving side works only while pairing is open, keeps at most
//! [`MAX_EXCHANGES`] exchanges at once, starts at most a few a second (each
//! costs SPAKE2's scalar multiplications, and the crate allocates for
//! them), answers with datagrams no longer than the ones it got, and
//! closes after [`MAX_PAIR_FAILURES`] wrong codes, after one success, or
//! when [`crate::PAIRING_OPEN_FOR`] has passed.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use spake2::{Ed25519Group, Identity as SpakeId, Password, Spake2};
use zeroize::{Zeroize, Zeroizing};

use crate::crypto::{self, Bucket, PairingKeys};
use crate::receive::{PairingClosed, PairingEvent};
use crate::wire::{
    self, HEADER, Header, ID_LEN, MAC_LEN, MAX_NAME, PAIR_BUSY, PAIR_CLOSED, PAIR_CONFIRM_LEN, PAIR_OK,
    PAIR_RESULT_LEN, PAIR_START_LEN, PAIR_WRONG_CODE, SPAKE_MSG, id_at, kind,
};
use crate::{Identity, MAX_PAIR_FAILURES, Pairing, PeerId};

/// Exchanges in progress at once on the receiving side
pub(crate) const MAX_EXCHANGES: usize = 4;
/// An exchange not confirmed within this is dropped (a finished one is
/// kept this long to answer a repeated confirmation)
const EXCHANGE_TTL: Duration = Duration::from_secs(15);
/// The sending side repeats a datagram not answered within this
const RESEND_EVERY: Duration = Duration::from_millis(500);

/// Offsets in a start / reply: the sender's id, the receiver's id, a name
/// field, the SPAKE2 message
const OFF_SENDER: usize = HEADER;
const OFF_RECEIVER: usize = HEADER + ID_LEN;
const OFF_NAME: usize = HEADER + 2 * ID_LEN;
const OFF_SPAKE: usize = OFF_NAME + 1 + MAX_NAME;
/// Offset of the MAC in a confirm / result
const OFF_MAC: usize = HEADER + 2 * ID_LEN;

/// Why pairing on the sending PC failed
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PairError {
    /// Not six digits
    #[error("the code is not six digits")]
    BadCode,
    /// The receiving PC checked the code and it was wrong (one attempt
    /// used)
    #[error("wrong code")]
    WrongCode,
    /// Pairing is not open on the receiving PC (never opened, expired, or
    /// closed after too many wrong codes)
    #[error("pairing is not open there")]
    Closed,
    /// The receiving PC is busy with other pairing attempts
    #[error("the receiving PC is busy")]
    Busy,
    /// No answer in time (not there, not receiving, or a firewall)
    #[error("no answer")]
    NoAnswer,
    /// The receiving PC accepted, but its key confirmation did not check
    /// out: not the PC the code came from
    #[error("key confirmation failed")]
    Mismatch,
    /// The socket could not be opened or used
    #[error("socket error: {0:?}")]
    Io(io::ErrorKind),
}

/// Whether `code` is six ASCII digits
pub(crate) fn code_ok(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
}

/// A new random 6-digit code (uniform: rejection sampling)
pub(crate) fn new_code() -> String {
    loop {
        let v = crypto::random_u32();
        // The largest multiple of 10^6 below 2^32
        if v < 4_294_000_000 {
            return format!("{:06}", v % 1_000_000);
        }
    }
}

fn spake_ids(sender: &PeerId, receiver: &PeerId) -> (SpakeId, SpakeId) {
    (SpakeId::new(sender), SpakeId::new(receiver))
}

/// The keys of an exchange from SPAKE2's key; the key itself is wiped
fn keys_of(mut spake_key: Vec<u8>) -> PairingKeys {
    let keys = crypto::pairing_keys(&spake_key);
    spake_key.zeroize();
    keys
}

/// A pairing result datagram
fn encode_result(
    buf: &mut [u8; PAIR_RESULT_LEN],
    status: u16,
    sender: &PeerId,
    receiver: &PeerId,
    mac: Option<&[u8; MAC_LEN]>,
) {
    wire::write_header(buf, kind::PAIR_RESULT, status, 0, 0);
    buf[OFF_SENDER..OFF_SENDER + ID_LEN].copy_from_slice(sender);
    buf[OFF_RECEIVER..OFF_RECEIVER + ID_LEN].copy_from_slice(receiver);
    match mac {
        Some(m) => buf[OFF_MAC..].copy_from_slice(m),
        None => buf[OFF_MAC..].fill(0),
    }
}

// ---------------------------------------------------------------------------
// The receiving PC
// ---------------------------------------------------------------------------

struct Exchange {
    from: SocketAddr,
    sender: PeerId,
    sender_name: String,
    start: [u8; PAIR_START_LEN],
    reply: [u8; PAIR_START_LEN],
    keys: PairingKeys,
    created: Instant,
    /// Confirmed: the success result, sent again if the confirmation comes
    /// again
    done: Option<[u8; PAIR_RESULT_LEN]>,
}

struct Open {
    code: Zeroizing<String>,
    until: Instant,
    failures: u32,
}

/// The receiving PC's pairing: open or not, the exchanges in progress
pub(crate) struct Desk {
    open: Option<Open>,
    exchanges: [Option<Box<Exchange>>; MAX_EXCHANGES],
    /// SPAKE2 computations
    starts: Bucket,
    /// Every pairing answer
    replies: Bucket,
}

impl Default for Desk {
    fn default() -> Self {
        Desk { open: None, exchanges: Default::default(), starts: Bucket::new(4, 2), replies: Bucket::new(8, 8) }
    }
}

impl Desk {
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The open code and its deadline
    pub(crate) fn current(&self) -> Option<(&str, Instant)> {
        self.open.as_ref().map(|o| (o.code.as_str(), o.until))
    }

    /// Answers and computations refused by the rate limits since the last
    /// call
    pub(crate) fn take_refused(&mut self) -> u64 {
        self.starts.take_refused() + self.replies.take_refused()
    }

    /// Opens pairing with `code` until `until` (a new code replaces an
    /// open one and its failures)
    pub(crate) fn open(&mut self, code: &str, until: Instant) {
        self.clear_pending();
        self.open = Some(Open { code: Zeroizing::new(code.to_owned()), until, failures: 0 });
        tracing::info!("PC audio link: pairing open");
    }

    /// Closes pairing; the exchanges in progress go (finished ones stay to
    /// answer a repeated confirmation)
    pub(crate) fn close(&mut self, reason: PairingClosed, events: &mut dyn FnMut(PairingEvent)) {
        if self.open.take().is_some() {
            tracing::info!(?reason, "PC audio link: pairing closed");
            events(PairingEvent::Closed(reason));
        }
        self.clear_pending();
    }

    fn clear_pending(&mut self) {
        for e in self.exchanges.iter_mut() {
            if e.as_ref().is_some_and(|x| x.done.is_none()) {
                *e = None;
            }
        }
    }

    /// Expiry: pairing open too long, exchanges too old
    pub(crate) fn tick(&mut self, now: Instant, events: &mut dyn FnMut(PairingEvent)) {
        if self.open.as_ref().is_some_and(|o| now >= o.until) {
            self.close(PairingClosed::Expired, events);
        }
        for e in self.exchanges.iter_mut() {
            if e.as_ref().is_some_and(|x| now.saturating_duration_since(x.created) >= EXCHANGE_TTL) {
                *e = None;
            }
        }
    }

    /// Exchanges held (for the tests: fixed memory)
    #[cfg(test)]
    pub(crate) fn exchanges(&self) -> usize {
        self.exchanges.iter().flatten().count()
    }

    /// A pairing datagram (start or confirm, already checked by
    /// [`wire::parse_header`]). Returns the length of the answer written to
    /// `out`, if any.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn datagram(
        &mut self,
        b: &[u8],
        h: &Header,
        from: SocketAddr,
        now: Instant,
        me: &Identity,
        out: &mut [u8; PAIR_START_LEN],
        events: &mut dyn FnMut(PairingEvent),
    ) -> Option<usize> {
        if id_at(b, OFF_RECEIVER) != me.id {
            return None;
        }
        let sender = id_at(b, OFF_SENDER);
        match h.kind {
            kind::PAIR_START => self.start(b, from, sender, now, me, out),
            kind::PAIR_CONFIRM => self.confirm(b, from, sender, now, me, out, events),
            _ => None,
        }
    }

    fn refuse(&mut self, status: u16, sender: &PeerId, me: &Identity, now: Instant, out: &mut [u8]) -> Option<usize> {
        if !self.replies.take(now) {
            return None;
        }
        let mut r = [0u8; PAIR_RESULT_LEN];
        encode_result(&mut r, status, sender, &me.id, None);
        out[..PAIR_RESULT_LEN].copy_from_slice(&r);
        Some(PAIR_RESULT_LEN)
    }

    fn start(
        &mut self,
        b: &[u8],
        from: SocketAddr,
        sender: PeerId,
        now: Instant,
        me: &Identity,
        out: &mut [u8; PAIR_START_LEN],
    ) -> Option<usize> {
        if self.open.is_none() {
            return self.refuse(PAIR_CLOSED, &sender, me, now, out);
        }
        let name = wire::read_name(&b[OFF_NAME..])?;
        // The same start again (its reply was lost): the same reply
        if let Some(e) = self.exchanges.iter().flatten().find(|e| e.from == from && e.sender == sender)
            && e.start[..] == b[..PAIR_START_LEN]
            && e.done.is_none()
        {
            let reply = e.reply;
            if !self.replies.take(now) {
                return None;
            }
            out.copy_from_slice(&reply);
            return Some(PAIR_START_LEN);
        }
        // A free place: empty, or this sender's earlier exchange from there
        let place = self
            .exchanges
            .iter()
            .position(|e| e.as_ref().is_some_and(|x| x.from == from && x.sender == sender && x.done.is_none()))
            .or_else(|| self.exchanges.iter().position(Option::is_none));
        let Some(place) = place else { return self.refuse(PAIR_BUSY, &sender, me, now, out) };
        if !self.starts.take(now) || !self.replies.take(now) {
            return None;
        }
        let (ida, idb) = spake_ids(&sender, &me.id);
        let password = Password::new(self.open.as_ref()?.code.as_bytes());
        let (state, msg_b) = Spake2::<Ed25519Group>::start_b(&password, &ida, &idb);
        if msg_b.len() != SPAKE_MSG {
            return None;
        }
        let key = state.finish(&b[OFF_SPAKE..OFF_SPAKE + SPAKE_MSG]).ok()?;
        let mut reply = [0u8; PAIR_START_LEN];
        wire::write_header(&mut reply, kind::PAIR_REPLY, 0, 0, 0);
        reply[OFF_SENDER..OFF_SENDER + ID_LEN].copy_from_slice(&sender);
        reply[OFF_RECEIVER..OFF_RECEIVER + ID_LEN].copy_from_slice(&me.id);
        wire::write_name(&mut reply[OFF_NAME..], &me.name);
        reply[OFF_SPAKE..].copy_from_slice(&msg_b);
        let mut start = [0u8; PAIR_START_LEN];
        start.copy_from_slice(&b[..PAIR_START_LEN]);
        self.exchanges[place] = Some(Box::new(Exchange {
            from,
            sender,
            sender_name: name.to_owned(),
            start,
            reply,
            keys: keys_of(key),
            created: now,
            done: None,
        }));
        out.copy_from_slice(&reply);
        Some(PAIR_START_LEN)
    }

    #[allow(clippy::too_many_arguments)]
    fn confirm(
        &mut self,
        b: &[u8],
        from: SocketAddr,
        sender: PeerId,
        now: Instant,
        me: &Identity,
        out: &mut [u8; PAIR_START_LEN],
        events: &mut dyn FnMut(PairingEvent),
    ) -> Option<usize> {
        let place =
            self.exchanges.iter().position(|e| e.as_ref().is_some_and(|x| x.from == from && x.sender == sender))?;
        let e = self.exchanges[place].as_ref()?;
        let given = &b[OFF_MAC..OFF_MAC + MAC_LEN];
        if let Some(done) = e.done {
            // Repeated: the same answer, if this is the same confirmation
            let same = crypto::mac_ok(&e.keys.confirm_sender[..], &[&e.start, &e.reply], given);
            if !same || !self.replies.take(now) {
                return None;
            }
            out[..PAIR_RESULT_LEN].copy_from_slice(&done);
            return Some(PAIR_RESULT_LEN);
        }
        self.open.as_ref()?;
        if crypto::mac_ok(&e.keys.confirm_sender[..], &[&e.start, &e.reply], given) {
            let mac_r = crypto::mac(&e.keys.confirm_receiver[..], &[&e.start, &e.reply]);
            let mut result = [0u8; PAIR_RESULT_LEN];
            encode_result(&mut result, PAIR_OK, &sender, &me.id, Some(&mac_r));
            let pairing = Pairing { peer_id: sender, name: e.sender_name.clone(), key: *e.keys.long_term };
            if let Some(x) = self.exchanges[place].as_mut() {
                x.done = Some(result);
                x.created = now;
            }
            tracing::info!("PC audio link: a PC paired");
            events(PairingEvent::Paired(pairing));
            self.close(PairingClosed::Paired, events);
            // The answer goes out whatever the rate: it ends the exchange
            out[..PAIR_RESULT_LEN].copy_from_slice(&result);
            return Some(PAIR_RESULT_LEN);
        }
        self.exchanges[place] = None;
        let failures = {
            let open = self.open.as_mut()?;
            open.failures += 1;
            open.failures
        };
        tracing::info!(failures, "PC audio link: pairing: wrong code");
        events(PairingEvent::WrongCode { failures });
        if failures >= MAX_PAIR_FAILURES {
            self.close(PairingClosed::TooManyAttempts, events);
        }
        self.refuse(PAIR_WRONG_CODE, &sender, me, now, out)
    }
}

// ---------------------------------------------------------------------------
// The sending PC
// ---------------------------------------------------------------------------

/// Pairs this PC (`me`) with the receiving PC `peer` at `target` (from
/// [`crate::discover`], or typed), with the code that PC shows. Blocks for
/// up to `timeout` (a few seconds is plenty on a local network): call it
/// from a worker thread. The result is to be stored by the caller.
pub fn pair(
    target: SocketAddr,
    me: &Identity,
    peer: PeerId,
    code: &str,
    timeout: Duration,
) -> Result<Pairing, PairError> {
    let code = code.trim();
    if !code_ok(code) {
        return Err(PairError::BadCode);
    }
    let local = SocketAddr::from((crate::local_ip(target.is_ipv6()), 0));
    let io = |e: io::Error| PairError::Io(e.kind());
    let socket = UdpSocket::bind(local).map_err(io)?;
    // A start, and the SPAKE2 state of it (made again when a reply that
    // does not fit spent it)
    let begin = || -> Result<(Spake2<Ed25519Group>, [u8; PAIR_START_LEN]), PairError> {
        let (ida, idb) = spake_ids(&me.id, &peer);
        let (state, msg_a) = Spake2::<Ed25519Group>::start_a(&Password::new(code.as_bytes()), &ida, &idb);
        if msg_a.len() != SPAKE_MSG {
            return Err(PairError::Mismatch);
        }
        let mut start = [0u8; PAIR_START_LEN];
        wire::write_header(&mut start, kind::PAIR_START, 0, 0, 0);
        start[OFF_SENDER..OFF_SENDER + ID_LEN].copy_from_slice(&me.id);
        start[OFF_RECEIVER..OFF_RECEIVER + ID_LEN].copy_from_slice(&peer);
        wire::write_name(&mut start[OFF_NAME..], &me.name);
        start[OFF_SPAKE..].copy_from_slice(&msg_a);
        Ok((state, start))
    };
    let (state, mut start) = begin()?;

    let deadline = Instant::now() + timeout;
    let mut state = Some(state);
    // A success answer whose MAC did not check out (kept waiting for the
    // real one; the result if none comes)
    let mut mismatch = false;
    // After the reply: the confirmation, the keys, the receiving PC's name
    let mut confirmed: Option<([u8; PAIR_CONFIRM_LEN], PairingKeys, [u8; PAIR_START_LEN], String)> = None;
    let mut next_send = Instant::now();
    let mut buf = [0u8; wire::MAX_DATAGRAM];
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(if mismatch { PairError::Mismatch } else { PairError::NoAnswer });
        }
        if now >= next_send {
            let datagram: &[u8] = match &confirmed {
                Some((c, ..)) => c,
                None => &start,
            };
            // A failed send is tried again with the next round
            let _ = socket.send_to(datagram, target);
            next_send = now + RESEND_EVERY;
        }
        let wait = next_send.min(deadline).saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
        socket.set_read_timeout(Some(wait)).map_err(io)?;
        let (len, from) = match socket.recv_from(&mut buf) {
            Ok(r) => r,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            // Windows: an ICMP port unreachable of an earlier send
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => continue,
            Err(_) => continue,
        };
        // Answers only from where the start went (one from anywhere else
        // is not the receiving PC's)
        if from.ip() != target.ip() || from.port() != target.port() {
            continue;
        }
        let b = &buf[..len];
        let Ok(h) = wire::parse_header(b) else { continue };
        if !matches!(h.kind, kind::PAIR_REPLY | kind::PAIR_RESULT)
            || id_at(b, OFF_SENDER) != me.id
            || id_at(b, OFF_RECEIVER) != peer
        {
            continue;
        }
        match (h.kind, &confirmed) {
            (kind::PAIR_REPLY, None) => {
                let Some(name) = wire::read_name(&b[OFF_NAME..]) else { continue };
                let Some(s) = state.take() else { continue };
                let Ok(key) = s.finish(&b[OFF_SPAKE..OFF_SPAKE + SPAKE_MSG]) else {
                    // Not a valid reply: start afresh and wait for the real one
                    let (s, st) = begin()?;
                    (state, start) = (Some(s), st);
                    next_send = Instant::now();
                    continue;
                };
                let keys = keys_of(key);
                let mut reply = [0u8; PAIR_START_LEN];
                reply.copy_from_slice(&b[..PAIR_START_LEN]);
                let mac_s = crypto::mac(&keys.confirm_sender[..], &[&start, &reply]);
                let mut confirm = [0u8; PAIR_CONFIRM_LEN];
                wire::write_header(&mut confirm, kind::PAIR_CONFIRM, 0, 0, 0);
                confirm[OFF_SENDER..OFF_SENDER + ID_LEN].copy_from_slice(&me.id);
                confirm[OFF_RECEIVER..OFF_RECEIVER + ID_LEN].copy_from_slice(&peer);
                confirm[OFF_MAC..].copy_from_slice(&mac_s);
                confirmed = Some((confirm, keys, reply, name.to_owned()));
                next_send = Instant::now();
            }
            (kind::PAIR_RESULT, _) => match h.flags {
                PAIR_OK => {
                    let Some((_, keys, reply, name)) = &confirmed else { continue };
                    if !crypto::mac_ok(&keys.confirm_receiver[..], &[&start, reply], &b[OFF_MAC..OFF_MAC + MAC_LEN]) {
                        mismatch = true;
                        continue;
                    }
                    return Ok(Pairing { peer_id: peer, name: name.clone(), key: *keys.long_term });
                }
                PAIR_WRONG_CODE if confirmed.is_some() => return Err(PairError::WrongCode),
                PAIR_CLOSED => return Err(PairError::Closed),
                PAIR_BUSY => return Err(PairError::Busy),
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::PAIRING_OPEN_FOR;

    pub(crate) fn me(n: u8) -> Identity {
        Identity { id: [n; ID_LEN], name: format!("PC {n}") }
    }

    fn addr(n: u8) -> SocketAddr {
        SocketAddr::from(([192, 168, 1, n], 40_000))
    }

    /// The sending side's steps without a socket: start, then the confirm
    /// for a reply
    pub(crate) struct Client {
        pub(crate) me: Identity,
        peer: PeerId,
        state: Option<Spake2<Ed25519Group>>,
        pub(crate) start: [u8; PAIR_START_LEN],
        keys: Option<(PairingKeys, [u8; PAIR_START_LEN])>,
    }

    impl Client {
        pub(crate) fn new(me: Identity, peer: PeerId, code: &str) -> Client {
            let (ida, idb) = spake_ids(&me.id, &peer);
            let (state, msg_a) = Spake2::<Ed25519Group>::start_a(&Password::new(code.as_bytes()), &ida, &idb);
            let mut start = [0u8; PAIR_START_LEN];
            wire::write_header(&mut start, kind::PAIR_START, 0, 0, 0);
            start[OFF_SENDER..OFF_SENDER + ID_LEN].copy_from_slice(&me.id);
            start[OFF_RECEIVER..OFF_RECEIVER + ID_LEN].copy_from_slice(&peer);
            wire::write_name(&mut start[OFF_NAME..], &me.name);
            start[OFF_SPAKE..].copy_from_slice(&msg_a);
            Client { me, peer, state: Some(state), start, keys: None }
        }

        pub(crate) fn confirm(&mut self, reply: &[u8]) -> [u8; PAIR_CONFIRM_LEN] {
            let key = self.state.take().unwrap().finish(&reply[OFF_SPAKE..OFF_SPAKE + SPAKE_MSG]).unwrap();
            let keys = keys_of(key);
            let mut r = [0u8; PAIR_START_LEN];
            r.copy_from_slice(&reply[..PAIR_START_LEN]);
            let mac_s = crypto::mac(&keys.confirm_sender[..], &[&self.start, &r]);
            let mut confirm = [0u8; PAIR_CONFIRM_LEN];
            wire::write_header(&mut confirm, kind::PAIR_CONFIRM, 0, 0, 0);
            confirm[OFF_SENDER..OFF_SENDER + ID_LEN].copy_from_slice(&self.me.id);
            confirm[OFF_RECEIVER..OFF_RECEIVER + ID_LEN].copy_from_slice(&self.peer);
            confirm[OFF_MAC..].copy_from_slice(&mac_s);
            self.keys = Some((keys, r));
            confirm
        }

        /// The long-term key if the receiver's MAC checks out
        pub(crate) fn finish(&self, result: &[u8]) -> Option<[u8; 32]> {
            let (keys, reply) = self.keys.as_ref()?;
            crypto::mac_ok(&keys.confirm_receiver[..], &[&self.start, reply], &result[OFF_MAC..OFF_MAC + MAC_LEN])
                .then(|| *keys.long_term)
        }
    }

    struct Fixture {
        desk: Desk,
        me: Identity,
        t0: Instant,
        events: Vec<PairingEvent>,
    }

    impl Fixture {
        fn new() -> Fixture {
            let t0 = Instant::now();
            let mut desk = Desk::default();
            desk.open("123456", t0 + PAIRING_OPEN_FOR);
            Fixture { desk, me: me(9), t0, events: Vec::new() }
        }

        /// Sends `b` from `from` at `ms`; the answer
        fn send(&mut self, b: &[u8], from: SocketAddr, ms: u64) -> Option<Vec<u8>> {
            let h = wire::parse_header(b).ok()?;
            let mut out = [0u8; PAIR_START_LEN];
            let now = self.t0 + Duration::from_millis(ms);
            let events = &mut self.events;
            let len = self.desk.datagram(b, &h, from, now, &self.me, &mut out, &mut |e| events.push(e))?;
            Some(out[..len].to_vec())
        }
    }

    fn status(result: &[u8]) -> u16 {
        wire::parse_header(result).unwrap().flags
    }

    #[test]
    fn the_right_code_pairs_both_sides_with_the_same_key() {
        let mut f = Fixture::new();
        let mut c = Client::new(me(1), f.me.id, "123456");
        let reply = f.send(&c.start, addr(1), 0).unwrap();
        assert_eq!(wire::parse_header(&reply).unwrap().kind, kind::PAIR_REPLY);
        assert_eq!(wire::read_name(&reply[OFF_NAME..]), Some("PC 9"));
        let confirm = c.confirm(&reply);
        let result = f.send(&confirm, addr(1), 10).unwrap();
        assert_eq!(status(&result), PAIR_OK);
        let key = c.finish(&result).expect("the receiver's confirmation checks out");
        let PairingEvent::Paired(p) = &f.events[0] else { panic!("{:?}", f.events) };
        assert_eq!((p.peer_id, p.name.as_str(), p.key), ([1; ID_LEN], "PC 1", key));
        assert_eq!(f.events[1], PairingEvent::Closed(PairingClosed::Paired));
        assert!(!f.desk.is_open());
        // The confirmation again (its answer was lost): the same answer
        assert_eq!(f.send(&confirm, addr(1), 20), Some(result));
        // A new start now: closed
        let c2 = Client::new(me(2), f.me.id, "123456");
        assert_eq!(f.send(&c2.start, addr(2), 30).map(|r| status(&r)), Some(PAIR_CLOSED));
    }

    #[test]
    fn three_wrong_codes_close_pairing() {
        let mut f = Fixture::new();
        for n in 1..=3u8 {
            let mut c = Client::new(me(1), f.me.id, "654321");
            let reply = f.send(&c.start, addr(1), u64::from(n) * 1000).unwrap();
            let confirm = c.confirm(&reply);
            let result = f.send(&confirm, addr(1), u64::from(n) * 1000 + 10).unwrap();
            assert_eq!(status(&result), PAIR_WRONG_CODE);
            assert!(c.finish(&result).is_none());
            assert!(f.events.contains(&PairingEvent::WrongCode { failures: u32::from(n) }));
        }
        assert_eq!(f.events.last(), Some(&PairingEvent::Closed(PairingClosed::TooManyAttempts)));
        assert!(!f.desk.is_open());
        // Even the right code now: closed, a new code is needed
        let c = Client::new(me(1), f.me.id, "123456");
        assert_eq!(f.send(&c.start, addr(1), 5000).map(|r| status(&r)), Some(PAIR_CLOSED));
        assert!(!f.events.iter().any(|e| matches!(e, PairingEvent::Paired(_))));
    }

    #[test]
    fn pairing_expires_after_two_minutes() {
        let mut f = Fixture::new();
        let events = &mut f.events;
        f.desk.tick(f.t0 + PAIRING_OPEN_FOR - Duration::from_millis(1), &mut |e| events.push(e));
        assert!(f.desk.is_open());
        f.desk.tick(f.t0 + PAIRING_OPEN_FOR, &mut |e| events.push(e));
        assert!(!f.desk.is_open());
        assert_eq!(f.events, [PairingEvent::Closed(PairingClosed::Expired)]);
        let c = Client::new(me(1), f.me.id, "123456");
        assert_eq!(f.send(&c.start, addr(1), 121_000).map(|r| status(&r)), Some(PAIR_CLOSED));
    }

    #[test]
    fn a_recorded_exchange_replayed_fails() {
        let mut f = Fixture::new();
        let mut c = Client::new(me(1), f.me.id, "123456");
        let reply = f.send(&c.start, addr(1), 0).unwrap();
        let confirm = c.confirm(&reply);
        // Recorded, then pairing done and opened again with a new code
        assert_eq!(status(&f.send(&confirm, addr(1), 10).unwrap()), PAIR_OK);
        f.desk.open("111111", f.t0 + PAIRING_OPEN_FOR);
        f.events.clear();
        // The attacker replays the start and the confirmation from another
        // address: a fresh reply, and the old confirmation does not fit it
        let fresh = f.send(&c.start, addr(66), 1000).unwrap();
        assert_ne!(fresh[OFF_SPAKE..], reply[OFF_SPAKE..]);
        assert_eq!(f.send(&confirm, addr(66), 1010).map(|r| status(&r)), Some(PAIR_WRONG_CODE));
        assert!(!f.events.iter().any(|e| matches!(e, PairingEvent::Paired(_))));
        // Even with the same code open again
        f.desk.open("123456", f.t0 + PAIRING_OPEN_FOR);
        let _ = f.send(&c.start, addr(67), 2000).unwrap();
        assert_eq!(f.send(&confirm, addr(67), 2010).map(|r| status(&r)), Some(PAIR_WRONG_CODE));
    }

    #[test]
    fn a_wrong_receiver_confirmation_is_caught() {
        let mut f = Fixture::new();
        let mut c = Client::new(me(1), f.me.id, "123456");
        let reply = f.send(&c.start, addr(1), 0).unwrap();
        let confirm = c.confirm(&reply);
        let mut result = f.send(&confirm, addr(1), 10).unwrap();
        assert!(c.finish(&result).is_some());
        // A changed MAC (a party without the key)
        result[OFF_MAC] ^= 1;
        assert!(c.finish(&result).is_none());
        // A reply from a receiver with another code: the sender's
        // confirmation does not check out there, and that receiver's MAC_R
        // would not here
        let mut other = Desk::default();
        other.open("000000", f.t0 + PAIRING_OPEN_FOR);
        let mut c = Client::new(me(1), f.me.id, "123456");
        let mut out = [0u8; PAIR_START_LEN];
        let h = wire::parse_header(&c.start).unwrap();
        let len = other.datagram(&c.start, &h, addr(1), f.t0, &f.me, &mut out, &mut |_| {}).unwrap();
        let confirm = c.confirm(&out[..len]);
        let h = wire::parse_header(&confirm).unwrap();
        let len = other.datagram(&confirm, &h, addr(1), f.t0, &f.me, &mut out, &mut |_| {}).unwrap();
        assert_eq!(status(&out[..len]), PAIR_WRONG_CODE);
    }

    #[test]
    fn starts_are_bounded() {
        let mut f = Fixture::new();
        // Many spoofed senders at once: at most MAX_EXCHANGES held, a few
        // SPAKE2 computations a second, answers no longer than the starts
        let (mut got, mut sent) = (0usize, 0usize);
        for n in 0..200u32 {
            let c = Client::new(me((n % 250) as u8), f.me.id, "000000");
            let from = SocketAddr::from(([10, 0, (n >> 8) as u8, n as u8], 1000));
            sent += c.start.len();
            if let Some(r) = f.send(&c.start, from, u64::from(n) * 5) {
                got += r.len();
            }
            assert!(f.desk.exchanges() <= MAX_EXCHANGES);
        }
        assert!(got <= sent, "{got} > {sent}");
        // 1 s of starts: the burst and about 8 answers a second at most
        assert!(got <= 16 * PAIR_START_LEN, "{got}");
    }

    #[test]
    fn codes_are_six_digits() {
        for _ in 0..100 {
            let c = new_code();
            assert!(code_ok(&c), "{c}");
        }
        assert!(!code_ok("12345") && !code_ok("1234567") && !code_ok("12a456") && !code_ok("１２３４５６"));
    }
}
