use crate::blocked::SharedBlocked;
use crate::network::SharedSsid;
use crate::procpaths::SharedProcPaths;
use crate::state::{ProcessLiveStats, SharedState};
use crate::{log, storage::TrafficRecord, RawPacket};
use crossbeam_channel::{Receiver, Sender};
use etherparse::SlicedPacket;
use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};
use sysinfo::{Pid, System};

#[derive(Hash, Eq, PartialEq, Clone)]
struct FlowKey {
    local_ip: IpAddr,
    local_port: u16,
    remote_ip: IpAddr,
    remote_port: u16,
    is_tcp: bool,
}

fn is_broadcast_or_multicast(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_multicast() || v4.octets() == [255, 255, 255, 255] || v4.octets() == [0, 0, 0, 0]
        }
        IpAddr::V6(v6) => v6.is_multicast() || v6.is_unspecified(),
    }
}

/// True when the address belongs to the local link (RFC1918, loopback,
/// link-local, CGNAT, or IPv6 ULA / link-local). Anything else is WAN.
pub fn is_lan_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                // 100.64.0.0/10 — Carrier-grade NAT
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => {
            let seg = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || (seg[0] & 0xfe00) == 0xfc00 // fc00::/7 (ULA)
                || (seg[0] & 0xffc0) == 0xfe80 // fe80::/10 (Link-local)
        }
    }
}

struct ConnCache {
    map: HashMap<FlowKey, (u32, Instant)>,
    local_ports: HashMap<(u16, bool), (u32, Instant)>,
    local_ips: HashSet<IpAddr>,
    last_refresh: Instant,
    last_local_refresh: Instant,
}

impl ConnCache {
    fn new() -> Self {
        let mut local_ips = HashSet::new();
        local_ips.insert(IpAddr::V4(Ipv4Addr::LOCALHOST));
        for ip in crate::rawcap::local_ips() {
            local_ips.insert(ip);
        }
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect("8.8.8.8:80").is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    local_ips.insert(addr.ip());
                }
            }
        }
        Self {
            map: HashMap::new(),
            local_ports: HashMap::new(),
            local_ips,
            last_refresh: Instant::now() - Duration::from_secs(10),
            last_local_refresh: Instant::now(),
        }
    }

    fn refresh(&mut self) {
        if self.last_refresh.elapsed() < Duration::from_millis(250) {
            return;
        }
        let now = Instant::now();
        if self.last_local_refresh.elapsed() > Duration::from_secs(10) {
            // Keep local addresses current (DHCP renew, VPN up/down, Wi-Fi roam)
            // so direction detection stays accurate without waiting for traffic.
            for ip in crate::rawcap::local_ips() {
                self.local_ips.insert(ip);
            }
            self.last_local_refresh = now;
        }
        let af = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
        let proto = ProtocolFlags::TCP | ProtocolFlags::UDP;
        if let Ok(sockets) = get_sockets_info(af, proto) {
            for si in sockets {
                let Some(&pid) = si.associated_pids.first() else {
                    continue;
                };
                if pid == 0 {
                    continue;
                }
                match si.protocol_socket_info {
                    ProtocolSocketInfo::Tcp(tcp) => {
                        if !tcp.local_addr.is_unspecified() {
                            self.local_ips.insert(tcp.local_addr);
                        }
                        self.map.insert(
                            FlowKey {
                                local_ip: tcp.local_addr,
                                local_port: tcp.local_port,
                                remote_ip: tcp.remote_addr,
                                remote_port: tcp.remote_port,
                                is_tcp: true,
                            },
                            (pid, now),
                        );
                        self.local_ports.insert((tcp.local_port, true), (pid, now));
                    }
                    ProtocolSocketInfo::Udp(udp) => {
                        if !udp.local_addr.is_unspecified() {
                            self.local_ips.insert(udp.local_addr);
                        }
                        self.map.insert(
                            FlowKey {
                                local_ip: udp.local_addr,
                                local_port: udp.local_port,
                                remote_ip: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                                remote_port: 0,
                                is_tcp: false,
                            },
                            (pid, now),
                        );
                        self.local_ports.insert((udp.local_port, false), (pid, now));
                    }
                }
            }
        }
        let cutoff = now - Duration::from_secs(60);
        self.map.retain(|_, (_, t)| *t > cutoff);
        self.local_ports.retain(|_, (_, t)| *t > cutoff);
        self.last_refresh = now;
    }

    fn lookup_exact_or_port(&mut self, key: &FlowKey) -> Option<u32> {
        self.refresh();
        if let Some((pid, _)) = self.map.get(key) {
            return Some(*pid);
        }
        if let Some((pid, _)) = self.local_ports.get(&(key.local_port, key.is_tcp)) {
            return Some(*pid);
        }
        None
    }

    fn lookup_exact_only(&mut self, key: &FlowKey) -> Option<u32> {
        self.refresh();
        self.map.get(key).map(|(pid, _)| *pid)
    }
}

