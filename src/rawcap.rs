// src/rawcap.rs
//
// Npcap-free packet capture using a Windows raw socket (SOCK_RAW + SIO_RCVALL).
//
// Npcap is an extra third-party driver that frequently is not installed, which
// left the app with zero traffic. Every Windows machine has Winsock, so as an
// Administrator we can open one raw socket per local IPv4 address, enable
// SIO_RCVALL on it and receive every IPv4 packet (header included) that passes
// through that address — the same visibility a kernel driver would give,
// without installing anything.
//
// Requires Administrator (SIO_RCVALL returns WSAEACCES otherwise).

#![cfg(windows)]

use crate::{log, pipeline, state::SharedState, RawPacket};
use crossbeam_channel::Sender;
use std::collections::HashSet;
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpAddrTable, MIB_IPADDRROW_XP, MIB_IPADDRTABLE};
use windows_sys::Win32::Networking::WinSock::{
    bind, closesocket, recv, setsockopt, socket, WSAGetLastError, WSAIoctl, WSAStartup, ADDRESS_FAMILY,
    AF_INET, INVALID_SOCKET, IN_ADDR, IN_ADDR_0, IPPROTO_IP, RCVALL_ON, SIO_RCVALL, SOCKADDR, SOCKADDR_IN,
    SOCKET, SOCK_RAW, SOL_SOCKET, SO_RCVTIMEO, WSADATA, WSAETIMEDOUT, WSAEWOULDBLOCK,
};

#[derive(Default)]
struct CaptureStats {
    packets: AtomicU64,
    bytes: AtomicU64,
    dropped: AtomicU64,
}

struct Sock(SOCKET);

impl Drop for Sock {
    fn drop(&mut self) {
        if self.0 != INVALID_SOCKET {
            unsafe {
                closesocket(self.0);
            }
        }
    }
}

/// Parse the raw MIB_IPADDRTABLE buffer into a de-duplicated list of usable
/// local IPv4 addresses (skips 0.0.0.0, multicast and broadcast).
fn parse_ip_addr_table(buf: &[u8]) -> Vec<Ipv4Addr> {
    if buf.len() < 4 {
        return Vec::new();
    }
    let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    let row_size = std::mem::size_of::<MIB_IPADDRROW_XP>();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = 4 + i * row_size;
        if off + row_size > buf.len() {
            break;
        }
        let raw = u32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
        let ip = Ipv4Addr::from(raw.to_ne_bytes());
        if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
            continue;
        }
        out.push(ip);
    }
    out.sort();
    out.dedup();
    out
}

