//! Which process owns the client end of a loopback TCP connection, from
//! Windows' TCP table (GetExtendedTcpTable), never from what the client
//! says. A socket a driver opens in kernel mode belongs to System
//! ([`SYSTEM_PID`]).

use std::net::Ipv4Addr;

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};

/// The System process: the owner of sockets drivers open in kernel mode
pub const SYSTEM_PID: u32 = 4;

const AF_INET: u32 = 2;

/// The process that owns the client end of a connection to our loopback
/// server: `server_port` is the port we listen on, `client_port` the
/// accepted connection's remote port. None: the connection is not in the
/// table any more, or the table could not be read.
pub fn loopback_client_pid(server_port: u16, client_port: u16) -> Option<u32> {
    let loopback = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
    // The ports are in network byte order, in the low 16 bits
    let port = |p: u32| u16::from_be(p as u16);
    tcp_table()?
        .into_iter()
        .find(|r| {
            r.dwLocalAddr == loopback
                && r.dwRemoteAddr == loopback
                && port(r.dwLocalPort) == client_port
                && port(r.dwRemotePort) == server_port
        })
        .map(|r| r.dwOwningPid)
}

/// Every IPv4 TCP connection and listener, with its owner
fn tcp_table() -> Option<Vec<MIB_TCPROW_OWNER_PID>> {
    let mut size = 0u32;
    for _ in 0..4 {
        // u32 words keep the table aligned
        let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
        let pointer = if buffer.is_empty() { None } else { Some(buffer.as_mut_ptr().cast()) };
        // SAFETY: `pointer` is None or a buffer of at least `size` bytes,
        // which Windows fills up to `size` (or asks for more)
        let status = unsafe { GetExtendedTcpTable(pointer, &mut size, false, AF_INET, TCP_TABLE_OWNER_PID_ALL, 0) };
        if status == ERROR_INSUFFICIENT_BUFFER.0 {
            // Connections may open in between: some room to spare
            size = size.saturating_add(16 * size_of::<MIB_TCPROW_OWNER_PID>() as u32);
            continue;
        }
        if status != NO_ERROR.0 || buffer.is_empty() {
            return None;
        }
        let table = buffer.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
        // SAFETY: Windows wrote a MIB_TCPTABLE_OWNER_PID of dwNumEntries rows
        // into the buffer, which is u32-aligned like the table itself
        let rows = unsafe {
            let count = (*table).dwNumEntries as usize;
            let max = (buffer.len() * 4 - 4) / size_of::<MIB_TCPROW_OWNER_PID>();
            std::slice::from_raw_parts((&raw const (*table).table).cast::<MIB_TCPROW_OWNER_PID>(), count.min(max))
        };
        return Some(rows.to_vec());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn finds_this_process_as_the_client() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server_port = listener.local_addr().unwrap().port();
        let _client = TcpStream::connect(("127.0.0.1", server_port)).unwrap();
        let (_server, peer) = listener.accept().unwrap();
        assert_eq!(loopback_client_pid(server_port, peer.port()), Some(std::process::id()));
        // No such connection
        assert_eq!(loopback_client_pid(server_port, server_port), None);
    }
}
