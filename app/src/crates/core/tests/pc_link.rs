//! PC audio link end to end in one process, without audio devices or
//! Bluetooth: the test tone through a lan-audio sender over 127.0.0.1 to the
//! receive side, which hands the first sender's audio to a stream's source
//! (`Source::PcLink`) since one reads it. Two links pair through their
//! settings folders as two PCs would (the code, the keys kept on disk),
//! forget each other, find each other on the network, and the receiving
//! PC's headset microphone goes back to the sending PC while it asks.
//!
//! The stream's source is one for the whole process: the tests take turns.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audio_capture::{Capture, CaptureOptions, Format, Running, SampleFormat, Sink, Source};
use bluecaster_core::ServiceEvent;
use bluecaster_core::pc_link::{Config, FileOwner, Owner, PairFailure, PcLink, SendSource};
use bluecaster_core::settings::Settings;

/// One test at a time: the stream's source (`Origin::PcLink`) is global
static TURN: Mutex<()> = Mutex::new(());

/// Also keeps every link on loopback: the PCs are this PC, and a test
/// build that listens on the network gets a firewall prompt
fn turn() -> std::sync::MutexGuard<'static, ()> {
    lan_audio::set_loopback_only();
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Left channel samples of what the stream's source delivers, and whether
/// each 10 ms block was audio
#[derive(Default)]
struct Got {
    left: Vec<f32>,
    blocks: Vec<bool>,
}

struct TestSink(Arc<Mutex<Got>>);

impl Sink for TestSink {
    fn audio(&mut self, data: &[u8], frames: usize, format: Format) {
        assert_eq!(format.sample_format, SampleFormat::F32);
        let mut g = self.0.lock().unwrap();
        let ch = usize::from(format.channels);
        for f in data.as_chunks::<4>().0.chunks(ch).take(frames) {
            g.left.push(f32::from_le_bytes(f[0]));
        }
        g.blocks.push(true);
    }

    fn silence(&mut self, frames: usize, _format: Format) {
        let mut g = self.0.lock().unwrap();
        g.left.extend(std::iter::repeat_n(0.0, frames));
        g.blocks.push(false);
    }
}