#[derive(Default)]
struct PendingTraffic {
    in_bytes: u64,
    out_bytes: u64,
    wan_in: u64,
    wan_out: u64,
    lan_in: u64,
    lan_out: u64,
}

pub fn run_processor(
    rx: Receiver<RawPacket>,
    tx: Sender<TrafficRecord>,
    shared: SharedState,
    blocked: SharedBlocked,
    procpaths: SharedProcPaths,
    ssid: SharedSsid,
) {
    let mut cache = ConnCache::new();
    let mut pending: HashMap<u32, PendingTraffic> = HashMap::new();
    let mut last_flush = Instant::now();
    let mut last_diag = Instant::now();

    let mut parse_ok = 0u64;
    let mut parse_fail = 0u64;
    let mut pid_ok = 0u64;
    let mut pid_fail = 0u64;
    let mut bcast_skipped = 0u64;

    let mut sys = System::new();
    sys.refresh_processes();
    let mut last_sys_refresh = Instant::now();

    let mut cached_ssid = String::from("Unknown");
    let mut last_ssid_refresh = Instant::now() - Duration::from_secs(10);

    loop {
        let raw = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(r) => r,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                flush(
                    &mut pending,
                    &mut sys,
                    &mut last_sys_refresh,
                    &shared,
                    &blocked,
                    &procpaths,
                );
                last_flush = Instant::now();
                if last_diag.elapsed() > Duration::from_secs(2) {
                    // With no packets arriving, this loop never reached the
                    // per-packet SSID refresh below, so the diag line kept
                    // printing "Initializing…" while the network thread had
                    // already resolved the SSID. Refresh it here too.
                    if last_ssid_refresh.elapsed() > Duration::from_millis(500) {
                        cached_ssid = ssid
                            .lock()
                            .map(|s| s.clone())
                            .ok()
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "Unknown".to_string());
                        last_ssid_refresh = Instant::now();
                    }
                    let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                    st.diag.pid_ok = pid_ok;
                    st.diag.pid_fail = pid_fail;
                    drop(st);
                    log(&format!(
                        "[Processor] parse OK={} FAIL={} | pid OK={} FAIL={} | bcast={} | cache={} | ssid={}",
                        parse_ok, parse_fail, pid_ok, pid_fail, bcast_skipped, cache.map.len(), cached_ssid
                    ));
                    last_diag = Instant::now();
                }
                continue;
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        };

        let parsed = if looks_like_raw_ip(&raw.data) {
            SlicedPacket::from_ip(&raw.data).ok()
        } else {
            None
        };
        let sliced = match parsed {
            Some(s) => {
                parse_ok += 1;
                s
            }
            None => match SlicedPacket::from_ethernet(&raw.data)
                .or_else(|_| SlicedPacket::from_ip(&raw.data))
            {
                Ok(s) => {
                    parse_ok += 1;
                    s
                }
                Err(_) => {
                    parse_fail += 1;
                    continue;
                }
            },
        };

        let (src_ip, dst_ip, ip_total_len) = match &sliced.ip {
            Some(etherparse::InternetSlice::Ipv4(ip)) => {
                let h = ip.to_header();
                (
                    IpAddr::V4(h.source.into()),
                    IpAddr::V4(h.destination.into()),
                    h.total_len() as u64,
                )
            }
            Some(etherparse::InternetSlice::Ipv6(ip, _)) => {
                let h = ip.to_header();
                (
                    IpAddr::V6(h.source.into()),
                    IpAddr::V6(h.destination.into()),
                    h.payload_length as u64 + 40,
                )
            }
            None => continue,
        };

        if is_broadcast_or_multicast(&dst_ip) || is_broadcast_or_multicast(&src_ip) {
            bcast_skipped += 1;
            continue;
        }

        let (src_port, dst_port, is_tcp, payload_len) = match &sliced.transport {
            Some(etherparse::TransportSlice::Tcp(t)) => (
                t.source_port(),
                t.destination_port(),
                true,
                sliced.payload.len(),
            ),
            Some(etherparse::TransportSlice::Udp(u)) => (
                u.source_port(),
                u.destination_port(),
                false,
                sliced.payload.len(),
            ),
            None => continue,
        };

        if payload_len == 0 {
            continue;
        }

        // Count the real IP datagram length (headers included), like
        // Task Manager and GlassWire do — not just the TCP/UDP payload.
        let pkt_bytes = ip_total_len.max(payload_len as u64);

        if last_ssid_refresh.elapsed() > Duration::from_millis(500) {
            cached_ssid = ssid
                .lock()
                .map(|s| s.clone())
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Unknown".to_string());
            last_ssid_refresh = Instant::now();
        }

        cache.refresh();
        let src_is_local = cache.local_ips.contains(&src_ip);
        let dst_is_local = cache.local_ips.contains(&dst_ip);

        // Resolve direction exactly once. The old code queried BOTH the
        // outbound and the inbound key for every packet, which is what
        // produced the ~50% pid_fail rate and double-counted traffic
        // whenever the local and remote ports happened to match.
        let resolved: Option<(u32, bool, IpAddr)> = if src_is_local && !dst_is_local {
            let key = FlowKey {
                local_ip: src_ip,
                local_port: src_port,
                remote_ip: dst_ip,
                remote_port: dst_port,
                is_tcp,
            };
            cache
                .lookup_exact_or_port(&key)
                .map(|pid| (pid, true, dst_ip))
        } else if dst_is_local && !src_is_local {
            let key = FlowKey {
                local_ip: dst_ip,
                local_port: dst_port,
                remote_ip: src_ip,
                remote_port: src_port,
                is_tcp,
            };
            cache
                .lookup_exact_or_port(&key)
                .map(|pid| (pid, false, src_ip))
        } else if !src_is_local && !dst_is_local {
            // Local IP not discovered yet — probe the exact 5-tuple only.
            let out_key = FlowKey {
                local_ip: src_ip,
                local_port: src_port,
                remote_ip: dst_ip,
                remote_port: dst_port,
                is_tcp,
            };
            if let Some(pid) = cache.lookup_exact_only(&out_key) {
                cache.local_ips.insert(src_ip);
                Some((pid, true, dst_ip))
            } else {
                let in_key = FlowKey {
                    local_ip: dst_ip,
                    local_port: dst_port,
                    remote_ip: src_ip,
                    remote_port: src_port,
                    is_tcp,
                };
                if let Some(pid) = cache.lookup_exact_only(&in_key) {
                    cache.local_ips.insert(dst_ip);
                    Some((pid, false, src_ip))
                } else {
                    None
                }
            }
        } else {
            // Loopback / same-host traffic: attribute once, as outbound.
            let key = FlowKey {
                local_ip: src_ip,
                local_port: src_port,
                remote_ip: dst_ip,
                remote_port: dst_port,
                is_tcp,
            };
            cache
                .lookup_exact_or_port(&key)
                .map(|pid| (pid, true, dst_ip))
        };

        match resolved {
            Some((pid, is_outbound, remote_ip)) => {
                pid_ok += 1;
                let lan = is_lan_ip(&remote_ip);
                let entry = pending.entry(pid).or_default();
                let (bi, bo) = if is_outbound {
                    entry.out_bytes += pkt_bytes;
                    if lan {
                        entry.lan_out += pkt_bytes;
                    } else {
                        entry.wan_out += pkt_bytes;
                    }
                    (0, pkt_bytes)
                } else {
                    entry.in_bytes += pkt_bytes;
                    if lan {
                        entry.lan_in += pkt_bytes;
                    } else {
                        entry.wan_in += pkt_bytes;
                    }
                    (pkt_bytes, 0)
                };

                let name = resolve_name(&mut sys, &mut last_sys_refresh, pid);
                let _ = tx.try_send(TrafficRecord {
                    timestamp: raw.timestamp,
                    pid,
                    process_name: name,
                    bytes_in: bi,
                    bytes_out: bo,
                    ssid: cached_ssid.clone(),
                });
            }
            None => {
                pid_fail += 1;
            }
        }

        if last_flush.elapsed() > Duration::from_millis(250) {
            flush(
                &mut pending,
                &mut sys,
                &mut last_sys_refresh,
                &shared,
                &blocked,
                &procpaths,
            );
            last_flush = Instant::now();
        }
    }
    flush(
        &mut pending,
        &mut sys,
        &mut last_sys_refresh,
        &shared,
        &blocked,
        &procpaths,
    );
}

