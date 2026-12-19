//! The Auracast assistant on an adapter of its own (developer mode): the
//! broadcast goes on the core's adapter, the receivers are connected and
//! told to play it through another one. An adapter that cannot reach a
//! receiver over LE (an ASUS BT600 never got an Audeze Maxwell to answer its
//! connection requests, an Intel AX211 did) or that should keep the air
//! free for the BIGs leaves that to the second adapter.
//!
//! BTstack runs one controller per process, so the second adapter gets a
//! process of its own, as the A2DP sink tool's does ([`crate::sink_child`]):
//! `bluecaster-core.exe --assist-host`, started by the core with a
//! broadcast's assistants and ended with them. It runs the same assistants
//! ([`crate::auracast_assist`]) on its own stack; what they need of the
//! broadcast (its BIGs' names, SIDs, Broadcast_IDs, BIS and the advertising
//! address) comes from the core, which runs it.
//!
//! The two talk over the child's standard handles, a JSON message a line:
//! - stdin: [`ToChild`]: the jobs, the broadcast as it is (again every
//!   [`FEED_EVERY`]), the app's asks for a receiver, stop; its end (the core
//!   exited or crashed) stops the child too;
//! - stdout: [`FromChild`]: ready (or why the adapter did not open), the
//!   receivers as they are, the assistants' steps;
//! - stderr: the child's log lines, which the core writes into its own log.
//!
//! The child's LE bonds are the core's, in each adapter's own file
//! (`le_audio_bonds_<address>.tlv`): a receiver paired with the adapter
//! while the core ran on it is known to the child, and the other way round.
//! The two never have the same adapter's file open: the core runs on the
//! broadcast's adapter while the child runs, and goes back only once it
//! ended. The child's other data (GATT cache, classic keys) is its own
//! (`<config>\assist-adapter\`).

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

use bt_host::{BtHost, HostConfig, TransportConfig};
use le_audio::broadcast::BroadcastGroup;
use serde::{Deserialize, Serialize};

use crate::auracast_assist::{self as assist, Ask, Assistants, BroadcastSide, Job, Out, Receiver};
use crate::messages::Msg;
use crate::sink_child::ChildTransport;
use crate::surround_rear::{RearRun, RearState, WireConfig, WireRear, WireSound};

/// The child's first argument
pub const CHILD_ARG: &str = "--assist-host";
/// The child's stack is up: a firmware download comes first
const READY_WAIT: Duration = Duration::from_secs(45);
/// The core tells the child the broadcast this often
const FEED_EVERY: Duration = Duration::from_millis(500);
/// Without word of the broadcast this long (the core is gone or stuck),
/// the child takes it as stopped
const FEED_LOST: Duration = Duration::from_secs(5);
/// The child reports its receivers this often when they changed
const REPORT_EVERY: Duration = Duration::from_millis(300);
/// How long the jobs may take to come once the child is ready
const START_WAIT: Duration = Duration::from_secs(30);
/// After stop: the child takes the sources off the receivers and ends,
/// or is ended past this (the core's stop waits a little longer, so that
/// the adapter is free when Bluetooth goes back to it)
pub const EXIT_WAIT: Duration = Duration::from_secs(10);
/// No console window for the child (the core has none)
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The error for an adapter that did not open
const UNAVAILABLE: &str = "error.sink_adapter_unavailable";

/// The adapter (instance ID) of the child running now
static OWN_ADAPTER: Mutex<Option<String>> = Mutex::new(None);

/// The USB adapter the assistants' process has open or is about to
pub fn own_adapter() -> Option<String> {
    OWN_ADAPTER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The children started, ended or not (dropped once they are)
static CHILDREN: Mutex<Vec<Weak<Inner>>> = Mutex::new(Vec::new());

/// Another child than `me` has the adapter `id` open or is about to: a
/// broadcast's before, still taking its sources off
fn other_child_on(id: &str, me: &Arc<Inner>) -> bool {
    let mut list = CHILDREN.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|w| w.strong_count() > 0);
    list.iter().filter_map(Weak::upgrade).any(|c| {
        !Arc::ptr_eq(&c, me)
            && !c.ended.load(Ordering::Acquire)
            && c.adapter.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(id))
    })
}

/// The child's folder for its own data (GATT cache, classic keys)
pub fn assist_dir(config: &Path) -> PathBuf {
    config.join("assist-adapter")
}

/// What the core starts the child with
#[derive(Debug, Clone)]
pub struct ChildSpec {
    pub transport: ChildTransport,
    /// The core's data folder: the child keeps its own data in
    /// [`assist_dir`] and reads the firmware folder
    pub config_dir: PathBuf,
}

