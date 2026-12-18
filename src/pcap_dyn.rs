// src/pcap_dyn.rs
//
// Dynamic (runtime) binding to Npcap / WinPcap.
//
// Why this exists:
//   The `pcap` crate declares `#[link(name = "wpcap")]` on its Windows extern
//   block, which makes wpcap.dll a HARD import. Windows' loader resolves hard
//   imports before a single line of main() runs, so on a machine without Npcap
//   the process dies immediately with STATUS_DLL_NOT_FOUND (0xC0000135) and
//   never writes a log or shows a window.
//
//   This module loads wpcap.dll with LoadLibraryA at runtime instead. If Npcap
//   is missing the app still starts, the UI still works, and capture simply
//   reports "unavailable" until Npcap is installed — no reinstall of the app.
//
// We only need a handful of entry points, so a hand-written binding is smaller
// and far more predictable than wrapping the whole pcap crate.

#![cfg(windows)]

use std::ffi::{c_char, c_int, c_uchar, c_uint, c_void, CStr, CString};
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

// ---------------------------------------------------------------------------
// Raw FFI types (mirrors pcap.h)
// ---------------------------------------------------------------------------

pub type PcapT = c_void;

#[repr(C)]
pub struct PcapPkthdr {
    pub ts: Timeval,
    pub caplen: c_uint,
    pub len: c_uint,
}

#[repr(C)]
pub struct Timeval {
    pub tv_sec: i64,
    pub tv_usec: i64,
}

#[repr(C)]
pub struct PcapIf {
    pub next: *mut PcapIf,
    pub name: *mut c_char,
    pub description: *mut c_char,
    pub addresses: *mut c_void,
    pub flags: c_uint,
}

pub const PCAP_ERRBUF_SIZE: usize = 256;

// ---------------------------------------------------------------------------
// Resolved function table
// ---------------------------------------------------------------------------

struct PcapApi {
    pcap_findalldevs: unsafe extern "C" fn(*mut *mut PcapIf, *mut c_char) -> c_int,
    pcap_freealldevs: unsafe extern "C" fn(*mut PcapIf),
    pcap_create: unsafe extern "C" fn(*const c_char, *mut c_char) -> *mut PcapT,
    pcap_set_snaplen: unsafe extern "C" fn(*mut PcapT, c_int) -> c_int,
    pcap_set_promisc: unsafe extern "C" fn(*mut PcapT, c_int) -> c_int,
    pcap_set_timeout: unsafe extern "C" fn(*mut PcapT, c_int) -> c_int,
    pcap_set_immediate_mode: Option<unsafe extern "C" fn(*mut PcapT, c_int) -> c_int>,
    pcap_setmintocopy: Option<unsafe extern "C" fn(*mut PcapT, c_int) -> c_int>,
    pcap_activate: unsafe extern "C" fn(*mut PcapT) -> c_int,
    pcap_close: unsafe extern "C" fn(*mut PcapT),
    pcap_next_ex:
        unsafe extern "C" fn(*mut PcapT, *mut *mut PcapPkthdr, *mut *const c_uchar) -> c_int,
    pcap_geterr: unsafe extern "C" fn(*mut PcapT) -> *mut c_char,
    pcap_statustostr: Option<unsafe extern "C" fn(c_int) -> *const c_char>,
}

// SAFETY: the function pointers are plain code addresses resolved once from a
// module that stays loaded for the lifetime of the process.
unsafe impl Send for PcapApi {}
unsafe impl Sync for PcapApi {}

static API: OnceLock<Option<PcapApi>> = OnceLock::new();

/// Paths probed, in order. Npcap 1.x installs into System32\Npcap; older
/// WinPcap put wpcap.dll straight into System32. Bare names let Windows search
/// the standard directories too.
const DLL_CANDIDATES: &[&str] = &[
    r"C:\Windows\System32\Npcap\wpcap.dll",
    r"C:\Windows\SysWOW64\Npcap\wpcap.dll",
    "wpcap.dll",
    r"C:\Windows\System32\wpcap.dll",
];

