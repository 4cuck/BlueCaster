//! The sending side: the capture's audio, as s16 stereo in 5 ms packets, to
//! one paired receiver, over a session set up by an authenticated handshake
//! ([`crate::wire`]).
//!
//! The capture thread converts into a ring ([`CaptureSink`]) and wakes the
//! send thread, which sets up the session (again when the receiver stops
//! answering), cuts the ring into sealed packets, sends a hello once a
//! second and takes the receiver's reports and microphone from the same
//! socket. Neither side allocates or blocks once running.

use std::io;
use std::net::{Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use audio_capture::{Format, Sink};
use zeroize::Zeroizing;

use crate::convert::{Downmix, frame, whole_frames};
use crate::crypto::{self, OpenError, Opener, Sealer};
use crate::mic::{MicHandler, SeqTrack};
use crate::wire::{
    self, AUDIO_PREFIX, COOKIE_LEN, DIR_TO_RECEIVER, DIR_TO_SENDER, FRAME_BYTES, HEADER, HELLO_PLAIN, HELLO_WANTS_MIC,
    ID_LEN, KEY_LEN, MAC_LEN, MAX_DATAGRAM, MAX_FRAMES, MIC_PREFIX, NONCE_LEN, SESSION_INIT_LEN, TAG, id_at, kind,
};
use crate::{Identity, Pairing, PeerId};

/// The ring between the capture and the send thread, in frames (500 ms at
/// 48 kHz)
const RING_FRAMES: usize = 24_000;
/// A hello this often
const HELLO_EVERY: Duration = Duration::from_secs(1);
/// The receiver counts as answering this long after its last report
const ANSWERED_FOR: Duration = Duration::from_secs(3);
/// Nothing authentic from the receiver for this long: a new handshake (it
/// may have restarted and lost the session)
const REHANDSHAKE_AFTER: Duration = Duration::from_secs(3);
/// A handshake not answered is sent again after this
const HANDSHAKE_RETRY: Duration = Duration::from_secs(1);
/// Longest wait of the send thread without a wake-up from the capture
const IDLE_WAIT: Duration = Duration::from_millis(50);
/// The same while the microphone arrives (5 ms packets)
const MIC_WAIT: Duration = Duration::from_millis(5);
/// The microphone handler's tick this often
const MIC_TICK: Duration = Duration::from_millis(200);
/// No microphone packet for this long: it left
const MIC_QUIET: Duration = Duration::from_secs(1);
/// Most datagrams read from the socket per wake-up
const MAX_READS: usize = 64;
/// Send errors are logged at most this often
const LOG_EVERY: Duration = Duration::from_secs(10);

/// What a sender starts with
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderConfig {
    /// The receiving PC's address and link port (found, or typed)
    pub target: SocketAddr,
    /// This PC: its install id and name (cut to 64 bytes)
    pub me: Identity,
    /// The receiving PC, as paired
    pub pairing: Pairing,
    /// Ask the receiving PC for its headset microphone
    pub want_mic: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SenderStats {
    /// A report of the receiver arrived within the last 3 s
    pub answered: bool,
    /// A session is set up (the receiver accepted this PC's handshake)
    pub connected: bool,
    /// Handshakes sent (one a second while the receiver does not answer)
    pub handshakes: u64,
    /// Audio packets sent
    pub packets: u64,
    /// Audio packets the receiver missed, from its latest report
    pub lost: u64,
    pub send_errors: u64,
    /// Captured frames dropped because the ring was full
    pub dropped_frames: u64,
    /// The capture's rate is neither 44100 nor 48000: nothing is sent
    pub unsupported_format: bool,
    /// Datagrams from the receiver's side that failed authentication or
    /// were replays
    pub rejected: u64,
    /// The receiver's microphone arrived within the last second
    pub mic_arriving: bool,
    /// Microphone packets received, and missed (seq gaps)
    pub mic_packets: u64,
    pub mic_lost: u64,
}

/// What travels in the ring: frames, and the rate of the frames after it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Frame([i16; 2]),
    Rate(u32),
}

#[derive(Debug)]
struct Shared {
    stop: AtomicBool,
    started: Instant,
    /// Milliseconds since `started` of the latest report, plus one (0: none)
    report_at: AtomicU64,
    /// The same for the latest microphone packet
    mic_at: AtomicU64,
    connected: AtomicBool,
    handshakes: AtomicU64,
    packets: AtomicU64,
    lost: AtomicU64,
    send_errors: AtomicU64,
    dropped_frames: AtomicU64,
    unsupported: AtomicBool,
    rejected: AtomicU64,
    mic_packets: AtomicU64,
    mic_lost: AtomicU64,
    want_mic: AtomicBool,
    /// A new address of the receiver, for the send thread
    new_target: Mutex<Option<SocketAddr>>,
}

impl Shared {
    fn new(want_mic: bool) -> Shared {
        Shared {
            stop: AtomicBool::new(false),
            started: Instant::now(),
            report_at: AtomicU64::new(0),
            mic_at: AtomicU64::new(0),
            connected: AtomicBool::new(false),
            handshakes: AtomicU64::new(0),
            packets: AtomicU64::new(0),
            lost: AtomicU64::new(0),
            send_errors: AtomicU64::new(0),
            dropped_frames: AtomicU64::new(0),
            unsupported: AtomicBool::new(false),
            rejected: AtomicU64::new(0),
            mic_packets: AtomicU64::new(0),
            mic_lost: AtomicU64::new(0),
            want_mic: AtomicBool::new(want_mic),
            new_target: Mutex::new(None),
        }
    }

    fn ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64 + 1
    }

    fn within(&self, at: &AtomicU64, d: Duration) -> bool {
        let at = at.load(Ordering::Relaxed);
        at != 0 && self.ms().saturating_sub(at) < d.as_millis() as u64
    }
}