/// The core's messages to the child
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ToChild {
    Start {
        jobs: Vec<Job>,
        broadcast: WireBroadcast,
        /// 5.1 on two adapters: the rear to broadcast here, whose
        /// receivers `jobs` are
        #[serde(default)]
        rear: Option<WireRear>,
    },
    Broadcast(WireBroadcast),
    Ask(Ask),
    Stop,
}

/// The child's messages to the core
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FromChild {
    /// The stack is up (error None), or the message key of why not
    Ready {
        error: Option<String>,
        #[serde(default)]
        args: Vec<String>,
    },
    Receivers(Vec<Receiver>),
    Out(String),
    /// The rear broadcasts (error None), or why not (any more)
    Rear {
        error: Option<String>,
    },
    /// A receiver's Media Control Point opcode (or Play / Pause for one
    /// that left its BIS or came back): the core's player carries it out
    Player {
        from: [u8; 6],
        op: u8,
    },
    /// A receiver's volume buttons: the broadcast's volume moves by this
    /// (0..=127 scale)
    Volume {
        delta: i16,
    },
}

/// What the child asked of the core's player and volume
enum ForCore {
    Player([u8; 6], u8),
    Volume(i16),
}

/// The broadcast as the core runs it
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct WireBroadcast {
    groups: Vec<WireGroup>,
    /// The broadcasting adapter's public address
    public: [u8; 6],
    /// How long ago its BIGs were last set up
    set_up_ms_ago: Option<u64>,
    /// With a rear here: the core's mixer and volume
    #[serde(default)]
    sound: Option<WireSound>,
    /// With a rear here: its configuration asked for since it started
    #[serde(default)]
    rear_config: Option<WireConfig>,
    /// The receivers not let to control the player
    #[serde(default)]
    silenced: Option<Vec<[u8; 6]>>,
    /// Receivers let to control the player move the broadcast's volume
    #[serde(default)]
    sync_volume: bool,
}

/// [`BroadcastGroup`] on the pipe
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct WireGroup {
    big_handle: u8,
    sid: u8,
    name: String,
    broadcast_id: u32,
    bis_start: usize,
    bis_end: usize,
    subgroup_size: usize,
    lead: usize,
}

impl WireGroup {
    fn new(g: &BroadcastGroup) -> WireGroup {
        WireGroup {
            big_handle: g.big_handle,
            sid: g.sid,
            name: g.name.clone(),
            broadcast_id: g.broadcast_id,
            bis_start: g.bis.start,
            bis_end: g.bis.end,
            subgroup_size: g.subgroup_size,
            lead: g.lead,
        }
    }

    fn group(&self) -> BroadcastGroup {
        BroadcastGroup {
            big_handle: self.big_handle,
            sid: self.sid,
            name: self.name.clone(),
            broadcast_id: self.broadcast_id,
            bis: self.bis_start..self.bis_end.max(self.bis_start),
            subgroup_size: self.subgroup_size,
            lead: self.lead,
        }
    }
}

/// The broadcast running on `host` now
fn broadcast_of(host: Option<&BtHost>) -> WireBroadcast {
    let Some(h) = host else { return WireBroadcast::default() };
    WireBroadcast {
        groups: h.le_broadcast_groups().iter().map(WireGroup::new).collect(),
        public: h.local_address().and_then(|a| bt_host::parse_addr(&a)).unwrap_or([0; 6]),
        set_up_ms_ago: bt_host::big_disturbed_ago().map(|d| d.as_millis().min(u64::MAX as u128) as u64),
        sound: None,
        rear_config: None,
        silenced: Some(bt_host::silenced_receivers()),
        sync_volume: crate::auracast_assist::sync_master_volume(),
    }
}

/// Where the child's receivers are shown
#[derive(Debug, Clone, Copy)]
enum Report {
    /// As the broadcast's (its assistants all run there)
    Whole(u64),
    /// Beside the core's own (5.1: the rear's), of the core's run
    Apart(u64),
}

impl Report {
    fn show(self, list: Vec<Receiver>) {
        match self {
            Report::Whole(run) => assist::show_receivers(run, list),
            Report::Apart(run) => assist::show_apart(run, list),
        }
    }

    /// Every receiver failed with `why`
    fn fail(self, why: &str) {
        let list = match self {
            Report::Whole(_) => assist::receivers(),
            Report::Apart(run) => assist::apart_receivers(run),
        };
        self.show(
            list.into_iter().map(|r| Receiver { phase: assist::Phase::Failed, detail: why.into(), ..r }).collect(),
        );
    }
}