/// Every local IPv4 address currently assigned to this machine.
pub fn local_ipv4_addresses() -> Vec<Ipv4Addr> {
    unsafe {
        let mut size: u32 = 0;
        GetIpAddrTable(std::ptr::null_mut(), &mut size, 0);
        if size < 4 {
            return Vec::new();
        }
        let words = (size as usize + 3) / 4;
        let mut buf: Vec<u32> = vec![0; words];
        let mut size_bytes = (words * 4) as u32;
        let rc = GetIpAddrTable(
            buf.as_mut_ptr() as *mut MIB_IPADDRTABLE,
            &mut size_bytes,
            0,
        );
        if rc != 0 {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(buf.as_ptr() as *const u8, size_bytes as usize);
        parse_ip_addr_table(bytes)
    }
}

/// Local IPv4 addresses as `IpAddr`, for seeding the processor's local-address set.
pub fn local_ips() -> Vec<IpAddr> {
    local_ipv4_addresses().into_iter().map(IpAddr::V4).collect()
}

fn wsa_err(what: &str) -> String {
    let code = unsafe { WSAGetLastError() };
    format!("{what} failed (WSA error {code})")
}

fn capture_thread(
    ip: Ipv4Addr,
    tx: Sender<RawPacket>,
    stats: Arc<CaptureStats>,
    started: Arc<AtomicBool>,
) -> Result<(), String> {
    unsafe {
        let s = Sock(socket(AF_INET as i32, SOCK_RAW, IPPROTO_IP));
        if s.0 == INVALID_SOCKET {
            return Err(wsa_err("socket"));
        }

        let timeout_ms: u32 = 400;
        if setsockopt(
            s.0,
            SOL_SOCKET,
            SO_RCVTIMEO,
            &timeout_ms as *const u32 as *const u8,
            4,
        ) != 0
        {
            return Err(wsa_err("setsockopt(SO_RCVTIMEO)"));
        }

        let addr = SOCKADDR_IN {
            sin_family: AF_INET as ADDRESS_FAMILY,
            sin_port: 0,
            sin_addr: IN_ADDR {
                S_un: IN_ADDR_0 {
                    S_addr: u32::from_ne_bytes(ip.octets()),
                },
            },
            sin_zero: [0; 8],
        };
        if bind(
            s.0,
            &addr as *const SOCKADDR_IN as *const SOCKADDR,
            std::mem::size_of::<SOCKADDR_IN>() as i32,
        ) != 0
        {
            return Err(wsa_err("bind"));
        }

        let on: i32 = RCVALL_ON;
        let mut returned: u32 = 0;
        let rc = WSAIoctl(
            s.0,
            SIO_RCVALL,
            &on as *const i32 as *const c_void,
            4,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
            None,
        );
        if rc != 0 {
            return Err(format!("SIO_RCVALL on {ip}: {}", wsa_err("WSAIoctl")));
        }

        started.store(true, Ordering::SeqCst);
        log(&format!("[Capture] raw socket listening on {ip}"));

        let mut buf = vec![0u8; 65536];
        let mut consecutive_errors = 0u32;
        loop {
            let n = recv(s.0, buf.as_mut_ptr() as *mut u8, buf.len() as i32, 0);
            if n > 0 {
                consecutive_errors = 0;
                let len = (n as usize).min(buf.len());
                // Raw IPv4 sockets deliver the IP header first.
                if len >= 20 && (buf[0] >> 4) == 4 {
                    stats.packets.fetch_add(1, Ordering::Relaxed);
                    stats.bytes.fetch_add(len as u64, Ordering::Relaxed);
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    let packet = RawPacket {
                        data: buf[..len].to_vec(),
                        timestamp: ts,
                    };
                    if !pipeline::try_send_packet(&tx, packet) {
                        stats.dropped.fetch_add(1, Ordering::Relaxed);
                    }
                }
            } else {
                let err = WSAGetLastError();
                if err == WSAETIMEDOUT || err == WSAEWOULDBLOCK {
                    continue;
                }
                consecutive_errors += 1;
                if consecutive_errors >= 5 {
                    return Err(format!("recv on {ip} failed (WSA error {err})"));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

pub fn run_raw_capture(tx: Sender<RawPacket>, shared: SharedState) -> anyhow::Result<()> {
    unsafe {
        let mut wsa: WSADATA = std::mem::zeroed();
        let rc = WSAStartup(0x0202, &mut wsa);
        if rc != 0 {
            anyhow::bail!("WSAStartup failed with error {rc}");
        }
    }

    let stats = Arc::new(CaptureStats::default());
    {
        let shared = shared.clone();
        let stats = stats.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            st.diag.captured_packets = stats.packets.load(Ordering::Relaxed);
            st.diag.captured_bytes = stats.bytes.load(Ordering::Relaxed);
            st.diag.dropped_packets = stats.dropped.load(Ordering::Relaxed);
        });
    }

    let active: Arc<Mutex<HashSet<Ipv4Addr>>> = Arc::new(Mutex::new(HashSet::new()));
    let started = Arc::new(AtomicBool::new(false));
    let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut first_pass = true;

    loop {
        let ips = local_ipv4_addresses();
        if first_pass {
            log(&format!("[Capture] local IPv4 addresses: {:?}", ips));
        }
        for ip in ips {
            {
                let mut guard = active.lock().unwrap_or_else(|e| e.into_inner());
                if guard.contains(&ip) {
                    continue;
                }
                guard.insert(ip);
            }
            let tx = tx.clone();
            let stats = stats.clone();
            let started = started.clone();
            let active = active.clone();
            let last_error = last_error.clone();
            std::thread::spawn(move || {
                if let Err(e) = capture_thread(ip, tx, stats, started) {
                    if let Ok(mut le) = last_error.lock() {
                        *le = Some(e.clone());
                    }
                    log(&format!("[Capture] raw socket {ip} stopped: {e}"));
                }
                let mut guard = active.lock().unwrap_or_else(|e| e.into_inner());
                guard.remove(&ip);
            });
        }

        if first_pass {
            first_pass = false;
            // Give the initial sockets a moment to come up so we can tell the
            // user plainly when capture is impossible (e.g. not elevated).
            std::thread::sleep(Duration::from_millis(900));
            if !started.load(Ordering::SeqCst) {
                if let Some(err) = last_error.lock().ok().and_then(|g| g.clone()) {
                    anyhow::bail!("{err}. Run Data Tracker as Administrator.");
                }
            }
        }

        std::thread::sleep(Duration::from_secs(15));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_table_rows_and_skips_non_unicast() {
        let rows: [(u32, u32); 4] = [
            (u32::from_ne_bytes([192, 168, 1, 20]), 0),
            (u32::from_ne_bytes([127, 0, 0, 1]), 0),
            (u32::from_ne_bytes([224, 0, 0, 1]), 0),
            (u32::from_ne_bytes([192, 168, 1, 20]), 0),
        ];
        let row_size = std::mem::size_of::<MIB_IPADDRROW_XP>();
        let mut buf = vec![0u8; 4 + rows.len() * row_size];
        buf[..4].copy_from_slice(&(rows.len() as u32).to_ne_bytes());
        for (i, (addr, mask)) in rows.iter().enumerate() {
            let off = 4 + i * row_size;
            buf[off..off + 4].copy_from_slice(&addr.to_ne_bytes());
            buf[off + 8..off + 12].copy_from_slice(&mask.to_ne_bytes());
        }
        let ips = parse_ip_addr_table(&buf);
        assert_eq!(ips, vec![Ipv4Addr::new(127, 0, 0, 1), Ipv4Addr::new(192, 168, 1, 20)]);
    }

    #[test]
    fn ignores_truncated_buffers() {
        assert!(parse_ip_addr_table(&[]).is_empty());
        assert!(parse_ip_addr_table(&[1, 0, 0, 0]).is_empty());
    }
}