fn flush(
    pending: &mut HashMap<u32, PendingTraffic>,
    sys: &mut System,
    last_sys_refresh: &mut Instant,
    shared: &SharedState,
    blocked: &SharedBlocked,
    procpaths: &SharedProcPaths,
) {
    if pending.is_empty() {
        return;
    }

    // Reuse one System instance instead of rebuilding it per flush.
    if last_sys_refresh.elapsed() > Duration::from_secs(2) {
        sys.refresh_processes();
        *last_sys_refresh = Instant::now();
    }

    let drained: Vec<(u32, PendingTraffic)> = pending.drain().collect();
    let mut new_paths_to_check: Vec<(u32, String, String)> = Vec::new();

    {
        let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
        for (pid, p) in drained {
            let entry = state
                .processes
                .entry(pid)
                .or_insert_with(|| ProcessLiveStats {
                    pid,
                    name: String::new(),
                    path: None,
                    total_bytes_in: 0,
                    total_bytes_out: 0,
                    last_bytes_in: 0,
                    last_bytes_out: 0,
                    rate_in: 0.0,
                    rate_out: 0.0,
                    blocked_out: false,
                    blocked_in: false,
                    rule_out: None,
                    rule_in: None,
                    last_seen: Instant::now(),
                });

            if entry.name.is_empty() {
                if let Some(proc_info) = sys.process(Pid::from_u32(pid)) {
                    entry.name = proc_info.name().to_string();
                    entry.path = proc_info.exe().map(|e| e.to_string_lossy().into_owned());
                } else {
                    entry.name = format!("PID:{}", pid);
                }
                if let Some(path) = &entry.path {
                    new_paths_to_check.push((pid, entry.name.clone(), path.clone()));
                }
            } else if let Some(proc_info) = sys.process(Pid::from_u32(pid)) {
                // Windows reuses pids. If this pid now belongs to a different
                // program, reset the entry instead of crediting the old app's
                // totals, path, block flags and icon to the new process.
                let live_name = proc_info.name().to_string();
                if !entry.name.eq_ignore_ascii_case(&live_name) {
                    entry.name = live_name;
                    entry.path = proc_info.exe().map(|e| e.to_string_lossy().into_owned());
                    entry.total_bytes_in = 0;
                    entry.total_bytes_out = 0;
                    entry.last_bytes_in = 0;
                    entry.last_bytes_out = 0;
                    entry.rate_in = 0.0;
                    entry.rate_out = 0.0;
                    entry.blocked_in = false;
                    entry.blocked_out = false;
                    entry.rule_in = None;
                    entry.rule_out = None;
                    crate::icons::forget_pid(pid);
                    if let Some(path) = &entry.path {
                        new_paths_to_check.push((pid, entry.name.clone(), path.clone()));
                    }
                }
            }

            if let Some(path) = &entry.path {
                crate::icons::request_icon(pid, path.clone());
            }

            entry.total_bytes_in += p.in_bytes;
            entry.total_bytes_out += p.out_bytes;
            entry.last_seen = Instant::now();

            state.total_bytes_in += p.in_bytes;
            state.total_bytes_out += p.out_bytes;
            state.wan_bytes_in += p.wan_in;
            state.wan_bytes_out += p.wan_out;
            state.lan_bytes_in += p.lan_in;
            state.lan_bytes_out += p.lan_out;
        }
    } // `state` lock dropped BEFORE touching `procpaths` / `blocked` — no deadlock.

    if !new_paths_to_check.is_empty() {
        {
            if let Ok(mut pp) = procpaths.lock() {
                for (_, name, path) in &new_paths_to_check {
                    pp.remember(name, path);
                }
            }
        }
        let mut block_statuses = Vec::new();
        {
            let b = blocked.lock().unwrap_or_else(|e| e.into_inner());
            for (pid, name, path) in &new_paths_to_check {
                block_statuses.push((*pid, name.clone(), b.lookup(path)));
            }
        }
        let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
        for (pid, name, b_opt) in block_statuses {
            if let Some(entry) = state.processes.get_mut(&pid) {
                if let Some(b) = b_opt {
                    if b.inbound.is_some() {
                        entry.blocked_in = true;
                        entry.rule_in = b.inbound;
                    }
                    if b.outbound.is_some() {
                        entry.blocked_out = true;
                        entry.rule_out = b.outbound;
                    }
                }
            }
            if !name.starts_with("PID:") && state.alerted_apps.insert(name.to_lowercase()) {
                state.push_event("new_app", &format!("{} connected", name));
            }
        }
    }
}