/// The running sender. Dropping it says goodbye to the receiver, stops the
/// send thread and closes the socket; the [`CaptureSink`] may outlive it
/// (its audio then goes nowhere).
pub struct Sender {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    port: u16,
}

impl std::fmt::Debug for Sender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sender").field("port", &self.port).finish_non_exhaustive()
    }
}

impl Sender {
    /// Binds an ephemeral UDP socket (IPv6 and IPv4 where the system has
    /// both) and starts the send thread. The returned sink is handed to
    /// `audio_capture::Capture::start`; `mic` gets the receiver's
    /// microphone while it is asked for.
    pub fn start(config: SenderConfig, mic: Option<Box<dyn MicHandler>>) -> io::Result<(Sender, CaptureSink)> {
        let socket = match config.target {
            // On this PC only: the target's own loopback (not dual-stack)
            SocketAddr::V6(_) if crate::loopback_only() => UdpSocket::bind((Ipv6Addr::LOCALHOST, 0))?,
            _ => crate::receive::bind(0)?,
        };
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let dual = socket.local_addr()?.is_ipv6();
        let shared = Arc::new(Shared::new(config.want_mic));
        let (producer, consumer) = rtrb::RingBuffer::new(RING_FRAMES);
        let long_term = Zeroizing::new(config.pairing.key);
        let mut send = SendLoop {
            socket,
            dual,
            target: config.target,
            me: config.me.id,
            peer: config.pairing.peer_id,
            handshake_key: crypto::handshake_key(&long_term),
            long_term,
            waiting: None,
            next_init: Instant::now(),
            next_tick: Instant::now(),
            session: None,
            shared: shared.clone(),
            ring: consumer,
            packer: Packer { buf: [0; MAX_DATAGRAM], frames: 0, rate: 0, seq: 0 },
            out: [0; MAX_DATAGRAM],
            name: wire::truncate_name(&config.me.name).to_owned(),
            want_mic: config.want_mic,
            next_hello: None,
            mic,
            mic_format: None,
            mic_seq: SeqTrack::default(),
            mic_last: Instant::now(),
            pcm: [0; MAX_FRAMES * 2],
            error_log: None,
        };
        let thread = thread::Builder::new().name("lan-audio-send".into()).spawn(move || send.run())?;
        let sink = CaptureSink {
            ring: producer,
            shared: shared.clone(),
            wake: thread.thread().clone(),
            rate: 0,
            mask: 0,
            mix: Downmix::new(2, 0),
        };
        tracing::info!("PC audio link: sending");
        Ok((Sender { shared, thread: Some(thread), port }, sink))
    }