fn line_of<T: Serialize>(msg: &T) -> Vec<u8> {
    let mut v = serde_json::to_vec(msg).unwrap_or_default();
    v.push(b'\n');
    v
}

// ---- The core's side ---------------------------------------------------

/// The child process with a broadcast's assistants
struct Inner {
    process: Mutex<Option<Child>>,
    stdin: Mutex<Option<ChildStdin>>,
    /// Stop asked: the child is not started any more, or is told to stop
    stopping: AtomicBool,
    /// The child ended
    ended: AtomicBool,
    /// The USB adapter it opens (instance ID)
    adapter: Option<String>,
}

impl Inner {
    /// One message to the child; false when it is not there
    fn send(&self, msg: &ToChild) -> bool {
        let mut stdin = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        match stdin.as_mut() {
            Some(s) => s.write_all(&line_of(msg)).and_then(|_| s.flush()).is_ok(),
            None => false,
        }
    }

    fn signal_stop(&self) {
        if !self.stopping.swap(true, Ordering::AcqRel) {
            self.send(&ToChild::Stop);
        }
    }

    /// Waits for the child to end (it takes the sources off first), ended
    /// by force past [`EXIT_WAIT`]
    fn wait(&self) {
        let deadline = Instant::now() + EXIT_WAIT;
        loop {
            let mut process = self.process.lock().unwrap_or_else(|e| e.into_inner());
            let Some(p) = process.as_mut() else {
                // Not started (yet): the starting thread sees the stop
                if self.ended.load(Ordering::Acquire) || Instant::now() >= deadline {
                    return;
                }
                drop(process);
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            match p.try_wait() {
                Ok(Some(status)) => {
                    tracing::info!("Auracast assistant: the second adapter's process ended ({status})");
                    self.ended.store(true, Ordering::Release);
                    return;
                }
                Ok(None) if Instant::now() < deadline => {
                    drop(process);
                    std::thread::sleep(Duration::from_millis(100));
                }
                _ => {
                    tracing::warn!("Auracast assistant: the second adapter's process did not end in time, ending it");
                    let _ = p.kill();
                    let _ = p.wait();
                    self.ended.store(true, Ordering::Release);
                    return;
                }
            }
        }
    }
}

/// The handle the core's [`Assistants`] keep
struct ChildAssistants(Arc<Inner>);

impl assist::Remote for ChildAssistants {
    fn signal_stop(&self) {
        self.0.signal_stop();
    }