fn load_api() -> Option<PcapApi> {
    unsafe {
        let mut module: isize = 0;
        for cand in DLL_CANDIDATES {
            let Ok(c) = CString::new(*cand) else { continue };
            let h = LoadLibraryA(c.as_ptr() as *const u8);
            if h != 0 {
                module = h;
                break;
            }
        }
        if module == 0 {
            return None;
        }

        // Resolve one symbol; None if absent.
        // windows-sys 0.52 models FARPROC as Option<extern fn() -> isize>.
        let get = |name: &str| -> Option<isize> {
            let c = CString::new(name).ok()?;
            GetProcAddress(module, c.as_ptr() as *const u8).map(|f| f as usize as isize)
        };
        // Resolve one required symbol.
        macro_rules! req {
            ($name:literal) => {
                get($name)?
            };
        }
        // Resolve one optional symbol.
        macro_rules! opt {
            ($name:literal) => {
                get($name).map(|p| std::mem::transmute::<isize, _>(p))
            };
        }

        Some(PcapApi {
            pcap_findalldevs: std::mem::transmute::<isize, _>(req!("pcap_findalldevs")),
            pcap_freealldevs: std::mem::transmute::<isize, _>(req!("pcap_freealldevs")),
            pcap_create: std::mem::transmute::<isize, _>(req!("pcap_create")),
            pcap_set_snaplen: std::mem::transmute::<isize, _>(req!("pcap_set_snaplen")),
            pcap_set_promisc: std::mem::transmute::<isize, _>(req!("pcap_set_promisc")),
            pcap_set_timeout: std::mem::transmute::<isize, _>(req!("pcap_set_timeout")),
            pcap_set_immediate_mode: opt!("pcap_set_immediate_mode"),
            pcap_setmintocopy: opt!("pcap_setmintocopy"),
            pcap_activate: std::mem::transmute::<isize, _>(req!("pcap_activate")),
            pcap_close: std::mem::transmute::<isize, _>(req!("pcap_close")),
            pcap_next_ex: std::mem::transmute::<isize, _>(req!("pcap_next_ex")),
            pcap_geterr: std::mem::transmute::<isize, _>(req!("pcap_geterr")),
            pcap_statustostr: opt!("pcap_statustostr"),
        })
    }
}

fn api() -> Option<&'static PcapApi> {
    API.get_or_init(load_api).as_ref()
}

/// True when wpcap.dll was found and every required symbol resolved.
pub fn is_available() -> bool {
    api().is_some()
}

/// Human-readable reason capture is unavailable, for logs and the UI.
pub fn unavailable_reason() -> &'static str {
    "Npcap not found. Install it from https://npcap.com/dist/npcap-1.90.exe \
     (enable 'WinPcap API-compatible Mode'), then restart the app."
}

// ---------------------------------------------------------------------------
// Safe-ish wrappers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub name: String,
    pub description: String,
}

pub fn list_devices() -> Result<Vec<DeviceInfo>, String> {
    let api = api().ok_or_else(|| unavailable_reason().to_string())?;
    unsafe {
        let mut alldevs: *mut PcapIf = std::ptr::null_mut();
        let mut errbuf = [0 as c_char; PCAP_ERRBUF_SIZE];
        if (api.pcap_findalldevs)(&mut alldevs, errbuf.as_mut_ptr()) != 0 {
            let msg = CStr::from_ptr(errbuf.as_ptr())
                .to_string_lossy()
                .to_string();
            return Err(format!("pcap_findalldevs failed: {msg}"));
        }
        if alldevs.is_null() {
            return Ok(Vec::new());
        }

        let mut out = Vec::new();
        let mut cur = alldevs;
        while !cur.is_null() {
            let node = &*cur;
            let name = if node.name.is_null() {
                String::new()
            } else {
                CStr::from_ptr(node.name).to_string_lossy().to_string()
            };
            let description = if node.description.is_null() {
                String::new()
            } else {
                CStr::from_ptr(node.description)
                    .to_string_lossy()
                    .to_string()
            };
            if !name.is_empty() {
                out.push(DeviceInfo { name, description });
            }
            cur = node.next;
        }
        (api.pcap_freealldevs)(alldevs);
        Ok(out)
    }
}

/// A live capture handle. Dropping it closes the pcap handle.
pub struct Capture {
    handle: *mut PcapT,
    api: &'static PcapApi,
}

// The handle is only touched from the capture thread, but the struct is moved
// into that thread, so Send is required.
unsafe impl Send for Capture {}