/// Goertzel power of `hz` in `xs`, relative to the signal's power
fn tone_share(xs: &[f32], rate: f64, hz: f64) -> f64 {
    let w = std::f64::consts::TAU * hz / rate;
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &x in xs {
        let s = f64::from(x) + 2.0 * w.cos() * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    let bin = s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2;
    let total: f64 = xs.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
    // A pure tone's bin is N²/4 · A², its power N · A²/2
    bin * 2.0 / (xs.len() as f64 * total.max(1e-12))
}

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

/// The stream's source: what the receive side hands on (so nothing plays
/// on this PC's outputs)
fn stream() -> (Running, Arc<Mutex<Got>>) {
    let got = Arc::new(Mutex::new(Got::default()));
    let options = CaptureOptions { preferred_rate: Some(48_000), ..CaptureOptions::default() };
    let running = Capture::open(&Source::PcLink, &options).unwrap().start(Box::new(TestSink(got.clone()))).unwrap();
    (running, got)
}

/// Waits for audio in the stream, then checks 1 s of it is the test tone
fn assert_tone_arrives(got: &Mutex<Got>) {
    let until = Instant::now() + Duration::from_secs(5);
    let start = loop {
        if let Some(i) = got.lock().unwrap().blocks.iter().position(|&b| b) {
            break i;
        }
        assert!(Instant::now() < until, "no audio arrived");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(wait_for(Duration::from_secs(5), || got.lock().unwrap().blocks.len() >= start + 110));
    // A copy, so a failed check does not poison the lock the stream writes to
    let (blocks, left) = {
        let g = got.lock().unwrap();
        (g.blocks.clone(), g.left.clone())
    };
    let blocks = &blocks[start + 10..start + 110];
    assert_eq!(blocks.iter().filter(|&&b| !b).count(), 0, "silent blocks after the start");
    let left = &left[(start + 10) * 480..(start + 110) * 480];
    let share = tone_share(left, 48_000.0, audio_capture::TEST_TONE_LEFT_HZ);
    assert!(share > 0.9, "1 kHz holds {share} of the power");
}

#[test]
fn the_test_tone_arrives_in_the_stream() {
    let _turn = turn();
    let (tx, _rx) = mpsc::channel();
    let link = PcLink::default();
    // Paired by the command line's test pairing
    let key = [0x5A; 32];
    let (me, pairings) = bluecaster_core::pc_link::test_receive(key);
    link.force(Config::Receive { port: 0, me, pairings }, &tx);
    let until = Instant::now() + Duration::from_secs(5);
    let port = loop {
        if let Some(p) = link.local_port() {
            break p;
        }
        assert!(Instant::now() < until, "the receive side did not bind");
        std::thread::sleep(Duration::from_millis(10));
    };

    // The stream's source first: the link's audio goes to it, not to an output
    let got = Arc::new(Mutex::new(Got::default()));
    let options = CaptureOptions { preferred_rate: Some(48_000), ..CaptureOptions::default() };
    let stream = Capture::open(&Source::PcLink, &options).unwrap().start(Box::new(TestSink(got.clone()))).unwrap();

    // The sending PC: the test tone into a lan-audio sender
    let target = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let (mut me, pairing) = bluecaster_core::pc_link::test_send(key);
    me.name = "Test PC".into();
    let config = lan_audio::SenderConfig { target, me, pairing, want_mic: false };
    let (sender, sink) = lan_audio::Sender::start(config, None).unwrap();
    let tone = Capture::open(&Source::TestTone, &options).unwrap().start(Box::new(sink)).unwrap();

    // Primed within a second, then 2 s of audio
    let until = Instant::now() + Duration::from_secs(3);
    let start = loop {
        if let Some(i) = got.lock().unwrap().blocks.iter().position(|&b| b) {
            break i;
        }
        assert!(Instant::now() < until, "no audio arrived");
        std::thread::sleep(Duration::from_millis(20));
    };
    std::thread::sleep(Duration::from_millis(2300));
    let state = link.status().expect("the link runs");
    drop(tone);
    drop(stream);
    let stats = sender.stats();
    drop(sender);

    let g = got.lock().unwrap();
    // 2 s after priming (10 ms blocks of 480 frames): every block audio
    let blocks = &g.blocks[start..start + 200];
    let gaps = blocks.iter().filter(|&&b| !b).count();
    assert_eq!(gaps, 0, "silent blocks after the start");
    let left = &g.left[start * 480..(start + 200) * 480];
    let share = tone_share(left, 48_000.0, audio_capture::TEST_TONE_LEFT_HZ);
    assert!(share > 0.9, "1 kHz holds {share} of the power");
    let peak = left.iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!((f64::from(peak) - audio_capture::TEST_TONE_AMPLITUDE).abs() < 0.05, "peak {peak}");

    assert!(state.direct, "{state:?}");
    assert_eq!(state.peers.len(), 1, "{state:?}");
    assert!(state.peers[0].playing);
    assert_eq!(state.peers[0].name, "Test PC");
    assert!(stats.packets > 400 && stats.send_errors == 0, "{stats:?}");
    link.stop();
    assert!(link.status().is_none());
}

/// One PC: a link with its own settings folder (a FileOwner), run as the
/// settings there say; the send role sends the test tone
struct Pc {
    link: Arc<PcLink>,
    owner: Arc<dyn Owner>,
    dir: PathBuf,
    _events: mpsc::Receiver<ServiceEvent>,
}

fn tone(c: Config) -> Config {
    match c {
        // The test harness alone writes a WAV file (as the command line's
        // test switch does; the settings never)
        Config::Send { host, port, me, pairing, mut mic, .. } => {
            mic.file = mic.output.to_ascii_lowercase().ends_with(".wav");
            Config::Send { host, port, source: SendSource::TestTone, me, pairing, mic }
        }
        other => other,
    }
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bluecaster-pc-link-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A UDP port free right now
fn free_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Settings of a PC with the link in developer mode
fn write_settings(dir: &Path, role: &str, host: &str, port: u16) {
    let mut s = Settings { debug_mode: true, ..Settings::default() };
    s.dev_features.pc_link = true;
    s.pc_link.role = role.into();
    s.pc_link.host = host.into();
    s.pc_link.port = port;
    s.save(dir).unwrap();
}

impl Pc {
    /// The link of `dir` as its settings say (keys read from disk)
    fn open(dir: &Path) -> Pc {
        Pc::open_gated(dir, None)
    }

    /// The same, its settings' changes held at `gate` while it is closed
    fn open_gated(dir: &Path, gate: Option<Arc<Gate>>) -> Pc {
        let link = Arc::new(PcLink::default());
        let (tx, rx) = mpsc::channel();
        let weak = Arc::downgrade(&link);
        let after_tx = tx.clone();
        let file = FileOwner::new(dir, move |s| {
            if let Some(l) = weak.upgrade() {
                l.apply(l.config(s).map(tone), &after_tx);
            }
        });
        let owner: Arc<dyn Owner> = match gate {
            Some(gate) => Arc::new(Gated { file, gate }),
            None => Arc::new(file),
        };
        link.set_store(dir, owner.clone());
        link.apply(link.config(&Settings::load(dir)).map(tone), &tx);
        Pc { link, owner, dir: dir.to_path_buf(), _events: rx }
    }

    fn id(&self) -> String {
        lan_audio::id_to_hex(&self.link.identity().unwrap().id)
    }

    fn state(&self) -> ipc::PcLinkState {
        self.link.status().expect("the link runs")
    }

    fn bound(&self) -> bool {
        wait_for(Duration::from_secs(5), || self.link.local_port().is_some())
    }

    fn settings(&self) -> Settings {
        Settings::load(&self.dir)
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.link.stop();
    }
}

/// A receiving PC and a sending PC that sends to it at `host` (both on a
/// free port), each with its own folder
fn two_pcs(name: &str, host: &str) -> (Pc, Pc, u16) {
    let (a_dir, b_dir) = (folder(&format!("{name}-receive")), folder(&format!("{name}-send")));
    let port = free_port();
    write_settings(&a_dir, "receive", "", port);
    let a = Pc::open(&a_dir);
    assert!(a.bound());
    write_settings(&b_dir, "send", host, port);
    (a, Pc::open(&b_dir), port)
}

fn clean(pcs: (Pc, Pc)) {
    let dirs = [pcs.0.dir.clone(), pcs.1.dir.clone()];
    drop(pcs);
    for d in dirs {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Pairs the sending PC `b` with the receiving PC `a` (at 127.0.0.1)
fn pair(a: &Pc, b: &Pc, port: u16) {
    let code = a.link.pairing_open().unwrap();
    b.link.pair(&a.id(), &code.code, Some("127.0.0.1"), port).unwrap();
    assert!(wait_for(Duration::from_secs(3), || a.settings().pc_link.paired.iter().any(|p| p.id == b.id())));
}

#[test]
fn two_pcs_pair_send_and_forget() {
    let _turn = turn();
    let (a, b, port) = two_pcs("pair", "127.0.0.1");
    let host = Some("127.0.0.1");
    assert!(wait_for(Duration::from_secs(2), || b.state().error.is_some_and(|e| e.key == "error.pc_link_not_paired")));
    let (_stream, got) = stream();

    // The receiving PC opens pairing; a wrong code is counted there
    let code = a.link.pairing_open().unwrap();
    assert_eq!((code.code.len(), code.failures), (6, 0));
    assert!(wait_for(Duration::from_secs(2), || a.state().pairing.is_some_and(|p| p.failures == 0)));
    let wrong = if code.code == "000000" { "111111" } else { "000000" };
    assert_eq!(b.link.pair(&a.id(), wrong, host, port), Err(PairFailure::Pair(lan_audio::PairError::WrongCode)));
    assert!(wait_for(Duration::from_secs(2), || a.state().pairing.is_some_and(|p| p.failures == 1)));
    let progress = b.state().pair_progress.unwrap();
    assert_eq!(
        (progress.status.as_str(), progress.error.unwrap().key.as_str()),
        ("failed", "error.pc_link_wrong_code")
    );

    // The right code: both PCs keep the other, the sending PC sends to it
    let paired = b.link.pair(&a.id(), &code.code, host, port).unwrap();
    assert_eq!(paired.id, a.id());
    assert_eq!(b.settings().pc_link.send_to, a.id());
    assert_eq!(b.settings().pc_link.paired, std::slice::from_ref(&paired));
    assert!(wait_for(Duration::from_secs(3), || a.settings().pc_link.paired.iter().any(|p| p.id == b.id())));
    assert!(wait_for(Duration::from_secs(2), || a.state().pairing.is_none()), "closed after the pairing");
    assert_eq!(a.state().pair_progress.map(|p| p.status), Some("paired".into()));
    assert_eq!(b.state().pair_progress.map(|p| p.status), Some("paired".into()));
    // No key anywhere but in the encrypted key files
    for dir in [&a.dir, &b.dir] {
        let settings = std::fs::read_to_string(bluecaster_core::paths::settings_file(dir)).unwrap();
        assert!(!settings.contains("\"key\""), "{settings}");
        let keys = std::fs::read(bluecaster_core::paths::pc_link_keys_file(dir)).unwrap();
        assert!(win_sys::dpapi::is_encrypted(&keys));
    }
    assert!(wait_for(Duration::from_secs(5), || b.state().connected), "{:?}", b.state());
    assert_tone_arrives(&got);
    assert_eq!(b.state().target_address, "127.0.0.1");
    let peers = a.state().peers;
    assert_eq!((peers.len(), peers[0].id.as_str()), (1, b.id().as_str()));

    // Both PCs again from their folders: the keys read back from disk, and
    // a listed PC without a key dropped from the settings
    let (a_dir, b_dir) = (a.dir.clone(), b.dir.clone());
    drop((a, b));
    let mut s = Settings::load(&a_dir);
    s.pc_link.paired.push(ipc::PcLinkPaired { id: "ab".repeat(16), name: "Gone".into() });
    s.save(&a_dir).unwrap();
    let a = Pc::open(&a_dir);
    assert!(a.bound());
    assert_eq!(a.settings().pc_link.paired.len(), 1, "the PC without a key is dropped");
    let b = Pc::open(&b_dir);
    *got.lock().unwrap() = Got::default();
    assert!(wait_for(Duration::from_secs(5), || b.state().connected), "{:?}", b.state());
    assert_tone_arrives(&got);

    // The sending PC forgets: it stops at once, nothing chosen to send to
    b.link.forget(&a.id());
    assert!(b.settings().pc_link.paired.is_empty() && b.settings().pc_link.send_to.is_empty());
    assert!(wait_for(Duration::from_secs(2), || b.state().error.is_some_and(|e| e.key == "error.pc_link_not_paired")));
    assert!(wait_for(Duration::from_secs(3), || a.state().peers.is_empty()), "{:?}", a.state());

    // Paired again; then the receiving PC forgets: the session ends there
    pair(&a, &b, port);
    assert!(wait_for(Duration::from_secs(5), || b.state().connected), "{:?}", b.state());
    assert!(wait_for(Duration::from_secs(3), || !a.state().peers.is_empty()));
    a.link.forget(&b.id());
    assert!(a.settings().pc_link.paired.is_empty());
    assert!(wait_for(Duration::from_secs(2), || a.state().peers.is_empty()), "{:?}", a.state());
    assert!(wait_for(Duration::from_secs(6), || !b.state().connected), "{:?}", b.state());
    // The receiving PC answers discovery but no longer takes this PC
    assert!(
        wait_for(Duration::from_secs(15), || b.state().error.is_some_and(|e| e.key == "error.pc_link_not_accepted")),
        "{:?}",
        b.state()
    );
    clean((a, b));
}

#[test]
fn a_scan_and_the_send_role_find_the_receiving_pc_by_its_id() {
    let _turn = turn();
    let (a, b, port) = two_pcs("find", "127.0.0.1");
    let (_stream, got) = stream();
    // A scan with the typed address: the receiving PC, not paired yet
    let found = b.link.scan(port, Some("127.0.0.1"));
    let it = found.iter().find(|f| f.id == a.id()).expect("found");
    assert!(!it.paired && !it.pairing_open, "{it:?}");
    assert_eq!(b.state().found, found);
    pair(&a, &b, port);
    assert!(b.state().found.iter().any(|f| f.id == a.id() && f.paired));
    // No address: found on the network by its id
    b.owner.update(&mut |s| s.host.clear());
    assert!(wait_for(Duration::from_secs(12), || b.state().connected), "{:?}", b.state());
    assert!(!b.state().target_address.is_empty());
    // Its audio arrives (how well is the_test_tone_arrives_in_the_stream's check)
    let arrived = wait_for(Duration::from_secs(5), || got.lock().unwrap().blocks.iter().any(|&b| b));
    assert!(arrived, "no audio arrived");
    clean((a, b));
}

/// The 16-bit samples of a WAV file written so far (after its "data")
fn wav_samples(path: &Path) -> Vec<i16> {
    let Ok(bytes) = std::fs::read(path) else { return Vec::new() };
    let Some(at) = bytes.windows(4).position(|w| w == b"data") else { return Vec::new() };
    bytes[at + 8..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect()
}

#[test]
fn the_headset_microphone_goes_to_the_sending_pc_only_while_it_asks() {
    let _turn = turn();
    let (a, b, port) = two_pcs("mic", "127.0.0.1");
    let (_stream, _got) = stream();
    pair(&a, &b, port);
    assert!(wait_for(Duration::from_secs(5), || b.state().connected), "{:?}", b.state());
    let mic = a.link.remote_mic();
    let wav = b.dir.join("mic.wav");
    // The headset microphone: a 16 kHz mono ramp in 10 ms blocks
    let mut n: i16 = 0;
    let mut speak = |ms: u64| {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            let block: Vec<i16> = (0..160).map(|i| n.wrapping_add(i)).collect();
            n = n.wrapping_add(160);
            mic.push(16_000, 1, &block);
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // Not asked for: nothing goes out
    speak(1500);
    assert!(!a.link.remote_mic().wanted());
    assert_eq!(b.state().mic_packets, 0);
    // Asked for (the setting on, a file as its output): it arrives
    b.owner.update(&mut |s| {
        s.mic = true;
        s.mic_output = wav.to_string_lossy().into_owned();
    });
    assert!(wait_for(Duration::from_secs(4), || a.link.remote_mic().wanted()), "the receiving PC sees no wish");
    speak(1500);
    let state = b.state();
    assert!(state.mic_arriving && state.mic_packets >= 100, "{state:?}");
    assert_eq!((state.mic_lost, &state.mic_error), (0, &None), "{state:?}");
    assert!(a.state().peers.iter().any(|p| p.mic), "{:?}", a.state());
    // No longer asked for: the microphone stops
    b.owner.update(&mut |s| s.mic = false);
    assert!(wait_for(Duration::from_secs(4), || !a.link.remote_mic().wanted()));
    let packets = b.state().mic_packets;
    speak(1000);
    assert_eq!(b.state().mic_packets, packets);
    // What arrived went into the file: one ramp, in order
    b.link.stop();
    let s = wav_samples(&wav);
    assert!(s.len() >= 16_000, "{} samples", s.len());
    let steps = s.windows(2).filter(|w| w[1] == w[0].wrapping_add(1)).count();
    assert!(steps * 100 >= (s.len() - 1) * 98, "{steps} of {} steps follow the ramp", s.len() - 1);
    clean((a, b));
}

/// Holds the settings' changes while closed: a change that is slow to land
#[derive(Default)]
struct Gate {
    closed: Mutex<bool>,
    opened: std::sync::Condvar,
    /// A change waits at it
    waiting: std::sync::atomic::AtomicBool,
}

impl Gate {
    fn set(&self, closed: bool) {
        *self.closed.lock().unwrap() = closed;
        self.opened.notify_all();
    }
}

struct Gated {
    file: FileOwner,
    gate: Arc<Gate>,
}

impl Owner for Gated {
    fn link_settings(&self) -> ipc::PcLinkSettings {
        self.file.link_settings()
    }

    fn update(&self, change: &mut dyn FnMut(&mut ipc::PcLinkSettings)) {
        let mut closed = self.gate.closed.lock().unwrap();
        while *closed {
            self.gate.waiting.store(true, std::sync::atomic::Ordering::SeqCst);
            closed = self.gate.opened.wait(closed).unwrap();
        }
        drop(closed);
        self.file.update(change);
    }
}

#[test]
fn the_pairing_code_is_never_in_the_state() {
    let _turn = turn();
    let (a, b, _port) = two_pcs("code", "127.0.0.1");
    let code = a.link.pairing_open().unwrap();
    assert!(wait_for(Duration::from_secs(2), || a.state().pairing.is_some()));
    let state = a.state();
    let open = state.pairing.clone().unwrap();
    assert!(open.seconds_left > 100 && open.failures == 0, "{open:?}");
    let json = serde_json::to_string(&state).unwrap();
    assert!(!json.contains(&code.code), "{json}");
    assert!(!format!("{state:?}").contains(&code.code));
    // As the snapshot and the event carry it
    let snapshot = serde_json::to_string(&ipc::Event::PcLink(Some(state))).unwrap();
    assert!(!snapshot.contains(&code.code) && snapshot.contains("seconds_left"), "{snapshot}");
    clean((a, b));
}

#[test]
fn a_pairing_whose_key_cannot_be_kept_is_not_accepted() {
    let _turn = turn();
    // The receiving PC cannot write its key: its pairing folder is a file
    let (a_dir, b_dir) = (folder("nostore-receive"), folder("nostore-send"));
    std::fs::write(a_dir.join("pairing"), b"not a folder").unwrap();
    let port = free_port();
    write_settings(&a_dir, "receive", "", port);
    let a = Pc::open(&a_dir);
    assert!(a.bound());
    write_settings(&b_dir, "send", "127.0.0.1", port);
    let b = Pc::open(&b_dir);
    let (_stream, _got) = stream();
    let code = a.link.pairing_open().unwrap();
    // The sending PC paired (its side kept), the receiving PC could not
    let a_id = lan_audio::id_to_hex(&a.link.identity().unwrap().id);
    b.link.pair(&a_id, &code.code, Some("127.0.0.1"), port).unwrap();
    assert!(
        wait_for(Duration::from_secs(3), || a.state().pair_progress.is_some_and(|p| p.status == "failed")),
        "{:?}",
        a.state().pair_progress
    );
    assert!(a.settings().pc_link.paired.is_empty());
    // Not accepted: the sender's session never comes up
    std::thread::sleep(Duration::from_secs(4));
    assert!(!b.state().connected && a.state().peers.is_empty(), "{:?} / {:?}", b.state(), a.state());
    clean((a, b));
}

#[test]
fn forgetting_a_pc_whose_listing_is_still_on_its_way_ends_it() {
    let _turn = turn();
    let (a_dir, b_dir) = (folder("race-receive"), folder("race-send"));
    let port = free_port();
    write_settings(&a_dir, "receive", "", port);
    let gate = Arc::new(Gate::default());
    let a = Pc::open_gated(&a_dir, Some(gate.clone()));
    assert!(a.bound());
    write_settings(&b_dir, "send", "127.0.0.1", port);
    let b = Pc::open(&b_dir);
    let (_stream, _got) = stream();
    // The receiving PC's listing of the new PC waits at the gate
    gate.set(true);
    let code = a.link.pairing_open().unwrap();
    b.link.pair(&a.id(), &code.code, Some("127.0.0.1"), port).unwrap();
    assert!(wait_for(Duration::from_secs(3), || gate.waiting.load(std::sync::atomic::Ordering::SeqCst)));
    // Accepted already (pairing takes it at once), listed not yet
    assert!(wait_for(Duration::from_secs(5), || b.state().connected), "{:?}", b.state());
    assert!(a.settings().pc_link.paired.is_empty());
    a.link.forget(&b.id());
    assert!(wait_for(Duration::from_secs(2), || a.state().peers.is_empty()), "{:?}", a.state());
    // The listing lands after the forget: not listed, no key
    gate.set(false);
    std::thread::sleep(Duration::from_millis(500));
    assert!(a.settings().pc_link.paired.is_empty(), "{:?}", a.settings().pc_link.paired);
    let keys = bluecaster_core::pc_link_keys::KeyStore::load(&bluecaster_core::paths::pc_link_keys_file(&a.dir));
    assert!(!keys.ids().iter().any(|id| lan_audio::id_to_hex(id) == b.id()), "the key is gone");
    assert!(wait_for(Duration::from_secs(6), || !b.state().connected), "{:?}", b.state());
    clean((a, b));
}
