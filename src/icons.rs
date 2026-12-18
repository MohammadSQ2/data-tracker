use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Mutex, OnceLock};

// By-pid cache — used by the Live view where we already know the pid.
static CACHE: OnceLock<Mutex<HashMap<u32, Option<String>>>> = OnceLock::new();
static PENDING: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
static TX: OnceLock<Mutex<mpsc::Sender<(u32, String)>>> = OnceLock::new();

// By-path cache — used by Quick Blocks, which persist across restarts and may
// reference executables that are no longer running. Extracting from the .exe
// file itself doesn't need the process to be alive.
static PATH_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
static PATH_PENDING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static PATH_TX: OnceLock<Mutex<mpsc::Sender<String>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<u32, Option<String>>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
fn pending() -> &'static Mutex<HashSet<u32>> {
    PENDING.get_or_init(|| Mutex::new(HashSet::new()))
}
fn path_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    PATH_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
fn path_pending() -> &'static Mutex<HashSet<String>> {
    PATH_PENDING.get_or_init(|| Mutex::new(HashSet::new()))
}

fn ensure_worker() {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(u32, String)>();
        std::thread::spawn(move || {
            for (pid, path) in rx {
                let icon = extract_icon(&path);
                cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(pid, icon);
                pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&pid);
            }
        });
        Mutex::new(tx)
    });
}

fn ensure_path_worker() {
    PATH_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for path in rx {
                let icon = extract_icon(&path);
                path_cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(path.clone(), icon);
                path_pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&path);
            }
        });
        Mutex::new(tx)
    });
}

pub fn get_cached(pid: u32) -> Option<String> {
    cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&pid)
        .cloned()
        .flatten()
}

pub fn get_cached_for_path(path: &str) -> Option<String> {
    path_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned()
        .flatten()
}

/// Drop a cached icon after its pid was reused by a different program.
pub fn forget_pid(pid: u32) {
    cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&pid);
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&pid);
}

pub fn request_icon(pid: u32, path: String) {
    if cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&pid)
    {
        return;
    }
    {
        let mut p = pending().lock().unwrap_or_else(|e| e.into_inner());
        if !p.insert(pid) {
            return;
        }
    }
    ensure_worker();
    if let Some(tx) = TX.get() {
        if let Ok(g) = tx.lock() {
            if g.send((pid, path)).is_err() {
                pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&pid);
            }
        }
    }
}

pub fn request_icon_for_path(path: String) {
    if path_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&path)
    {
        return;
    }
    {
        let mut p = path_pending().lock().unwrap_or_else(|e| e.into_inner());
        if !p.insert(path.clone()) {
            return;
        }
    }
    ensure_path_worker();
    if let Some(tx) = PATH_TX.get() {
        if let Ok(g) = tx.lock() {
            if g.send(path.clone()).is_err() {
                path_pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&path);
            }
        }
    }
}

#[cfg(windows)]
fn extract_icon(path: &str) -> Option<String> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    struct PsIconWorker {
        child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    }

    static WORKER: OnceLock<Mutex<Option<PsIconWorker>>> = OnceLock::new();

    if path.is_empty() || path.contains('\n') || path.contains('\r') {
        return None;
    }

    let mutex = WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());

    // Two attempts: the first may need to (re)spawn the worker, the second
    // handles a worker that died mid-request.
    for _attempt in 0..2 {
        if guard.is_none() {
            let ps_loop = r#"
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing -EA SilentlyContinue
while (($p = [Console]::In.ReadLine()) -ne $null) {
    try {
        $i = [System.Drawing.Icon]::ExtractAssociatedIcon($p)
        if ($i) {
            $b = $i.ToBitmap()
            $m = New-Object System.IO.MemoryStream
            $b.Save($m, [System.Drawing.Imaging.ImageFormat]::Png)
            $b64 = [Convert]::ToBase64String($m.ToArray())
            $m.Dispose(); $b.Dispose(); $i.Dispose()
            [Console]::Out.WriteLine("OK|" + $b64)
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
                    *guard = Some(PsIconWorker {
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
                    if let Some(b64) = trimmed.strip_prefix("OK|") {
                        return if b64.is_empty() {
                            None
                        } else {
                            Some(b64.to_string())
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
#[cfg(not(windows))]
fn extract_icon(_: &str) -> Option<String> {
    None
}