    pub fn stats(&self) -> SenderStats {
        let s = &self.shared;
        SenderStats {
            answered: s.within(&s.report_at, ANSWERED_FOR),
            connected: s.connected.load(Ordering::Relaxed),
            handshakes: s.handshakes.load(Ordering::Relaxed),
            packets: s.packets.load(Ordering::Relaxed),
            lost: s.lost.load(Ordering::Relaxed),
            send_errors: s.send_errors.load(Ordering::Relaxed),
            dropped_frames: s.dropped_frames.load(Ordering::Relaxed),
            unsupported_format: s.unsupported.load(Ordering::Relaxed),
            rejected: s.rejected.load(Ordering::Relaxed),
            mic_arriving: s.within(&s.mic_at, MIC_QUIET),
            mic_packets: s.mic_packets.load(Ordering::Relaxed),
            mic_lost: s.mic_lost.load(Ordering::Relaxed),
        }
    }

    /// The receiver is now at `target` (found again after its address
    /// changed); a new handshake goes there at once
    pub fn set_target(&self, target: SocketAddr) {
        *self.shared.new_target.lock().unwrap_or_else(|e| e.into_inner()) = Some(target);
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }

    /// Ask for the receiver's microphone, or no longer
    pub fn set_want_mic(&self, want: bool) {
        self.shared.want_mic.store(want, Ordering::Relaxed);
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }

