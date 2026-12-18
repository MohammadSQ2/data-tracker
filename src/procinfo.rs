use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static VERSION_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
static VERSION_PENDING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static VERSION_TX: OnceLock<Mutex<mpsc::Sender<String>>> = OnceLock::new();

static SERVICES_CACHE: OnceLock<Mutex<(HashMap<u32, Vec<String>>, Instant)>> = OnceLock::new();
static PORTS_CACHE: OnceLock<Mutex<(HashMap<u32, Vec<(u16, String)>>, Instant)>> = OnceLock::new();

fn version_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    VERSION_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
fn version_pending() -> &'static Mutex<HashSet<String>> {
    VERSION_PENDING.get_or_init(|| Mutex::new(HashSet::new()))
}
fn services_cache() -> &'static Mutex<(HashMap<u32, Vec<String>>, Instant)> {
    SERVICES_CACHE
        .get_or_init(|| Mutex::new((HashMap::new(), Instant::now() - Duration::from_secs(3600))))
}
fn ports_cache() -> &'static Mutex<(HashMap<u32, Vec<(u16, String)>>, Instant)> {
    PORTS_CACHE
        .get_or_init(|| Mutex::new((HashMap::new(), Instant::now() - Duration::from_secs(3600))))
}

fn ensure_worker() {
    VERSION_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for path in rx {
                let v = extract_version(&path);
                version_cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(path.clone(), v);
                version_pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&path);
            }
        });
        Mutex::new(tx)
    });
}

pub fn get_version(path: &str) -> Option<String> {
    version_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned()
        .flatten()
}

pub fn request_version(path: String) {
    if path.is_empty() {
        return;
    }
    if version_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&path)
    {
        return;
    }
    {
        let mut p = version_pending().lock().unwrap_or_else(|e| e.into_inner());
        if !p.insert(path.clone()) {
            return;
        }
    }
    ensure_worker();
    if let Some(tx) = VERSION_TX.get() {
        if let Ok(g) = tx.lock() {
            if g.send(path.clone()).is_err() {
                version_pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&path);
            }
        }
    }
}

fn extract_version(path: &str) -> Option<String> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    struct PsVerWorker {
        child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    }

    static WORKER: OnceLock<Mutex<Option<PsVerWorker>>> = OnceLock::new();

    if path.is_empty() || path.contains('\n') || path.contains('\r') {
        return None;
    }

    let mutex = WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());

    for _attempt in 0..2 {
        if guard.is_none() {
            let ps_loop = r#"
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
while (($p = [Console]::In.ReadLine()) -ne $null) {
    try {
        $v = (Get-Item -LiteralPath $p -EA Stop).VersionInfo.FileVersion
        if ($v) {
            [Console]::Out.WriteLine("OK|" + ($v -replace "[\r\n]"," "))
        } else {
            [Console]::Out.WriteLine("NONE")
        }
    } catch {
        [Console]::Out.WriteLine("NONE")
    }
    [Console]::Out.Flush()
}
"#;
            if let Ok(mut child) = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    ps_loop,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) {
                    *guard = Some(PsVerWorker {
                        child,
                        stdin,
                        stdout: BufReader::new(stdout),
                    });
                }
            }
        }

        if let Some(w) = guard.as_mut() {
            if writeln!(w.stdin, "{}", path).is_ok() && w.stdin.flush().is_ok() {
                let mut line = String::new();
                if w.stdout.read_line(&mut line).is_ok() && !line.is_empty() {
                    let trimmed = line.trim();
                    if let Some(ver) = trimmed.strip_prefix("OK|") {
                        return if ver.is_empty() {
                            None
                        } else {
                            Some(ver.to_string())
                        };
                    }
                    return None;
                }
            }
            let _ = w.child.kill();
            *guard = None;
        }
    }
    None
}

/// Single batch lookup of all services for all PIDs. Cache 30s.
pub fn get_all_services(pids: &[u32]) -> HashMap<u32, Vec<String>> {
    let snapshot: Option<HashMap<u32, Vec<String>>> = {
        let c = services_cache().lock().unwrap_or_else(|e| e.into_inner());
        if c.1.elapsed() < Duration::from_secs(30) {
            Some(c.0.clone())
        } else {
            None
        }
    };

    let all = match snapshot {
        Some(m) => m,
        None => {
            let fresh = extract_all_services();
            let mut c = services_cache().lock().unwrap_or_else(|e| e.into_inner());
            *c = (fresh.clone(), Instant::now());
            fresh
        }
    };

    let mut result = HashMap::with_capacity(pids.len());
    for &pid in pids {
        result.insert(pid, all.get(&pid).cloned().unwrap_or_default());
    }
    result
}