/// Raw sockets (SIO_RCVALL) deliver bare IPv4/IPv6 packets with no link-layer
/// header, while Npcap delivers Ethernet frames. Decide which parser to try
/// first from the leading nibble, validating the IPv4 total-length field so an
/// Ethernet frame whose first MAC byte happens to start with 0x4x is not
/// mistaken for an IP packet.
fn looks_like_raw_ip(data: &[u8]) -> bool {
    match data.first() {
        Some(b) if (b >> 4) == 4 => {
            if data.len() < 20 {
                return false;
            }
            let total = u16::from_be_bytes([data[2], data[3]]) as usize;
            total >= 20 && total <= data.len()
        }
        Some(b) if (b >> 4) == 6 => data.len() >= 40,
        _ => false,
    }
}

fn resolve_name(sys: &mut System, last_refresh: &mut Instant, pid: u32) -> String {
    if last_refresh.elapsed() > Duration::from_secs(2) {
        sys.refresh_processes();
        *last_refresh = Instant::now();
    }
    sys.process(Pid::from_u32(pid))
        .map(|p| p.name().to_string())
        .unwrap_or_else(|| format!("PID:{}", pid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DashboardState;
    use std::net::UdpSocket;
    use std::sync::{Arc, Mutex};

    #[test]
    fn lan_ip_classification() {
        assert!(is_lan_ip(&"192.168.1.10".parse().unwrap()));
        assert!(is_lan_ip(&"10.0.0.5".parse().unwrap()));
        assert!(is_lan_ip(&"172.16.4.1".parse().unwrap()));
        assert!(is_lan_ip(&"127.0.0.1".parse().unwrap()));
        assert!(is_lan_ip(&"100.64.0.1".parse().unwrap()));
        assert!(!is_lan_ip(&"8.8.8.8".parse().unwrap()));
        assert!(!is_lan_ip(&"1.1.1.1".parse().unwrap()));
    }

    #[test]
    fn raw_ip_vs_ethernet_detection() {
        let mut ip = vec![0u8; 20];
        ip[0] = 0x45;
        ip[3] = 20;
        assert!(looks_like_raw_ip(&ip));

        let eth = vec![0u8; 14];
        assert!(!looks_like_raw_ip(&eth));

        // Ethernet frame whose destination MAC starts with 0x45 must not be
        // mistaken for a raw IP packet (bogus total length > frame length).
        let odd = vec![0x45u8; 14];
        assert!(!looks_like_raw_ip(&odd));
    }

    fn build_ipv4_udp(src: [u8; 4], sport: u16, dst: [u8; 4], dport: u16, payload: &[u8]) -> Vec<u8> {
        let udp_len = 8 + payload.len();
        let total_len = 20 + udp_len;
        let mut pkt = Vec::with_capacity(total_len);
        pkt.push(0x45);
        pkt.push(0);
        pkt.extend_from_slice(&(total_len as u16).to_be_bytes());
        pkt.extend_from_slice(&[0, 0, 0, 0, 64, 17, 0, 0]);
        pkt.extend_from_slice(&src);
        pkt.extend_from_slice(&dst);
        pkt.extend_from_slice(&sport.to_be_bytes());
        pkt.extend_from_slice(&dport.to_be_bytes());
        pkt.extend_from_slice(&(udp_len as u16).to_be_bytes());
        pkt.extend_from_slice(&0u16.to_be_bytes());
        pkt.extend_from_slice(payload);
        pkt
    }

    #[test]
    fn processor_attributes_raw_udp_packet_to_socket_owner() {
        let sock = UdpSocket::bind("127.0.0.1:0").expect("bind udp socket");
        let local = sock.local_addr().expect("local addr");
        let my_pid = std::process::id();

        let (raw_tx, raw_rx) = crate::pipeline::raw_packet_queue();
        let (rec_tx, rec_rx) = crossbeam_channel::bounded::<TrafficRecord>(64);
        let shared: SharedState = Arc::new(Mutex::new(DashboardState::new()));
        let tmp = std::env::temp_dir();
        let blocked: SharedBlocked = Arc::new(Mutex::new(crate::blocked::BlockedStore::load(
            tmp.join(format!("gwrs-test-blocked-{}.json", my_pid)),
        )));
        let procpaths: SharedProcPaths = Arc::new(Mutex::new(crate::procpaths::ProcPathStore::load(
            tmp.join(format!("gwrs-test-procpaths-{}.json", my_pid)),
        )));
        let ssid: SharedSsid = Arc::new(Mutex::new("TestSSID".to_string()));

        let shared_bg = shared.clone();
        std::thread::spawn(move || {
            run_processor(raw_rx, rec_tx, shared_bg, blocked, procpaths, ssid);
        });

        let payload = b"hello-glasswire";
        let pkt = build_ipv4_udp([127, 0, 0, 1], local.port(), [8, 8, 8, 8], 53, payload);
        let expected_bytes = pkt.len() as u64;
        assert!(crate::pipeline::try_send_packet(
            &raw_tx,
            RawPacket { data: pkt, timestamp: 0 }
        ));

        let mut found = None;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(100));
            let st = shared.lock().unwrap();
            if let Some(p) = st.processes.get(&my_pid) {
                if p.total_bytes_out >= expected_bytes {
                    found = Some((p.total_bytes_out, p.total_bytes_in));
                    break;
                }
            }
        }
        let (out, inn) = found.expect("processor should attribute packet to current process");
        assert!(out >= expected_bytes);
        assert_eq!(inn, 0);

        // The record was also forwarded to storage with the resolved process name.
        let rec = rec_rx.try_recv().expect("traffic record forwarded");
        assert_eq!(rec.pid, my_pid);
        assert_eq!(rec.bytes_out, expected_bytes);
        assert_eq!(rec.bytes_in, 0);
        assert_eq!(rec.ssid, "TestSSID");
        assert!(!rec.process_name.is_empty());
        drop(sock);
    }
}