#[derive(Debug)]
pub enum CaptureError {
    Timeout,
    Fatal(String),
    Unavailable(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::Timeout => write!(f, "timeout"),
            CaptureError::Fatal(s) => write!(f, "{s}"),
            CaptureError::Unavailable(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for CaptureError {}

impl Capture {
    /// Equivalent of pcap crate's
    /// `Capture::from_device(dev)?.promisc(true).snaplen(n).timeout(ms).immediate_mode(true).open()`.
    pub fn open(
        device_name: &str,
        snaplen: i32,
        promisc: bool,
        timeout_ms: i32,
        immediate: bool,
    ) -> Result<Capture, CaptureError> {
        let api = api().ok_or_else(|| CaptureError::Unavailable(unavailable_reason().into()))?;
        let cname = CString::new(device_name)
            .map_err(|_| CaptureError::Fatal("device name contains NUL".into()))?;

        unsafe {
            let mut errbuf = [0 as c_char; PCAP_ERRBUF_SIZE];
            let handle = (api.pcap_create)(cname.as_ptr(), errbuf.as_mut_ptr());
            if handle.is_null() {
                let msg = CStr::from_ptr(errbuf.as_ptr())
                    .to_string_lossy()
                    .to_string();
                return Err(CaptureError::Fatal(format!("pcap_create failed: {msg}")));
            }

            let fail = |h: *mut PcapT, api: &PcapApi, what: &str| -> CaptureError {
                let msg = (api.pcap_geterr)(h);
                let s = if msg.is_null() {
                    "unknown error".to_string()
                } else {
                    CStr::from_ptr(msg).to_string_lossy().to_string()
                };
                CaptureError::Fatal(format!("{what}: {s}"))
            };

            if (api.pcap_set_snaplen)(handle, snaplen) != 0 {
                let e = fail(handle, api, "pcap_set_snaplen");
                (api.pcap_close)(handle);
                return Err(e);
            }
            if (api.pcap_set_promisc)(handle, i32::from(promisc)) != 0 {
                let e = fail(handle, api, "pcap_set_promisc");
                (api.pcap_close)(handle);
                return Err(e);
            }
            if (api.pcap_set_timeout)(handle, timeout_ms) != 0 {
                let e = fail(handle, api, "pcap_set_timeout");
                (api.pcap_close)(handle);
                return Err(e);
            }
            if immediate {
                // Npcap >= 1.x has pcap_set_immediate_mode; WinPcap only has
                // pcap_setmintocopy. Prefer the former, fall back to the latter.
                if let Some(f) = api.pcap_set_immediate_mode {
                    let _ = f(handle, 1);
                } else if let Some(f) = api.pcap_setmintocopy {
                    let _ = f(handle, 0);
                }
            }

            let rc = (api.pcap_activate)(handle);
            if rc < 0 {
                let msg = (api.pcap_geterr)(handle);
                let s = if msg.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(msg).to_string_lossy().to_string()
                };
                let name = api
                    .pcap_statustostr
                    .map(|f| {
                        let p = f(rc);
                        if p.is_null() {
                            String::new()
                        } else {
                            CStr::from_ptr(p).to_string_lossy().to_string()
                        }
                    })
                    .unwrap_or_default();
                (api.pcap_close)(handle);
                return Err(CaptureError::Fatal(if s.is_empty() {
                    format!("pcap_activate failed ({rc}) {name}")
                } else {
                    format!("pcap_activate failed ({rc}) {name}: {s}")
                }));
            }

            Ok(Capture { handle, api })
        }
    }

    /// Blocks up to the configured timeout. Returns a slice valid until the
    /// next call.
    pub fn next_packet(&mut self) -> Result<&[u8], CaptureError> {
        unsafe {
            let mut hdr: *mut PcapPkthdr = std::ptr::null_mut();
            let mut data: *const c_uchar = std::ptr::null();
            let rc = (self.api.pcap_next_ex)(self.handle, &mut hdr, &mut data);
            match rc {
                1 => {
                    if hdr.is_null() || data.is_null() {
                        return Err(CaptureError::Fatal("null packet".into()));
                    }
                    let caplen = (*hdr).caplen as usize;
                    Ok(std::slice::from_raw_parts(data, caplen))
                }
                0 => Err(CaptureError::Timeout),
                -1 => {
                    let msg = (self.api.pcap_geterr)(self.handle);
                    let s = if msg.is_null() {
                        "read error".to_string()
                    } else {
                        CStr::from_ptr(msg).to_string_lossy().to_string()
                    };
                    Err(CaptureError::Fatal(s))
                }
                -2 => Err(CaptureError::Fatal("end of capture".into())),
                other => Err(CaptureError::Fatal(format!(
                    "pcap_next_ex returned {other}"
                ))),
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.api.pcap_close)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}