    fn stop(self: Box<Self>) {
        self.0.signal_stop();
        self.0.wait();
        // Its input closed: a child still running sees the core gone
        self.0.stdin.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

/// A broadcast's assistants in a child process on the adapter of `spec`:
/// returns at once (the child starts on a thread of its own, its stack may
/// take a firmware download). `host` gives the core's stack, which runs
/// the broadcast; `out` gets the assistants' steps.
pub fn start(
    spec: ChildSpec,
    host: impl Fn() -> Option<Arc<BtHost>> + Send + Sync + 'static,
    jobs: Vec<Job>,
    out: Out,
) -> Assistants {
    let inner = new_inner(&spec);
    let run = assist::begin_elsewhere(&jobs, ask_of(&inner));
    spawn(spec, &inner, host, jobs, None, Report::Whole(run), out);
    Assistants::elsewhere(run, Box::new(ChildAssistants(inner)))
}

/// 5.1 on two adapters: the rear broadcast `rear` and the assistants of
/// its receivers `jobs` in a child process on the adapter of `spec`,
/// beside the core's assistants of run `run` (the front's). The core
/// sends its front once the rear is up ([`crate::surround_rear`]).
pub fn start_rear(
    spec: ChildSpec,
    host: impl Fn() -> Option<Arc<BtHost>> + Send + Sync + 'static,
    jobs: Vec<Job>,
    rear: WireRear,
    start: u64,
    run: u64,
    out: Out,
) -> Box<dyn assist::Remote> {
    let inner = new_inner(&spec);
    assist::begin_apart(run, &jobs, ask_of(&inner));
    spawn(spec, &inner, host, jobs, Some((rear, start)), Report::Apart(run), out);
    Box::new(ChildAssistants(inner))
}

fn new_inner(spec: &ChildSpec) -> Arc<Inner> {
    let inner = Arc::new(Inner {
        process: Mutex::new(None),
        stdin: Mutex::new(None),
        stopping: AtomicBool::new(false),
        ended: AtomicBool::new(false),
        adapter: match &spec.transport {
            ChildTransport::Usb(id) => Some(id.clone()),
            ChildTransport::Tcp(_) => None,
        },
    });
    CHILDREN.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::downgrade(&inner));
    inner
}

fn ask_of(inner: &Arc<Inner>) -> assist::AskElsewhere {
    let inner = inner.clone();
    Arc::new(move |a: &Ask| inner.send(&ToChild::Ask(a.clone())))
}

fn spawn(
    spec: ChildSpec,
    inner: &Arc<Inner>,
    host: impl Fn() -> Option<Arc<BtHost>> + Send + Sync + 'static,
    jobs: Vec<Job>,
    rear: Option<(WireRear, u64)>,
    report: Report,
    out: Out,
) {
    let starter = inner.clone();
    let rear_start = rear.as_ref().map(|r| r.1);
    let rear = rear.map(|r| r.0);
    let usb = inner.adapter.clone();
    *OWN_ADAPTER.lock().unwrap_or_else(|e| e.into_inner()) = usb.clone();
    let spawned = std::thread::Builder::new().name("assist-child".into()).spawn(move || {
        if let Err(msg) = run_core_side(&spec, &starter, host, jobs, rear, rear_start, report, out.clone()) {
            out(&format!("Assistant: the second adapter did not open ({})", msg.key));
            report.fail("the assistant's adapter did not open");
            if let Some(start) = rear_start {
                let why = format!("the adapter did not open ({})", msg.key);
                crate::surround_rear::set_rear(start, RearState::Failed(why));
            }
        }
        if let Some(start) = rear_start {
            crate::surround_rear::rear_ended(start);
        }
        // Its process ended (or never started): the adapter is free, unless
        // a newer broadcast's child took it. Polled, so that a stop that
        // waits for it can still end it (Inner::wait)
        loop {
            let running = starter
                .process
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_mut()
                .is_some_and(|p| matches!(p.try_wait(), Ok(None)));
            if !running {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        starter.ended.store(true, Ordering::Release);
        let mut own = OWN_ADAPTER.lock().unwrap_or_else(|e| e.into_inner());
        if own.is_some() && *own == usb && !usb.as_deref().is_some_and(|id| other_child_on(id, &starter)) {
            *own = None;
        }
    });
    if spawned.is_err() {
        report.fail("the assistant's adapter did not open");
        if let Some(start) = rear_start {
            crate::surround_rear::rear_ended(start);
        }
        inner.ended.store(true, Ordering::Release);
    }
}

/// Starts the child, gives it the jobs, then feeds it the broadcast until
/// it ends. Err: the adapter did not open.
#[allow(clippy::too_many_arguments)]
fn run_core_side(
    spec: &ChildSpec,
    inner: &Arc<Inner>,
    host: impl Fn() -> Option<Arc<BtHost>>,
    jobs: Vec<Job>,
    rear: Option<WireRear>,
    rear_start: Option<u64>,
    report: Report,
    out: Out,
) -> Result<(), Msg> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| {
        tracing::warn!("Auracast assistant: the core's own program was not found: {e}");
        Msg::new(UNAVAILABLE)
    })?;
    let mut cmd = Command::new(exe);
    cmd.arg(CHILD_ARG);
    match &spec.transport {
        ChildTransport::Usb(id) => cmd.arg("--usb").arg(id),
        ChildTransport::Tcp(addr) => cmd.arg("--hci-tcp").arg(addr),
    };
    cmd.arg("--config").arg(&spec.config_dir);
    if win_sys::dpapi::scope() == win_sys::dpapi::Scope::Service {
        cmd.arg("--service-scope");
    }
    cmd.env("BLUECASTER_INSTANCE", crate::sink_child::tagged_instance(&ipc::instance_suffix(), "assist"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    // The core's stack leaves this adapter for the broadcast's (it was the
    // headphones'), and a broadcast's child before takes its sources off:
    // the child opens it once both closed it
    if let ChildTransport::Usb(id) = &spec.transport {
        let deadline = Instant::now() + READY_WAIT;
        while hci_transport::usb::last_opened_instance().is_some_and(|o| o.eq_ignore_ascii_case(id))
            || host().is_none()
            || other_child_on(id, inner)
        {
            if inner.stopping.load(Ordering::Acquire) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                tracing::warn!("Auracast assistant: the assistant's adapter was not free in time");
                return Err(Msg::new("error.sink_adapter_in_use"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if inner.stopping.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut child = cmd.spawn().map_err(|e| {
        tracing::warn!("Auracast assistant: the process for the second adapter did not start: {e}");
        Msg::new(UNAVAILABLE)
    })?;
    tracing::info!("Auracast assistant: the second adapter's process started (pid {})", child.id());
    let (stdout, stderr, stdin) = (child.stdout.take(), child.stderr.take(), child.stdin.take());
    if let Some(err) = stderr {
        let _ = std::thread::Builder::new()
            .name("assist-child-log".into())
            .spawn(move || crate::sink_child::relay_log_as(err, "assist adapter"));
    }
    *inner.stdin.lock().unwrap_or_else(|e| e.into_inner()) = stdin;
    *inner.process.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    let Some(stdout) = stdout else {
        inner.signal_stop();
        return Err(Msg::new(UNAVAILABLE));
    };
    let (ready_tx, ready_rx) = mpsc::channel();
    let (player_tx, player_rx) = mpsc::channel::<ForCore>();
    let reader = std::thread::Builder::new().name("assist-child".into()).spawn(move || {
        let mut ready = Some(ready_tx);
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<FromChild>(&line) {
                Ok(FromChild::Ready { error, args }) => {
                    let msg = error.map(|k| {
                        let mut m = Msg::new(crate::sink_child::known_key(&k));
                        m.args = args;
                        m
                    });
                    if let Some(tx) = ready.take() {
                        let _ = tx.send(msg);
                    }
                }
                Ok(FromChild::Receivers(list)) => report.show(list),
                Ok(FromChild::Out(l)) => out(&l),
                Ok(FromChild::Rear { error }) => {
                    if let Some(start) = rear_start {
                        crate::surround_rear::set_rear(start, error.map_or(RearState::Up, RearState::Failed));
                    }
                }
                Ok(FromChild::Player { from, op }) => {
                    let _ = player_tx.send(ForCore::Player(from, op));
                }
                Ok(FromChild::Volume { delta }) => {
                    let _ = player_tx.send(ForCore::Volume(delta));
                }
                Err(_) => {}
            }
        }
        if let Some(tx) = ready.take() {
            let _ = tx.send(Some(Msg::new(UNAVAILABLE)));
        }
        tracing::info!("Auracast assistant: the second adapter's process closed its output");
    });
    if reader.is_err() {
        inner.signal_stop();
        return Err(Msg::new(UNAVAILABLE));
    }
    match ready_rx.recv_timeout(READY_WAIT) {
        Ok(None) => tracing::info!("Auracast assistant: on, on the second adapter"),
        Ok(Some(msg)) => {
            tracing::warn!("Auracast assistant: the second adapter did not open ({})", msg.key);
            inner.signal_stop();
            return Err(msg);
        }
        Err(_) => {
            tracing::warn!("Auracast assistant: the second adapter did not open within {} s", READY_WAIT.as_secs());
            if let Some(p) = inner.process.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                let _ = p.kill();
            }
            return Err(Msg::new(UNAVAILABLE));
        }
    }
    let with_rear = rear.is_some();
    let feed = |host: Option<&BtHost>| WireBroadcast {
        sound: with_rear.then(WireSound::now),
        rear_config: if with_rear { crate::surround_rear::wanted_rear() } else { None },
        ..broadcast_of(host)
    };
    if !inner.send(&ToChild::Start { jobs, broadcast: feed(host().as_deref()), rear }) {
        return Err(Msg::new(UNAVAILABLE));
    }
    // The broadcast as it is, until the child ended (also after the stop:
    // it takes the sources off while the broadcast is still up)
    while !inner.ended.load(Ordering::Acquire) {
        let running = inner
            .process
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
            .is_some_and(|p| matches!(p.try_wait(), Ok(None)));
        if !running || !inner.send(&ToChild::Broadcast(feed(host().as_deref()))) {
            break;
        }
        // Till the next feed: the receivers' media commands, to the player
        let next = Instant::now() + FEED_EVERY;
        loop {
            match player_rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(ForCore::Player(from, op)) => player_command(host().as_deref(), from, op),
                Ok(ForCore::Volume(delta)) => crate::auracast_assist::master_step(delta),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                // Its output closed while it exits: no spinning till then
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                    break;
                }
            }
        }
    }
    Ok(())
}

/// A media command a receiver on the second adapter gave: carried out on
/// the core's player, unless that receiver may not control it
fn player_command(host: Option<&BtHost>, from: [u8; 6], op: u8) {
    let name = le_audio::mcp_model::opcode_name(op);
    if bt_host::receiver_silenced(&from) {
        tracing::info!(
            "Auracast assistant: {name} from a receiver on the second adapter ignored (not let to control the player)"
        );
        return;
    }
    match host {
        Some(h) if h.le_player_command(from, op) => {}
        _ => tracing::info!("Auracast assistant: {name} from a receiver on the second adapter not carried out"),
    }
}

// ---- The child ---------------------------------------------------------

#[derive(Debug, PartialEq)]
struct ChildArgs {
    transport: ChildTransport,
    config: PathBuf,
    service_scope: bool,
}

fn parse_child(args: &[String]) -> Result<ChildArgs, String> {
    let (mut transport, mut config, mut service_scope) = (None, None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--usb" => transport = it.next().map(|v| ChildTransport::Usb(v.clone())),
            "--hci-tcp" => transport = it.next().map(|v| ChildTransport::Tcp(v.clone())),
            "--config" => config = it.next().map(PathBuf::from),
            "--service-scope" => service_scope = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(ChildArgs {
        transport: transport.ok_or("--usb or --hci-tcp missing")?,
        config: config.ok_or("--config missing")?,
        service_scope,
    })
}

/// The broadcast as the core last told it
struct Fed {
    state: Mutex<FedState>,
}

struct FedState {
    groups: Vec<BroadcastGroup>,
    public: [u8; 6],
    set_up_at: Option<Instant>,
    /// When the core last told it
    at: Instant,
}

impl Fed {
    fn new(b: &WireBroadcast) -> Fed {
        let f = Fed {
            state: Mutex::new(FedState { groups: Vec::new(), public: [0; 6], set_up_at: None, at: Instant::now() }),
        };
        f.set(b);
        f
    }

    fn set(&self, b: &WireBroadcast) {
        let now = Instant::now();
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.groups = b.groups.iter().map(WireGroup::group).collect();
        s.public = b.public;
        s.set_up_at = b.set_up_ms_ago.and_then(|ms| now.checked_sub(Duration::from_millis(ms)));
        s.at = now;
        crate::auracast_assist::set_fed_silenced(b.silenced.clone());
        crate::auracast_assist::set_sync_master_volume(b.sync_volume);
    }
}

impl BroadcastSide for Fed {
    fn groups(&self) -> Vec<BroadcastGroup> {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.at.elapsed() > FEED_LOST { Vec::new() } else { s.groups.clone() }
    }

    fn public(&self) -> [u8; 6] {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).public
    }

    fn set_up_within(&self, within: Duration) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).set_up_at.is_some_and(|t| t.elapsed() < within)
    }
}

/// The child's messages to the core (stdout), from any thread
#[derive(Clone)]
struct ToCore(Arc<Mutex<io::Stdout>>);

impl ToCore {
    fn send(&self, msg: &FromChild) -> bool {
        let mut out = self.0.lock().unwrap_or_else(|e| e.into_inner());
        out.write_all(&line_of(msg)).and_then(|_| out.flush()).is_ok()
    }
}

/// `bluecaster-core.exe --assist-host`: a broadcast's assistants on the
/// adapter named, until the core says stop or goes away. Logs to stderr
/// (set up by the caller). Exit code 0, or 1 when the adapter did not open,
/// 2 for bad arguments.
pub fn run_child(args: &[String]) -> i32 {
    let opts = match parse_child(args) {
        Ok(o) => o,
        Err(e) => {
            tracing::error!("assist host: {e}");
            return 2;
        }
    };
    if opts.service_scope {
        win_sys::dpapi::use_service_scope();
    }
    if let Err(e) = win_sys::qos::run_at_full_speed() {
        tracing::warn!("power throttling could not be turned off: {e}");
    }
    let core = ToCore(Arc::new(Mutex::new(io::stdout())));
    let host = match start_host(&opts) {
        Ok(h) => Arc::new(h),
        Err(m) => {
            core.send(&FromChild::Ready { error: Some(m.key.to_string()), args: m.args.clone() });
            return 1;
        }
    };
    if !core.send(&FromChild::Ready { error: None, args: Vec::new() }) {
        host.shutdown();
        return 0;
    }
    // The core's messages; the channel ends with its pipe
    let (tx, rx) = mpsc::channel::<ToChild>();
    let _ = std::thread::Builder::new().name("assist-host-stdin".into()).spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<ToChild>(&line) {
                Ok(m) => {
                    if tx.send(m).is_err() {
                        break;
                    }
                }
                Err(e) => tracing::warn!("assist host: a message not understood: {e}"),
            }
        }
    });
    let (jobs, broadcast, rear) = match rx.recv_timeout(START_WAIT) {
        Ok(ToChild::Start { jobs, broadcast, rear }) => (jobs, broadcast, rear),
        _ => {
            tracing::info!("assist host: no jobs came");
            host.shutdown();
            return 0;
        }
    };
    tracing::info!("Auracast assistant: {} receiver(s) on this adapter", jobs.len());
    // 5.1's rear here, first: its receivers are told this adapter's
    // broadcast (none for a rear that did not start)
    let mut rear_run = None;
    let mut jobs = jobs;
    if let Some(r) = &rear {
        match RearRun::start(&host, r, broadcast.sound.as_ref()) {
            Ok(run) => {
                core.send(&FromChild::Rear { error: None });
                rear_run = Some(run);
            }
            Err(e) => {
                tracing::warn!("Auracast: the rear did not start: {e}");
                core.send(&FromChild::Rear { error: Some(e) });
                jobs.clear();
            }
        }
    }
    // No BIG here (no rear): the links need not give it air
    crate::auracast_assist::set_own_adapter(rear_run.is_none());
    // The receivers' media buttons work the core's player (this process
    // has only a simulated one)
    {
        let core = core.clone();
        bt_host::set_player_forward(Some(Arc::new(move |from, op| {
            core.send(&FromChild::Player { from, op });
        })));
    }
    {
        let core = core.clone();
        crate::auracast_assist::set_master_forward(Some(Arc::new(move |delta| {
            core.send(&FromChild::Volume { delta });
        })));
    }
    let fed = Arc::new(Fed::new(&broadcast));
    let out: Out = {
        let core = core.clone();
        Arc::new(move |line: &str| {
            core.send(&FromChild::Out(line.to_string()));
        })
    };
    let assistants = {
        let host = host.clone();
        if rear_run.is_some() && jobs.iter().any(|j| j.broadcast > 0) {
            // 5.1 as 1.1 + 4.0: this adapter's assistants tell all the
            // receivers, of its broadcast and of the core's
            let on = host.clone();
            let side = Arc::new(assist::Both { own: assist::on_host(move || Some(on.clone())), other: fed.clone() });
            Assistants::start_apart(move || Some(host.clone()), side, jobs, out)
        } else if rear_run.is_some() {
            Assistants::start(move || Some(host.clone()), jobs, out)
        } else {
            Assistants::start_apart(move || Some(host.clone()), fed.clone(), jobs, out)
        }
    };
    let mut last: Option<Vec<Receiver>> = None;
    loop {
        match rx.recv_timeout(REPORT_EVERY) {
            Ok(ToChild::Broadcast(b)) => {
                fed.set(&b);
                if let Some(s) = b.sound.as_ref().filter(|_| rear_run.is_some()) {
                    RearRun::hear(s);
                }
                if let (Some(r), Some(w)) = (rear_run.as_mut(), b.rear_config.as_ref())
                    && let Err(why) = r.reconfigure(&host, w)
                {
                    tracing::warn!("Auracast: the rear ended: {why}");
                    core.send(&FromChild::Rear { error: Some(why) });
                }
            }
            Ok(ToChild::Ask(a)) => {
                let _ = match a {
                    Ask::Reconnect(addr) => assist::reconnect(&addr),
                    Ask::Mute(addr, muted) => assist::mute(&addr, muted),
                    Ask::Volume(addr, setting) => assist::set_volume(&addr, setting),
                    Ask::Announce { channel, rate, samples } => {
                        let on =
                            assist::channel_source(&channel).is_some_and(|s| pipeline::le::announce(s, samples, rate));
                        tracing::info!(
                            "auracast.announce {channel}: {}",
                            if on { "plays" } else { "no such output here" }
                        );
                        on
                    }
                };
            }
            Ok(ToChild::Start { .. }) => {}
            Ok(ToChild::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(why) = rear_run.as_mut().and_then(|r| r.ended(&host)) {
            tracing::warn!("Auracast: the rear ended: {why}");
            core.send(&FromChild::Rear { error: Some(why) });
        }
        let now = assist::receivers();
        if last.as_ref() != Some(&now) {
            core.send(&FromChild::Receivers(now.clone()));
            last = Some(now);
        }
    }
    tracing::info!("Auracast assistant: stopping, the sources are taken off");
    // The core keeps telling the broadcast while the receivers are told
    let feeding = {
        let fed = fed.clone();
        std::thread::Builder::new().name("assist-host-feed".into()).spawn(move || {
            while let Ok(m) = rx.recv() {
                if let ToChild::Broadcast(b) = m {
                    fed.set(&b);
                }
            }
        })
    };
    assistants.stop();
    core.send(&FromChild::Receivers(assist::receivers()));
    if let Some(r) = rear_run.take() {
        r.stop(&host);
    }
    drop(feeding);
    host.shutdown();
    0
}

/// The child's stack on the adapter named, with LE and its own bonds
fn start_host(opts: &ChildArgs) -> Result<BtHost, Msg> {
    let own = assist_dir(&opts.config);
    let _ = std::fs::create_dir_all(crate::paths::pairing_dir(&own));
    let mut settings = crate::settings::Settings::default();
    let transport = match &opts.transport {
        ChildTransport::Tcp(addr) => TransportConfig::Tcp(addr.clone()),
        ChildTransport::Usb(id) => {
            crate::sink_child::check_adapter(id)?;
            settings.adapter_id = id.clone();
            TransportConfig::Usb(hci_transport::usb::UsbSelector {
                instance_id: Some(id.clone()),
                preferred: Some(id.clone()),
                ..Default::default()
            })
        }
    };
    let mut c = HostConfig::new(transport);
    c.link_key_file = Some(crate::paths::link_keys_file(&own));
    c.firmware_dir = Some(crate::paths::firmware_dir(&opts.config));
    crate::adapter::configure(&mut c, &settings, &own);
    c.local_name = bt_host::local_name(&win_sys::computer::computer_name().unwrap_or_default());
    // LE for the receivers; the PC's player is the core's (a dry run here:
    // a receiver's media buttons are only logged)
    c.le_audio = Some(bt_host::LeConfig {
        // The core's: each adapter has its own file beside it
        bonds_file: Some(crate::paths::le_bonds_file(&opts.config)),
        bond_dir: Some(crate::paths::pairing_dir(&own)),
        ..bt_host::LeConfig::default()
    });
    match BtHost::start(c, Arc::new(bt_host::stats::LinkStats::default())) {
        Ok(h) => Ok(h),
        Err(f) => {
            tracing::warn!("assist host: the stack did not start ({f:?})");
            Err(crate::service::start_failure_message(f, bt_host::firmware_failure()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_broadcast_crosses_the_pipe_whole() {
        let g = BroadcastGroup {
            big_handle: 1,
            sid: 2,
            name: "BlueCaster 2".into(),
            broadcast_id: 0x5A5A5A,
            bis: 2..4,
            subgroup_size: 1,
            lead: 0,
        };
        let w = WireBroadcast {
            groups: vec![WireGroup::new(&g)],
            public: [1, 2, 3, 4, 5, 6],
            set_up_ms_ago: Some(1500),
            sound: None,
            rear_config: None,
            silenced: None,
            sync_volume: false,
        };
        let msg = ToChild::Broadcast(w.clone());
        let back: ToChild = serde_json::from_slice(&line_of(&msg)).unwrap();
        assert_eq!(back, msg);
        assert_eq!(w.groups[0].group(), g);
        let fed = Fed::new(&w);
        assert_eq!(fed.groups(), vec![g]);
        assert_eq!(fed.public(), [1, 2, 3, 4, 5, 6]);
        assert!(fed.set_up_within(Duration::from_secs(10)));
        assert!(!fed.set_up_within(Duration::from_secs(1)));
    }

    #[test]
    fn asks_and_receivers_cross_the_pipe() {
        for a in [Ask::Reconnect("AA:BB".into()), Ask::Mute("AA:BB".into(), true), Ask::Volume("AA:BB".into(), 128)] {
            let msg = ToChild::Ask(a);
            assert_eq!(serde_json::from_slice::<ToChild>(&line_of(&msg)).unwrap(), msg);
        }
        let msg = FromChild::Ready { error: Some("error.btstack_init".into()), args: vec![] };
        assert_eq!(serde_json::from_slice::<FromChild>(&line_of(&msg)).unwrap(), msg);
        assert_eq!(
            serde_json::from_str::<FromChild>(r#"{"ready":{"error":null}}"#).unwrap(),
            FromChild::Ready { error: None, args: vec![] }
        );
        assert_eq!(serde_json::from_slice::<ToChild>(&line_of(&ToChild::Stop)).unwrap(), ToChild::Stop);
    }

    #[test]
    fn child_arguments() {
        let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let a = parse_child(&args(r"--usb USB\VID_8087&PID_0033\1 --config C:/x")).unwrap();
        assert_eq!(a.transport, ChildTransport::Usb(r"USB\VID_8087&PID_0033\1".into()));
        assert_eq!((a.config, a.service_scope), (PathBuf::from("C:/x"), false));
        assert!(parse_child(&args("--hci-tcp x --config C:/x --service-scope")).unwrap().service_scope);
        assert!(parse_child(&args("--config C:/x")).is_err());
        assert!(parse_child(&args("--usb x --config C:/x --codecs sbc")).is_err());
    }
}