    /// The local UDP port (the receiver's answers come to it)
    pub fn local_port(&self) -> u16 {
        self.port
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// The capture side of a [`Sender`]: converts to s16 stereo (mono on both
/// sides; more channels mixed down by their speakers) and queues for the
/// send thread. Never blocks or allocates; a full queue drops the newest
/// audio and counts it.
#[derive(Debug)]
pub struct CaptureSink {
    ring: rtrb::Producer<Item>,
    shared: Arc<Shared>,
    wake: Thread,
    /// The rate last put in the ring (0: none, or unsupported since)
    rate: u32,
    /// The capture's channel mask (`audio_capture::Capture::channel_mask`)
    mask: u32,
    mix: Downmix,
}

impl CaptureSink {
    /// The speakers of the capture's channels
    /// (`audio_capture::Capture::channel_mask`, 0 = the usual ones of the
    /// count): set before the capture starts, and again for each new
    /// capture
    pub fn set_channel_mask(&mut self, mask: u32) {
        self.mask = mask;
    }

    /// Whether frames of `format` can be queued; puts a rate change in the
    /// ring first
    fn accept(&mut self, format: Format) -> bool {
        if !wire::is_supported_rate(format.sample_rate) || format.channels == 0 {
            self.shared.unsupported.store(true, Ordering::Relaxed);
            self.rate = 0;
            return false;
        }
        self.shared.unsupported.store(false, Ordering::Relaxed);
        if self.rate != format.sample_rate {
            // Not queued: drop this block and try again with the next
            if self.ring.push(Item::Rate(format.sample_rate)).is_err() {
                return false;
            }
            self.rate = format.sample_rate;
        }
        self.mix.follow(format.channels, self.mask);
        true
    }

    fn queue(&mut self, frames: usize, item: impl Fn(usize) -> Item) {
        let fit = frames.min(self.ring.slots());
        if fit < frames {
            self.shared.dropped_frames.fetch_add((frames - fit) as u64, Ordering::Relaxed);
        }
        if fit > 0
            && let Ok(chunk) = self.ring.write_chunk_uninit(fit)
        {
            chunk.fill_from_iter((0..fit).map(item));
            self.wake.unpark();
        }
    }
}

impl Sink for CaptureSink {
    fn audio(&mut self, data: &[u8], frames: usize, format: Format) {
        let frames = frames.min(whole_frames(data, format));
        if !self.accept(format) {
            if wire::is_supported_rate(format.sample_rate) && format.channels != 0 {
                self.shared.dropped_frames.fetch_add(frames as u64, Ordering::Relaxed);
            }
            return;
        }
        let mix = self.mix;
        self.queue(frames, |i| Item::Frame(frame(data, format, i, &mix)));
    }

    /// Sent as zero frames: the receiver keeps following this PC's clock
    fn silence(&mut self, frames: usize, format: Format) {
        if !self.accept(format) {
            return;
        }
        self.queue(frames, |_| Item::Frame([0, 0]));
    }
}

/// The audio packet being filled: its PCM at `buf[HEADER + AUDIO_PREFIX..]`
struct Packer {
    buf: [u8; MAX_DATAGRAM],
    frames: usize,
    /// Rate of the frames in `buf` (0: none received yet)
    rate: u32,
    seq: u32,
}

/// A session the receiver accepted
struct Session {
    id: u32,
    sealer: Sealer,
    opener: Opener,
    /// Its last authentic packet (the accept at first)
    last_heard: Instant,
}

/// The handshake sent last, until it is accepted
#[derive(Clone, Copy)]
struct Waiting {
    nonce: [u8; NONCE_LEN],
    /// Sent again with a cookie already (once per nonce: forged cookies
    /// cannot make it loop)
    cookie_sent: bool,
}

struct SendLoop {
    socket: UdpSocket,
    /// The socket is IPv6 dual-stack: IPv4 targets go as mapped addresses
    dual: bool,
    target: SocketAddr,
    me: PeerId,
    peer: PeerId,
    long_term: Zeroizing<[u8; KEY_LEN]>,
    handshake_key: Zeroizing<[u8; KEY_LEN]>,
    /// The nonce of the handshake sent last, until it is accepted
    waiting: Option<Waiting>,
    next_init: Instant,
    /// The microphone handler's next tick
    next_tick: Instant,
    session: Option<Session>,
    shared: Arc<Shared>,
    ring: rtrb::Consumer<Item>,
    packer: Packer,
    /// Hellos, handshakes and the goodbye
    out: [u8; MAX_DATAGRAM],
    name: String,
    want_mic: bool,
    next_hello: Option<Instant>,
    mic: Option<Box<dyn MicHandler>>,
    /// The microphone's format while it arrives
    mic_format: Option<(u32, u16)>,
    mic_seq: SeqTrack,
    mic_last: Instant,
    pcm: [i16; MAX_FRAMES * 2],
    error_log: Option<Instant>,
}

impl SendLoop {
    fn run(&mut self) {
        while !self.shared.stop.load(Ordering::Acquire) {
            let now = Instant::now();
            self.follow_settings();
            self.read();
            self.handshake(now);
            self.drain();
            self.maybe_hello();
            self.mic_quiet(Instant::now());
            self.shared.connected.store(self.live(Instant::now()), Ordering::Relaxed);
            if now >= self.next_tick {
                self.next_tick = now + MIC_TICK;
                if let Some(h) = self.mic.as_mut() {
                    h.tick();
                }
            }
            thread::park_timeout(if self.want_mic { MIC_WAIT } else { IDLE_WAIT });
        }
        self.bye();
        self.mic_left();
        tracing::info!(packets = self.shared.packets.load(Ordering::Relaxed), "PC audio link: sending stopped");
    }

    /// A new target or microphone wish from the owner
    fn follow_settings(&mut self) {
        let new = self.shared.new_target.try_lock().ok().and_then(|mut t| t.take());
        if let Some(t) = new
            && t != self.target
        {
            self.target = t;
            // Nothing sealed goes to the new address before a handshake
            // there succeeded: the session ends here; ask there at once
            self.session = None;
            self.shared.connected.store(false, Ordering::Relaxed);
            self.mic_left();
            self.next_init = Instant::now();
            self.waiting = None;
        }
        let want = self.shared.want_mic.load(Ordering::Relaxed);
        if want != self.want_mic {
            self.want_mic = want;
            self.next_hello = None;
            if !want {
                self.mic_left();
            }
        }
    }

    fn send_to(&mut self, len: usize, from_packer: bool) {
        let target = match (self.dual, self.target) {
            (true, SocketAddr::V4(v4)) => SocketAddr::from((v4.ip().to_ipv6_mapped(), v4.port())),
            (_, t) => t,
        };
        let buf = if from_packer { &self.packer.buf[..len] } else { &self.out[..len] };
        match self.socket.send_to(buf, target) {
            Ok(_) => {}
            Err(e) => count_send_error(&self.shared, &mut self.error_log, &e),
        }
    }

    /// Something authentic came from the receiver within
    /// [`REHANDSHAKE_AFTER`]: only then do audio, hellos and the goodbye go
    /// out (else a dead or spoofed address would get the stream forever)
    fn live(&self, now: Instant) -> bool {
        self.session.as_ref().is_some_and(|s| now.saturating_duration_since(s.last_heard) < REHANDSHAKE_AFTER)
    }

    /// A handshake when there is no session or the receiver went quiet,
    /// once a second at most
    fn handshake(&mut self, now: Instant) {
        if self.live(now) || now < self.next_init {
            return;
        }
        self.next_init = now + HANDSHAKE_RETRY;
        let mut nonce = [0u8; NONCE_LEN];
        crypto::random(&mut nonce);
        self.waiting = Some(Waiting { nonce, cookie_sent: false });
        self.send_init(&nonce, &[0; COOKIE_LEN]);
    }

    fn send_init(&mut self, nonce: &[u8; NONCE_LEN], cookie: &[u8; COOKIE_LEN]) {
        let o = &mut self.out;
        let at = HEADER + 2 * ID_LEN;
        wire::write_header(o, kind::SESSION_INIT, 0, 0, 0);
        o[HEADER..HEADER + ID_LEN].copy_from_slice(&self.me);
        o[HEADER + ID_LEN..at].copy_from_slice(&self.peer);
        o[at..at + NONCE_LEN].copy_from_slice(nonce);
        o[at + NONCE_LEN..at + NONCE_LEN + COOKIE_LEN].copy_from_slice(cookie);
        let body = SESSION_INIT_LEN - MAC_LEN;
        let m = crypto::mac(&self.handshake_key[..], &[&o[..body]]);
        o[body..SESSION_INIT_LEN].copy_from_slice(&m);
        let n = self.shared.handshakes.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n.is_multiple_of(30) {
            tracing::debug!(handshakes = n, "PC audio link: asking the receiving PC for a session");
        }
        self.send_to(SESSION_INIT_LEN, false);
    }

    /// The receiver's cookie for the handshake waiting: the same init again
    /// with it, once
    fn cookie(&mut self, b: &[u8]) {
        let Some(w) = self.waiting.filter(|w| !w.cookie_sent) else { return };
        let o = HEADER + 2 * ID_LEN;
        if id_at(b, HEADER) != self.me || id_at(b, HEADER + ID_LEN) != self.peer || b[o..o + NONCE_LEN] != w.nonce {
            return;
        }
        let mut cookie = [0u8; COOKIE_LEN];
        cookie.copy_from_slice(&b[o + NONCE_LEN..o + NONCE_LEN + COOKIE_LEN]);
        self.waiting = Some(Waiting { cookie_sent: true, ..w });
        self.send_init(&w.nonce, &cookie);
    }

    /// Takes what the receiver sent: its accept, reports, microphone; never
    /// waits
    fn read(&mut self) {
        let mut buf = [0u8; MAX_DATAGRAM + 1];
        for _ in 0..MAX_READS {
            let len = match self.socket.recv_from(&mut buf) {
                Ok((len, _)) => len,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                // Windows reports an ICMP port unreachable of an earlier send
                // here (ConnectionReset), and a too long datagram as an error:
                // neither stops the loop
                Err(_) => continue,
            };
            let b = &mut buf[..len];
            let Ok(h) = wire::parse_header(b) else { continue };
            match h.kind {
                kind::SESSION_ACCEPT => self.accept(b, h.session),
                kind::SESSION_COOKIE => self.cookie(b),
                kind::REPORT | kind::MIC => {
                    let now = Instant::now();
                    let Some(s) = self.session.as_mut().filter(|s| s.id == h.session) else { continue };
                    match s.opener.open(b, &h) {
                        Ok(_) => s.last_heard = now,
                        Err(OpenError::Replay | OpenError::Auth) => {
                            self.shared.rejected.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                    }
                    let plain = len - HEADER - TAG;
                    if h.kind == kind::REPORT {
                        self.shared.lost.store(wire::u64_at(b, HEADER + 8), Ordering::Relaxed);
                        self.shared.report_at.store(self.shared.ms(), Ordering::Relaxed);
                    } else {
                        let mut copy = [0u8; MIC_PREFIX + MAX_FRAMES * FRAME_BYTES];
                        copy[..plain].copy_from_slice(&b[HEADER..HEADER + plain]);
                        self.mic_packet(&copy[..plain], now);
                    }
                }
                _ => {}
            }
        }
    }

    /// The receiver's answer to the handshake waiting
    fn accept(&mut self, b: &[u8], session: u32) {
        let Some(nonce_s) = self.waiting.map(|w| w.nonce) else { return };
        let body = b.len() - MAC_LEN;
        let o = HEADER + 2 * ID_LEN;
        if id_at(b, HEADER) != self.me
            || id_at(b, HEADER + ID_LEN) != self.peer
            || b[o..o + NONCE_LEN] != nonce_s
            || !crypto::mac_ok(&self.handshake_key[..], &[&b[..body]], &b[body..])
        {
            self.shared.rejected.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let mut nonce_r = [0u8; NONCE_LEN];
        nonce_r.copy_from_slice(&b[o + NONCE_LEN..o + 2 * NONCE_LEN]);
        let (to_receiver, to_sender) =
            crypto::session_keys(&self.long_term, &self.me, &self.peer, &nonce_s, &nonce_r, session);
        let first = self.session.is_none();
        self.session = Some(Session {
            id: session,
            sealer: Sealer::new(&to_receiver, DIR_TO_RECEIVER, session),
            opener: Opener::new(&to_sender, DIR_TO_SENDER),
            last_heard: Instant::now(),
        });
        self.waiting = None;
        self.shared.connected.store(true, Ordering::Relaxed);
        // The receiver takes this PC into a slot with its first packet: a
        // hello now, and the audio seq starts again
        self.next_hello = None;
        self.packer.seq = 0;
        self.mic_left();
        if first {
            tracing::info!("PC audio link: session set up");
        } else {
            tracing::debug!("PC audio link: session set up again");
        }
    }

    /// One microphone packet's plaintext: seq, rate, channels, PCM
    fn mic_packet(&mut self, plain: &[u8], now: Instant) {
        if !self.want_mic {
            return;
        }
        let seq = wire::u32_at(plain, 0);
        let rate = wire::u32_at(plain, 4);
        let channels = u16::from(plain[8]);
        let data = &plain[MIC_PREFIX..];
        if !wire::is_mic_rate(rate)
            || !(1..=2).contains(&channels)
            || !data.len().is_multiple_of(2 * usize::from(channels))
        {
            self.shared.rejected.fetch_add(1, Ordering::Relaxed);
            return;
        }
        // Behind: an old packet, not played
        let Some(lost) = self.mic_seq.take(seq) else { return };
        self.shared.mic_lost.fetch_add(u64::from(lost), Ordering::Relaxed);
        self.mic_last = now;
        self.shared.mic_packets.fetch_add(1, Ordering::Relaxed);
        self.shared.mic_at.store(self.shared.ms(), Ordering::Relaxed);
        let samples = (data.len() / 2).min(self.pcm.len());
        for (out, b) in self.pcm.iter_mut().zip(data.as_chunks::<2>().0) {
            *out = i16::from_le_bytes(*b);
        }
        let Some(handler) = self.mic.as_mut() else { return };
        if self.mic_format != Some((rate, channels)) {
            if self.mic_format.is_some() {
                handler.left();
            }
            self.mic_format = Some((rate, channels));
            handler.joined(rate, channels);
        }
        handler.audio(rate, channels, &self.pcm[..samples]);
    }

    fn mic_quiet(&mut self, now: Instant) {
        if self.mic_format.is_some() && now.saturating_duration_since(self.mic_last) >= MIC_QUIET {
            self.mic_left();
        }
    }

    fn mic_left(&mut self) {
        if self.mic_format.take().is_some()
            && let Some(h) = self.mic.as_mut()
        {
            h.left();
        }
        self.mic_seq.reset();
    }

    /// Cuts what the ring holds into 5 ms packets; a partial packet waits for
    /// the next frames, unless the rate changes. Without a live session the
    /// packets are not sent (their frames are counted as dropped).
    fn drain(&mut self) {
        let available = self.ring.slots();
        let live = self.live(Instant::now());
        let Ok(chunk) = self.ring.read_chunk(available) else { return };
        let Self { packer, socket, dual, target, session, shared, error_log, next_hello, .. } = self;
        let target = match (*dual, *target) {
            (true, SocketAddr::V4(v4)) => SocketAddr::from((v4.ip().to_ipv6_mapped(), v4.port())),
            (_, t) => t,
        };
        let mut send = |p: &mut Packer| {
            let frames = p.frames;
            p.frames = 0;
            // Not while the receiver is silent: dropped and counted
            let Some(s) = session.as_mut().filter(|_| live) else {
                shared.dropped_frames.fetch_add(frames as u64, Ordering::Relaxed);
                return;
            };
            p.buf[HEADER..HEADER + 4].copy_from_slice(&p.seq.to_le_bytes());
            p.buf[HEADER + 4..HEADER + 8].copy_from_slice(&p.rate.to_le_bytes());
            p.seq = p.seq.wrapping_add(1);
            let Some(len) = s.sealer.seal(&mut p.buf, kind::AUDIO, 0, AUDIO_PREFIX + frames * FRAME_BYTES) else {
                return;
            };
            match socket.send_to(&p.buf[..len], target) {
                Ok(_) => {
                    shared.packets.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => count_send_error(shared, error_log, &e),
            }
        };
        for item in chunk {
            match item {
                Item::Rate(rate) => {
                    if packer.frames > 0 {
                        send(packer);
                    }
                    if packer.rate != rate {
                        packer.rate = rate;
                        // The receiver learns the new rate from the next hello at once
                        *next_hello = None;
                    }
                }
                Item::Frame(f) if packer.rate != 0 => {
                    let o = HEADER + AUDIO_PREFIX + packer.frames * FRAME_BYTES;
                    packer.buf[o..o + 2].copy_from_slice(&f[0].to_le_bytes());
                    packer.buf[o + 2..o + 4].copy_from_slice(&f[1].to_le_bytes());
                    packer.frames += 1;
                    // 5 ms: 240 frames at 48 kHz, 220 at 44.1 kHz
                    if packer.frames == wire::frames_per_packet(packer.rate) {
                        send(packer);
                    }
                }
                Item::Frame(_) => {}
            }
        }
    }

    /// A hello once a second while a session runs, the first right after
    /// the handshake
    fn maybe_hello(&mut self) {
        let now = Instant::now();
        if !self.live(now) {
            return;
        }
        if self.next_hello.is_some_and(|t| now < t) {
            return;
        }
        self.next_hello = Some(now + HELLO_EVERY);
        let o = &mut self.out;
        o[HEADER..HEADER + 4].copy_from_slice(&self.packer.rate.to_le_bytes());
        o[HEADER + 4] = if self.want_mic { HELLO_WANTS_MIC } else { 0 };
        wire::write_name(&mut o[HEADER + 5..], &self.name);
        let Some(s) = self.session.as_mut() else { return };
        if let Some(len) = s.sealer.seal(&mut self.out, kind::HELLO, 0, HELLO_PLAIN) {
            self.send_to(len, false);
        }
    }

    /// The receiver frees this PC's slot at once
    fn bye(&mut self) {
        if !self.live(Instant::now()) {
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        if let Some(len) = s.sealer.seal(&mut self.out, kind::BYE, 0, 0) {
            self.send_to(len, false);
        }
    }
}

fn count_send_error(shared: &Shared, last_log: &mut Option<Instant>, e: &io::Error) {
    let count = shared.send_errors.fetch_add(1, Ordering::Relaxed) + 1;
    let now = Instant::now();
    if last_log.is_none_or(|t| now.duration_since(t) >= LOG_EVERY) {
        *last_log = Some(now);
        tracing::warn!(errors = count, kind = ?e.kind(), "PC audio link: send failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use audio_capture::SampleFormat;

    fn sink() -> (CaptureSink, rtrb::Consumer<Item>, Arc<Shared>) {
        let shared = Arc::new(Shared::new(false));
        let (p, c) = rtrb::RingBuffer::new(RING_FRAMES);
        let sink = CaptureSink {
            ring: p,
            shared: shared.clone(),
            wake: thread::current(),
            rate: 0,
            mask: 0,
            mix: Downmix::new(2, 0),
        };
        (sink, c, shared)
    }

    fn drain(c: &mut rtrb::Consumer<Item>) -> Vec<Item> {
        std::iter::from_fn(|| c.pop().ok()).collect()
    }

    const S16: Format = Format { sample_rate: 48_000, channels: 2, sample_format: SampleFormat::I16 };

    #[test]
    fn rate_goes_first_and_on_change() {
        let (mut s, mut c, _) = sink();
        s.audio(&[1, 0, 2, 0], 1, S16);
        s.silence(1, S16);
        s.audio(&[3, 0, 4, 0], 1, Format { sample_rate: 44_100, ..S16 });
        assert_eq!(
            drain(&mut c),
            vec![Item::Rate(48_000), Item::Frame([1, 2]), Item::Frame([0, 0]), Item::Rate(44_100), Item::Frame([3, 4])]
        );
    }

    #[test]
    fn surround_capture_is_mixed_down_by_its_mask() {
        let (mut s, mut c, _) = sink();
        s.set_channel_mask(0x60F);
        let six = Format { channels: 6, ..S16 };
        // FL FR FC LFE SL SR: only the side left
        let data: Vec<u8> = [0i16, 0, 0, 0, 10_000, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        s.audio(&data, 1, six);
        let got = drain(&mut c);
        let Item::Frame([l, r]) = got[1] else { panic!("{got:?}") };
        assert!((i32::from(l) - 7071).abs() <= 1 && r == 0, "{l} {r}");
    }

    #[test]
    fn unsupported_rate_sends_nothing() {
        let (mut s, mut c, shared) = sink();
        s.audio(&[1, 0, 2, 0], 1, Format { sample_rate: 96_000, ..S16 });
        s.silence(10, Format { sample_rate: 96_000, ..S16 });
        assert!(shared.unsupported.load(Ordering::Relaxed));
        assert!(drain(&mut c).is_empty());
        s.audio(&[1, 0, 2, 0], 1, S16);
        assert!(!shared.unsupported.load(Ordering::Relaxed));
        assert_eq!(drain(&mut c), vec![Item::Rate(48_000), Item::Frame([1, 2])]);
    }

    #[test]
    fn full_ring_counts_drops() {
        let (mut s, mut c, shared) = sink();
        s.silence(RING_FRAMES + 100, S16);
        // One slot went to the rate
        assert_eq!(shared.dropped_frames.load(Ordering::Relaxed), 101);
        assert_eq!(drain(&mut c).len(), RING_FRAMES);
    }
}
