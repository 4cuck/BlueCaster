//! Finding the receiving PCs: a probe to the broadcast address of every
//! local IPv4 network and to the IPv6 all-nodes group of every link, or to
//! given addresses; each [`crate::Receiver`] answers with its install id,
//! name and whether pairing is open. No secrets travel: what is found is
//! only a hint of where a paired PC is (its sessions are authenticated).
//!
//! The receivers answer at a limited rate with a datagram shorter than the
//! probe ([`crate::wire::PROBE_LEN`]), so they cannot be used to amplify.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, UdpSocket};
use std::time::{Duration, Instant};

use crate::PeerId;
use crate::wire::{self, PROBE_LEN};

/// How long [`discover`] listens for answers unless told otherwise
pub const DISCOVER_TIMEOUT: Duration = Duration::from_millis(1500);
/// Each probe is sent twice, this far apart (a lost datagram)
const PROBE_AGAIN: Duration = Duration::from_millis(300);
/// The most PCs one call collects
const MAX_FOUND: usize = 64;

/// A receiving PC that answered
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its install id
    pub id: PeerId,
    /// Its computer name (as it says)
    pub name: String,
    /// Where it answered from: its link port at this address
    pub addr: SocketAddr,
    /// Pairing is open there now
    pub pairing_open: bool,
}

/// Broadcast address of every IPv4 network this PC is on, plus the limited
/// broadcast (which Windows sends on one interface only)
fn broadcast_v4(port: u16) -> Vec<SocketAddr> {
    if crate::loopback_only() {
        return vec![SocketAddr::from((Ipv4Addr::LOCALHOST, port))];
    }
    let mut out = vec![SocketAddr::from((Ipv4Addr::BROADCAST, port))];
    let Ok(ifaces) = if_addrs::get_if_addrs() else { return out };
    for iface in &ifaces {
        let if_addrs::IfAddr::V4(v4) = &iface.addr else { continue };
        if iface.is_loopback() || !iface.is_oper_up() || v4.prefixlen == 0 || v4.prefixlen >= 31 {
            continue;
        }
        let b = v4.broadcast.unwrap_or_else(|| Ipv4Addr::from(u32::from(v4.ip) | !u32::from(v4.netmask)));
        let a = SocketAddr::from((b, port));
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// The all-nodes group (ff02::1) on every IPv6 link this PC is on: every
/// node is in it, so the receivers need not join anything
fn all_nodes_v6(port: u16) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    // A receiver on this PC only listens on 127.0.0.1
    if crate::loopback_only() {
        return out;
    }
    let Ok(ifaces) = if_addrs::get_if_addrs() else { return out };
    for iface in &ifaces {
        let if_addrs::IfAddr::V6(v6) = &iface.addr else { continue };
        let link_local = v6.ip.segments()[0] & 0xffc0 == 0xfe80;
        let Some(index) = iface.index else { continue };
        if iface.is_loopback() || !iface.is_oper_up() || !link_local {
            continue;
        }
        let a = SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1), port, 0, index));
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// Asks every local network for receiving PCs on `port`. Blocks for
/// `timeout`: call it from a worker thread.
pub fn discover(port: u16, timeout: Duration) -> Vec<Found> {
    let mut targets = broadcast_v4(port);
    targets.extend(all_nodes_v6(port));
    run(&targets, timeout, |_| false)
}

/// Asks the given addresses only (a typed address, a known one). Blocks
/// for `timeout`.
pub fn probe(targets: &[SocketAddr], timeout: Duration) -> Vec<Found> {
    run(targets, timeout, |_| false)
}

/// Looks for the receiving PC `id`: at `also` (a typed address) and on
/// every local network; returns as soon as it answers, else after
/// `timeout`
pub fn find(port: u16, id: &PeerId, also: &[SocketAddr], timeout: Duration) -> Option<Found> {
    let mut targets = also.to_vec();
    targets.extend(broadcast_v4(port));
    targets.extend(all_nodes_v6(port));
    run(&targets, timeout, |f| f.id == *id).into_iter().find(|f| f.id == *id)
}

fn socket_v4() -> Option<UdpSocket> {
    let s = UdpSocket::bind((crate::local_ip(false), 0)).ok()?;
    let _ = s.set_broadcast(true);
    Some(s)
}

fn socket_v6() -> Option<UdpSocket> {
    UdpSocket::bind((crate::local_ip(true), 0)).ok()
}

/// Sends the probe to `targets` (twice) and collects the answers until
/// `timeout`, or until `done` says one is enough
fn run(targets: &[SocketAddr], timeout: Duration, done: impl Fn(&Found) -> bool) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let v4 = targets.iter().any(SocketAddr::is_ipv4).then(socket_v4).flatten();
    let v6 = targets.iter().any(SocketAddr::is_ipv6).then(socket_v6).flatten();
    if v4.is_none() && v6.is_none() {
        tracing::debug!("PC audio link: discovery: no socket");
        return found;
    }
    let mut probe = [0u8; PROBE_LEN];
    wire::encode_probe(&mut probe);
    let send_all = || {
        for t in targets {
            let socket = if t.is_ipv4() { v4.as_ref() } else { v6.as_ref() };
            // Unreachable networks fail quietly: the others still get it
            if let Some(s) = socket {
                let _ = s.send_to(&probe, t);
            }
        }
    };
    send_all();
    let started = Instant::now();
    let deadline = started + timeout;
    let mut again = Some(started + PROBE_AGAIN);
    let mut buf = [0u8; PROBE_LEN];
    let sockets: Vec<&UdpSocket> = v4.iter().chain(v6.iter()).collect();
    // Each socket in turn, briefly: two sockets without a poll
    let slice = Duration::from_millis(if sockets.len() > 1 { 20 } else { 50 });
    'listen: while Instant::now() < deadline {
        if again.is_some_and(|t| Instant::now() >= t) {
            again = None;
            send_all();
        }
        for s in &sockets {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break 'listen;
            }
            if s.set_read_timeout(Some(left.min(slice))).is_err() {
                continue;
            }
            let (len, from) = match s.recv_from(&mut buf) {
                Ok(r) => r,
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
                // Windows: an ICMP port unreachable of a probe
                Err(_) => continue,
            };
            let Some((id, name, pairing_open)) = wire::parse_announce(&buf[..len]) else { continue };
            if found.iter().any(|f| f.id == id) || found.len() >= MAX_FOUND {
                continue;
            }
            let addr = normalize(from);
            let f = Found { id, name: name.to_owned(), addr, pairing_open };
            let enough = done(&f);
            found.push(f);
            if enough {
                break 'listen;
            }
        }
    }
    tracing::debug!(found = found.len(), "PC audio link: discovery done");
    found
}

/// An IPv4 address seen through an IPv6 socket as itself
fn normalize(a: SocketAddr) -> SocketAddr {
    match a {
        SocketAddr::V6(v6) => match v6.ip().to_ipv4_mapped() {
            Some(v4) => SocketAddr::new(IpAddr::V4(v4), v6.port()),
            None => a,
        },
        a => a,
    }
}