fn extract_all_services() -> HashMap<u32, Vec<String>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut result = HashMap::new();
    let out = std::process::Command::new("tasklist")
        .args(["/svc", "/fo", "csv", "/nh"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok();
    let Some(out) = out else { return result };
    if !out.status.success() {
        return result;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        if let Some((pid, services)) = parse_tasklist_line(line) {
            if !services.is_empty() {
                result.insert(pid, services);
            }
        }
    }
    result
}

fn parse_tasklist_line(line: &str) -> Option<(u32, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let mut parts = line.splitn(3, ',');
    let _name = parts.next()?.trim().trim_matches('"');
    let pid_str = parts.next()?.trim().trim_matches('"');
    let pid: u32 = pid_str.parse().ok()?;
    let svc_raw = parts.next()?.trim().trim_matches('"');
    if svc_raw.is_empty() || svc_raw == "N/A" {
        return Some((pid, vec![]));
    }
    let services: Vec<String> = svc_raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "N/A")
        .collect();
    Some((pid, services))
}

/// Single batch lookup of ports for all PIDs. Cache 5s.
pub fn get_ports_for_pids(pids: &[u32]) -> HashMap<u32, Vec<(u16, String)>> {
    let snapshot: Option<HashMap<u32, Vec<(u16, String)>>> = {
        let c = ports_cache().lock().unwrap_or_else(|e| e.into_inner());
        if c.1.elapsed() < Duration::from_secs(5) {
            Some(c.0.clone())
        } else {
            None
        }
    };

    let all = match snapshot {
        Some(m) => m,
        None => {
            let fresh = extract_all_ports(pids);
            let mut c = ports_cache().lock().unwrap_or_else(|e| e.into_inner());
            *c = (fresh.clone(), Instant::now());
            fresh
        }
    };

    let mut result = HashMap::with_capacity(pids.len());
    for &pid in pids {
        result.insert(pid, all.get(&pid).cloned().unwrap_or_default());
    }
    result
}

fn extract_all_ports(pids: &[u32]) -> HashMap<u32, Vec<(u16, String)>> {
    use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo};
    let pid_set: HashSet<u32> = pids.iter().copied().collect();
    let mut result: HashMap<u32, Vec<(u16, String)>> = HashMap::new();
    let af = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let proto = ProtocolFlags::TCP | ProtocolFlags::UDP;
    if let Ok(sockets) = get_sockets_info(af, proto) {
        for si in sockets {
            let (local_port, proto_label) = match &si.protocol_socket_info {
                ProtocolSocketInfo::Tcp(t) => (t.local_port, "TCP"),
                ProtocolSocketInfo::Udp(u) => (u.local_port, "UDP"),
            };
            for pid in &si.associated_pids {
                if !pid_set.contains(pid) {
                    continue;
                }
                result
                    .entry(*pid)
                    .or_default()
                    .push((local_port, proto_label.to_string()));
            }
        }
    }
    for v in result.values_mut() {
        v.sort();
        v.dedup();
    }
    result
}

pub fn get_services(pid: u32) -> Vec<String> {
    if pid == 0 {
        return vec![];
    }
    get_all_services(&[pid]).remove(&pid).unwrap_or_default()
}

pub fn get_ports(pid: u32) -> Vec<(u16, String)> {
    if pid == 0 {
        return vec![];
    }
    get_ports_for_pids(&[pid]).remove(&pid).unwrap_or_default()
}

#[derive(serde::Serialize, Clone)]
pub struct ConnectionEntry {
    pub proto: String,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_ip: String,
    pub remote_port: u16,
    pub state: String,
}

/// Live remote endpoints for one process, for the detail modal.
pub fn get_active_connections(pid: u32) -> Vec<ConnectionEntry> {
    use netstat2::{get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo};
    if pid == 0 {
        return vec![];
    }
    let mut conns = Vec::new();
    let af = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let proto = ProtocolFlags::TCP | ProtocolFlags::UDP;
    if let Ok(sockets) = get_sockets_info(af, proto) {
        for si in sockets {
            if !si.associated_pids.contains(&pid) {
                continue;
            }
            match si.protocol_socket_info {
                ProtocolSocketInfo::Tcp(t) => {
                    conns.push(ConnectionEntry {
                        proto: "TCP".to_string(),
                        local_ip: t.local_addr.to_string(),
                        local_port: t.local_port,
                        remote_ip: t.remote_addr.to_string(),
                        remote_port: t.remote_port,
                        state: format!("{:?}", t.state),
                    });
                }
                ProtocolSocketInfo::Udp(u) => {
                    conns.push(ConnectionEntry {
                        proto: "UDP".to_string(),
                        local_ip: u.local_addr.to_string(),
                        local_port: u.local_port,
                        remote_ip: "*".to_string(),
                        remote_port: 0,
                        state: "Open".to_string(),
                    });
                }
            }
        }
    }
    conns.truncate(50);
    conns
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct LiveSocket {
    pub pid: u32,
    pub name: String,
    pub proto: String,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_ip: String,
    pub remote_port: u16,
    pub state: String,
}

/// Every socket currently owned by a process, for the Connections view.
/// Stale TIME_WAIT entries and kernel-only (PID 0) TCP rows are skipped.
pub fn get_all_sockets(names: &HashMap<u32, String>) -> Vec<LiveSocket> {
    use netstat2::{
        get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState,
    };
    let mut out = Vec::new();
    let af = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let proto = ProtocolFlags::TCP | ProtocolFlags::UDP;
    if let Ok(sockets) = get_sockets_info(af, proto) {
        for si in sockets {
            let pid = si.associated_pids.first().copied().unwrap_or(0);
            let name = names
                .get(&pid)
                .cloned()
                .unwrap_or_else(|| format!("PID {pid}"));
            match si.protocol_socket_info {
                ProtocolSocketInfo::Tcp(t) => {
                    if t.state == TcpState::TimeWait || pid == 0 {
                        continue;
                    }
                    out.push(LiveSocket {
                        pid,
                        name,
                        proto: "TCP".to_string(),
                        local_ip: t.local_addr.to_string(),
                        local_port: t.local_port,
                        remote_ip: t.remote_addr.to_string(),
                        remote_port: t.remote_port,
                        state: format!("{:?}", t.state),
                    });
                }
                ProtocolSocketInfo::Udp(u) => {
                    out.push(LiveSocket {
                        pid,
                        name,
                        proto: "UDP".to_string(),
                        local_ip: u.local_addr.to_string(),
                        local_port: u.local_port,
                        remote_ip: "*".to_string(),
                        remote_port: 0,
                        state: "Open".to_string(),
                    });
                }
            }
        }
    }
    out
}

static PROC_NAMES_CACHE: OnceLock<Mutex<(HashMap<u32, String>, Instant)>> = OnceLock::new();

/// pid -> process name map refreshed at most every 5 s (sysinfo walk is slow).
pub fn cached_process_names() -> HashMap<u32, String> {
    let cache = PROC_NAMES_CACHE.get_or_init(|| {
        Mutex::new((
            HashMap::new(),
            Instant::now() - Duration::from_secs(3600),
        ))
    });
    let mut g = cache.lock().unwrap_or_else(|e| e.into_inner());
    if g.0.is_empty() || g.1.elapsed() > Duration::from_secs(5) {
        let mut sys = sysinfo::System::new();
        sys.refresh_processes();
        let mut map = HashMap::new();
        for (pid, p) in sys.processes() {
            map.insert(pid.as_u32(), p.name().to_string());
        }
        *g = (map, Instant::now());
    }
    g.0.clone()
}

pub fn open_file_location(path: &str) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    std::process::Command::new("explorer")
        .args(["/select,", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

pub fn is_glasswire_component(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.contains("glasswire-rs")
}

/// Hard-protected processes that must NEVER be blocked.
/// Enforced at API level (block_process, bulk_action, cleanup) and
/// auto-purged from blocked.json on startup.
pub fn is_hard_protected(path: &str, name: &str) -> bool {
    let lower_path = path.to_lowercase();
    let lower_name = name.to_lowercase();
    if lower_name == "msmpeng.exe" {
        return true;
    }
    if lower_path.contains("\\windows defender\\") {
        return true;
    }
    if matches!(
        lower_name.as_str(),
        "system" | "idle" | "registry" | "memory compression" | "secure system"
    ) {
        return true;
    }
    if matches!(
        lower_name.as_str(),
        "lsass.exe" | "csrss.exe" | "wininit.exe" | "winlogon.exe" | "services.exe" | "smss.exe"
    ) {
        return true;
    }
    if is_glasswire_component(path) {
        return true;
    }
    false
}

pub fn protected_reason(path: &str, name: &str) -> Option<&'static str> {
    let lower_path = path.to_lowercase();
    let lower_name = name.to_lowercase();
    if lower_name == "msmpeng.exe" || lower_path.contains("\\windows defender\\") {
        return Some("Windows Defender is protected. Blocking it may expose your PC to threats.");
    }
    if matches!(
        lower_name.as_str(),
        "system" | "idle" | "registry" | "memory compression" | "secure system"
    ) {
        return Some("This is a core Windows process and cannot be blocked.");
    }
    if lower_name == "svchost.exe" {
        return Some(
            "svchost.exe hosts critical system services. Blocking it may break your network.",
        );
    }
    if matches!(
        lower_name.as_str(),
        "lsass.exe" | "csrss.exe" | "wininit.exe" | "winlogon.exe" | "services.exe" | "smss.exe"
    ) {
        return Some("This is a critical Windows process. Blocking it may crash your system.");
    }
    None
}
