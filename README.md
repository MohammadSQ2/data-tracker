<div align="center">

<img src="icons/icon.ico" width="88" alt="Data Tracker" />

# Data Tracker

**Real-time network traffic monitor, per-app bandwidth accounting and Windows Firewall manager — in one portable desktop app.**

[![Rust](https://img.shields.io/badge/Rust-1.100%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2.12-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?logo=windows&logoColor=white)](#requirements)
[![Capture](https://img.shields.io/badge/Npcap-optional-22c55e)](#how-capture-works)
[![UI](https://img.shields.io/badge/UI-HTML%20%C2%B7%20Canvas%20%C2%B7%20No%20framework-0ea5e9)](#project-structure)
[![Size](https://img.shields.io/badge/exe-13.1%20MB-8b5cf6)](#download)
[![Release](https://img.shields.io/github/v/release/MohammadSQ2/data-tracker?label=release&color=22c55e)](https://github.com/MohammadSQ2/data-tracker/releases/latest)

[**English**](#english) · [**فارسی**](#فارسی)

</div>

---

## Screenshots / تصاویر

| Traffic Monitor | Protect |
| :---: | :---: |
| ![Traffic Monitor](docs/screenshots/01-traffic-monitor.png) | ![Protect](docs/screenshots/02-protect.png) |
| **History — Daily calendar & Wi-Fi profiles** | **Firewall rules** |
| ![History](docs/screenshots/03-history.png) | ![Firewall](docs/screenshots/04-firewall.png) |
| **Connections** | **LAN devices** |
| ![Connections](docs/screenshots/05-connections.png) | ![Network](docs/screenshots/06-network.png) |
| **Dark theme** | **Mini graph (always on top)** |
| ![Dark theme](docs/screenshots/07-dark-theme.png) | ![Mini graph](docs/screenshots/08-mini-graph.png) |

---

<a id="english"></a>

## English

**Data Tracker** is a native Windows desktop application that shows you where every byte goes. It captures network traffic in real time, attributes it to the exact process that sent or received it, keeps a permanent per-app / per-day / per-Wi-Fi accounting in a local SQLite database, and lets you block any application's inbound or outbound traffic with one switch.

Built in **Rust** with **Tauri 2** (WebView2 front-end, no Node.js toolchain required), it ships as a single portable `.exe` — no installer, no service, no background daemon beyond itself.

### ✨ Features

- **📈 Live traffic graph** — animated download/upload chart, hover for exact values, drag to zoom into any window, click to reset.
- **🧮 Per-app accounting** — every process with session totals, period totals and live rates. Search, sort, open the file location, or end the process right from the list.
- **🛡 Protect** — per-app **inbound / outbound** block toggles, manual rules, profiles (*Default / Home / Office …*), IP blocklist, bulk actions and a one-click **Block All** mode.
- **🕘 History** — daily calendar of recorded traffic, Wi-Fi network profiles per day, per-app share bars, and an hourly graph for any app on any day. Monthly and yearly summaries included.
- **🔥 Firewall view** — every Windows Firewall rule the app created (`DT-*`), filtered by category and direction, removable in place.
- **🔌 Connections** — live TCP/UDP sockets with process attribution, local/remote endpoint and state.
- **🌐 Network** — local devices discovered from the ARP table (IP, MAC, vendor).
- **📶 Wi-Fi / SSID tracking** — traffic is recorded per network name, so you can see which traffic happened on which network.
- **📊 Quotas & alerts** — daily/monthly data quotas with threshold alerts and optional e-mail notifications (SMTP) ; per-app **QoS** priority / upload limits via Windows QoS policies.
- **🪟 Tray + mini graph** — closing a window only hides it; the tray keeps capture and firewall rules alive. A small always-on-top **Mini Graph** window shows live speed and today's total.
- **🧹 Cleanup** — removes uninstalled or long-inactive apps from your lists (configurable), with a persistent cleanup log.
- **🚀 Autostart** — optional scheduled task (`--autostart` starts hidden to tray) managed from Settings.
- **🔐 Self-elevation** — asks for Administrator via UAC when launched without it.
- **💾 100 % local** — all state lives next to the executable.

### ⬇️ Download

Grab the ready-to-run portable binary from the repository:

```
dist/glasswire-rs.exe
```

**Or download the packaged release** (executable + full source in one archive):

[![Download](https://img.shields.io/badge/Download-Data--Tracker--v0.1.0-22c55e?style=for-the-badge&logo=github)](https://github.com/MohammadSQ2/data-tracker/releases/latest)

- `Data-Tracker-v0.1.0-windows-x64.zip` — source tree + `dist/glasswire-rs.exe`
- `glasswire-rs.exe` — the standalone portable executable

- Windows 10 / 11 **x64**, run **as Administrator** (the app will offer to elevate itself).
- **WebView2 Runtime** is required (pre-installed on Windows 11 and current Windows 10).
- **Npcap is optional** — see [How capture works](#how-capture-works).

### 🚀 Quick start

1. Download `glasswire-rs.exe` (or build it below).
2. Double-click it, accept the UAC prompt.
3. Watch **Traffic Monitor** fill up, then switch to **Protect** to block an app's inbound or outbound traffic with one switch.
4. Close the window to send it to the tray; use the tray menu → **Quit** to really exit.

### 🛠 Build from source

**Prerequisites**

| Requirement | Notes |
| --- | --- |
| Rust (stable, `x86_64-pc-windows-msvc`) | https://rustup.rs |
| Visual Studio Build Tools with the **C++** workload (MSVC + Windows SDK) | VS 2022 / 2026 Community or Enterprise works |
| WebView2 Runtime | already present on Windows 10/11 |

No Node.js and no `tauri-cli` are needed — the front-end is plain HTML/CSS/JS embedded into the binary.

**Build**

```powershell
# In a VS Developer PowerShell (or use build.cmd — it sets the environment itself)
cargo build --release
```

or simply:

```powershell
cmd /c build.cmd
```

The output is `target\release\glasswire-rs.exe` — a single self-contained executable. The first build downloads crates and takes a few minutes; incremental builds take seconds.

**Remove the 24 h warm-up wait (optional behaviour note)**

At the default *24 Hours* graph range the history buckets are 120 s wide, so a brand-new `traffic.db` needs two buckets before a historical line exists. Until then the chart feeds itself from the live 1-second buffer, so traffic appears within the first second.

### 🔍 How capture works

1. **Npcap**, when installed, is used first (`wpcap.dll` is loaded **dynamically at runtime** — the app never hard-links it, so a machine without Npcap still starts normally).
2. **Windows raw sockets** otherwise: the app opens one `SOCK_RAW` socket per local IPv4 address and enables `SIO_RCVALL`, receiving every IPv4 packet without installing any driver. This is the default on machines without Npcap and needs Administrator rights.

In both cases packets are parsed (`etherparse`), matched to the owning process (port → PID lookup + path cache), split into WAN/LAN and written to SQLite by a bounded multi-stage pipeline so capture never blocks on the database.

### 🗂 Files the app creates (next to the exe)

| File | Purpose |
| --- | --- |
| `traffic.db` (+ `-wal`, `-shm`) | SQLite traffic history (per timestamp, pid, app, bytes, SSID) |
| `settings.json` | theme, units, graph scale, cleanup options |
| `rules.json` | manual firewall rules, profiles, cleanup log |
| `blocked.json` | persistent quick-block entries (re-applied on start) |
| `procpaths.json` | process-name → path cache |
| `qos.json` | per-app QoS / upload-limit policies |
| `quota_alerts.json` | quota alert de-duplication state |
| `glasswire-rs.log` | diagnostic log |

### 🧱 Project structure

```text
├─ src/
│  ├─ main.rs          app bootstrap, tray, elevation, background threads, window fitting
│  ├─ capture.rs       Npcap capture loop + fallback selection
│  ├─ pcap_dyn.rs      runtime binding to wpcap.dll (no hard import)
│  ├─ rawcap.rs        Npcap-free capture (SOCK_RAW + SIO_RCVALL)
│  ├─ process.rs       packet → process attribution, WAN/LAN split, pipeline processor
│  ├─ procinfo.rs      port → PID lookup, process metadata
│  ├─ procpaths.rs     name → path cache
│  ├─ storage.rs       SQLite schema, batching writer, history queries
│  ├─ firewall.rs      Windows Firewall rule management (DT-* rules, Block All)
│  ├─ rules.rs         manual rules + profiles + cleanup log
│  ├─ qos.rs           Windows QoS policies (upload limit / priority)
│  ├─ quota.rs         daily/monthly quota evaluation + alerts
│  ├─ network.rs       Wi-Fi SSID monitor, ARP device scan
│  ├─ blocked.rs       persistent blocked paths store
│  ├─ icons.rs         process icon extraction/cache
│  ├─ commands.rs      the Tauri command surface (~70 commands)
│  ├─ state.rs         shared in-memory snapshot state
│  ├─ pipeline.rs      bounded channels between capture/processor/storage
│  └─ settings.rs      settings store
├─ ui/
│  ├─ index.html       main window markup
│  ├─ app.js           all views, polling, charts, canvas rendering
│  ├─ mini.html        mini graph window
│  └─ style.css        themes (light/dark)
├─ capabilities/       Tauri v2 capability file
├─ icons/              app icon
├─ build.rs            tauri-build
├─ build.cmd           one-shot release build script
├─ Cargo.toml / Cargo.lock
├─ tauri.conf.json     window layout, tray, product metadata
└─ dist/glasswire-rs.exe   prebuilt portable binary
```

### 📦 Tech stack

- **Core:** Rust 2021, Tauri 2.12 (tray, two windows, global IPC)
- **Capture:** `wpcap.dll` via runtime `LoadLibrary` + Windows raw sockets (`windows-sys`)
- **Parsing:** `etherparse`
- **Storage:** `rusqlite` (bundled SQLite, WAL mode)
- **System info:** `sysinfo`, `netstat2`
- **Mail alerts:** `lettre` (SMTP, native TLS)
- **Concurrency:** `crossbeam-channel`, bounded queues
- **Front-end:** vanilla HTML/CSS/JS, Canvas 2D, no framework, no build step

### ⚠️ Notes & limitations

- Capture is **IPv4** on the raw-socket path (Npcap path sees Ethernet frames).
- Blocking works by creating **Windows Firewall rules** — the app must run as Administrator to add/remove them.
- SSID tracking relies on the Wi-Fi adapter being present and the WLAN service running.
- The bundled binary was compiled with VS 2026 Enterprise (MSVC 14.50) and Rust 1.100.1; rebuilding with a newer toolchain is fine.

---

<a id="فارسی"></a>

<div dir="rtl">

## فارسی

**Data Tracker** یک برنامه‌ی دسکتاپ ویندوزی است که نشان می‌دهد هر بایت ترافیک از کجا آمده و به کجا رفته است. این برنامه ترافیک شبکه را به‌صورت لحظه‌ای ثبت می‌کند، هر بسته را به پردازه‌ی (Process) دقیق فرستنده/گیرنده نسبت می‌دهد، آمار دائمی به‌تفکیک برنامه، روز و نام شبکه‌ی Wi-Fi را در یک پایگاه‌داده‌ی SQLite محلی نگه می‌دارد و به شما اجازه می‌دهد ترافیک ورودی یا خروجی هر برنامه را با یک کلید مسدود کنید.

برنامه با **Rust** و **Tauri 2** ساخته شده (رابط کاربری روی WebView2 اجرا می‌شود و به Node.js نیازی ندارد) و به‌شکل یک فایل اجرایی پرتابل `.exe` عرضه می‌شود — بدون نصب‌کننده، بدون سرویس و بدون سرویس پس‌زمینه‌ی جداگانه.

### ✨ امکانات

- **📈 نمودار لحظه‌ای ترافیک** — نمودار متحرک دانلود/آپلود، نمایش مقدار دقیق با نگه‌داشتن نشانگر، بزرگ‌نمایی با کشیدن ماوس و بازنشانی با یک کلیک.
- **🧮 آمار به‌تفکیک برنامه** — فهرست همه‌ی پردازه‌ها با مجموع نشست، مجموع دوره و سرعت لحظه‌ای. جست‌وجو، مرتب‌سازی، باز کردن محل فایل و پایان‌دادن به پردازه همان‌جا از فهرست.
- **🛡 بخش Protect** — کلید مسدودسازی **ورودی / خروجی** برای هر برنامه، قواعد دستی، پروفایل‌ها (*Default / Home / Office و…*)، فهرست سیاه IP، عملیات گروهی و حالت **Block All** با یک کلیک.
- **🕘 بخش History** — تقویم روزانه‌ی ترافیک ثبت‌شده، پروفایل شبکه‌های Wi-Fi در هر روز، نوار سهم هر برنامه و نمودار ساعتی هر برنامه در هر روز. خلاصه‌ی ماهانه و سالانه هم دارد.
- **🔥 بخش Firewall** — فهرست همه‌ی قواعد Windows Firewall که برنامه ساخته (`DT-*`)، با فیلتر دسته‌بندی و جهت و امکان حذف درجا.
- **🔌 بخش Connections** — سوکت‌های زنده‌ی TCP/UDP همراه با نام برنامه، آدرس محلی/مقصد و وضعیت اتصال.
- **🌐 بخش Network** — دستگاه‌های شبکه‌ی محلی از جدول ARP (آدرس IP، مک و سازنده).
- **📶 رهگیری Wi-Fi / SSID** — ترافیک به نام شبکه‌ی متصل ثبت می‌شود تا ببینید هر مصرف روی کدام شبکه اتفاق افتاده است.
- **📊 سهمیه و هشدار** — سهمیه‌ی روزانه/ماهانه‌ی داده با هشدار عبور از حد و امکان ارسال ایمیل (SMTP)؛ همچنین **QoS** هر برنامه (اولویت و محدودیت سرعت آپلود) از طریق سیاست‌های QoS ویندوز.
- **🪟 سینی سیستم و مینی‌گراف** — بستن پنجره فقط آن را پنهان می‌کند؛ ثبت ترافیک و قواعد فایروال در سینی فعال می‌مانند. پنجره‌ی کوچک **Mini Graph** همیشه روی دیگر پنجره‌ها، سرعت لحظه‌ای و مجموع امروز را نشان می‌دهد.
- **🧹 پاک‌سازی** — حذف برنامه‌های حذف‌شده یا مدت‌ها غیرفعال از فهرست‌ها (قابل تنظیم) همراه با گزارش پاک‌سازی.
- **🚀 اجرای خودکار** — وظیفه‌ی زمان‌بندی‌شده‌ی اختیاری (با `--autostart` پنهان در سینی بالا می‌آید) که از تنظیمات مدیریت می‌شود.
- **🔐 ارتقای دسترسی خودکار** — اگر بدون دسترسی Administrator اجرا شود، از طریق UAC خودش را ارتقا می‌دهد.
- **💾 کاملاً محلی** — همه‌ی داده‌ها کنار فایل اجرایی ذخیره می‌شوند؛ هیچ داده‌ای جایی ارسال نمی‌شود.

### ⬇️ دریافت برنامه

نسخه‌ی آماده‌ی اجرا در خود مخزن قرار دارد:

```
dist/glasswire-rs.exe
```

**یا بسته‌ی ریلیز را دانلود کنید** (فایل اجرایی + سورس کامل در یک آرشیو):

[![Download](https://img.shields.io/badge/%D8%AF%D8%A7%D9%86%D9%84%D9%88%D8%AF-Data--Tracker--v0.1.0-22c55e?style=for-the-badge&logo=github)](https://github.com/MohammadSQ2/data-tracker/releases/latest)

- `Data-Tracker-v0.1.0-windows-x64.zip` — سورس کامل + `dist/glasswire-rs.exe`
- `glasswire-rs.exe` — فایل اجرایی پرتابل مستقل

- ویندوز ۱۰ یا ۱۱ **۶۴ بیتی**، اجرا **به‌عنوان Administrator** (برنامه خودش درخواست UAC می‌دهد).
- **WebView2 Runtime** لازم است (روی ویندوز ۱۱ و ۱۰ به‌روز از قبل نصب است).
- **Npcap اختیاری است** — بخش [نحوه‌ی ثبت ترافیک](#نحوه-ثبت-ترافیک) را ببینید.

### 🚀 شروع سریع

۱. فایل `glasswire-rs.exe` را دانلود کنید (یا طبق پایین خودتان بیلد بگیرید).  
۲. دوبار کلیک کنید و درخواست UAC را تأیید کنید.  
۳. در تب **Traffic Monitor** جریان ترافیک را ببینید و بعد در تب **Protect** ترافیک ورودی یا خروجی هر برنامه را با یک کلید مسدود کنید.  
۴. با بستن پنجره برنامه به سینی می‌رود؛ برای خروج واقعی از منوی سینی گزینه‌ی **Quit** را بزنید.

### 🛠 بیلد از روی سورس

**پیش‌نیازها**

| نیاز | توضیح |
| --- | --- |
| Rust (پایدار، `x86_64-pc-windows-msvc`) | https://rustup.rs |
| Visual Studio Build Tools با بارکاری **C++** (MSVC + Windows SDK) | نسخه‌های Community یا Enterprise 2022/2026 هم کار می‌کنند |
| WebView2 Runtime | روی ویندوز ۱۰/۱۱ از قبل هست |

به Node.js و `tauri-cli` نیازی نیست — رابط کاربری HTML/CSS/JS ساده است و داخل فایل اجرایی جاسازی می‌شود.

**بیلد**

```powershell
# در یک Developer PowerShell ویژوال استودیو، یا از build.cmd که محیط را خودش ست می‌کند
cargo build --release
```

یا کوتاه‌تر:

```powershell
cmd /c build.cmd
```

خروجی `target\release\glasswire-rs.exe` است — یک فایل اجرایی مستقل. بیلد اول کرِیت‌ها را دانلود می‌کند و چند دقیقه طول می‌کشد؛ بیلدهای بعدی چند ثانیه‌ای هستند.

**نکته‌ی نمودار ۲۴ ساعته**

در بازه‌ی پیش‌فرض *24 Hours* باکت‌های تاریخچه ۱۲۰ ثانیه‌ای هستند، پس یک `traffic.db` تازه تا دو باکت اول حدود دو دقیقه صبر می‌کند. تا آن زمان نمودار از بافر زنده‌ی یک‌ثانیه‌ای تغذیه می‌شود تا از همان ثانیه‌ی اول خط رسم شود.

<a id="نحوه-ثبت-ترافیک"></a>

### 🔍 نحوه‌ی ثبت ترافیک

۱. اگر **Npcap** نصب باشد اول از آن استفاده می‌شود (`wpcap.dll` در زمان اجرا و **به‌صورت داینامیک** لود می‌شود؛ برنامه هیچ وابستگی سخت‌کدشده‌ای به آن ندارد تا روی سیستم بدون Npcap هم بالا بیاید).  
۲. در غیر این صورت از **راو ساکت‌های ویندوز** استفاده می‌کند: برای هر آدرس IPv4 محلی یک سوکت `SOCK_RAW` باز می‌کند و `SIO_RCVALL` را فعال می‌کند تا همه‌ی بسته‌های IPv4 بدون نصب هیچ درایوری دریافت شوند. این مسیر پیش‌فرض روی سیستم‌های بدون Npcap است و به دسترسی Administrator نیاز دارد.

در هر دو حالت بسته‌ها با `etherparse` تجزیه می‌شوند، به پردازه‌ی مالک نسبت داده می‌شوند (نگاشت پورت به PID + کش مسیر)، به WAN/LAN تفکیک می‌شوند و از یک خط لوله‌ی چندمرحله‌ای با صف محدود در SQLite نوشته می‌شوند تا ثبت ترافیک هرگز پشت پایگاه‌داده متوقف نشود.

### 🗂 فایل‌هایی که برنامه می‌سازد (کنار exe)

| فایل | کاربرد |
| --- | --- |
| `traffic.db` (+ `-wal`، `-shm`) | تاریخچه‌ی ترافیک در SQLite (زمان، PID، برنامه، بایت‌ها، SSID) |
| `settings.json` | پوسته، یکاها، مقیاس نمودار، گزینه‌های پاک‌سازی |
| `rules.json` | قواعد دستی، پروفایل‌ها و گزارش پاک‌سازی |
| `blocked.json` | مسدودسازی‌های سریع دائمی (در شروع دوباره اعمال می‌شوند) |
| `procpaths.json` | کش نام پردازه به مسیر |
| `qos.json` | سیاست‌های QoS و محدودیت آپلود هر برنامه |
| `quota_alerts.json` | وضعیت جلوگیری از تکرار هشدار سهمیه |
| `glasswire-rs.log` | لاگ تشخیصی |

### 🧱 ساختار پروژه

```text
├─ src/
│  ├─ main.rs          راه‌اندازی برنامه، سینی، ارتقای دسترسی، ریسمان‌ها، تنظیم اندازه‌ی پنجره
│  ├─ capture.rs       حلقه‌ی ثبت با Npcap + انتخاب مسیر جایگزین
│  ├─ pcap_dyn.rs      اتصال داینامیک به wpcap.dll (بدون import سخت)
│  ├─ rawcap.rs        ثبت بدون Npcap (SOCK_RAW + SIO_RCVALL)
│  ├─ process.rs       نسبت‌دادن بسته به پردازه، تفکیک WAN/LAN، پردازشگر خط لوله
│  ├─ procinfo.rs      نگاشت پورت به PID و اطلاعات پردازه
│  ├─ procpaths.rs     کش نام به مسیر
│  ├─ storage.rs       اسکیمای SQLite، نویسنده‌ی دسته‌ای، کوئری‌های تاریخچه
│  ├─ firewall.rs      مدیریت قواعد Windows Firewall (قواعد DT-* و Block All)
│  ├─ rules.rs         قواعد دستی، پروفایل‌ها و گزارش پاک‌سازی
│  ├─ qos.rs           سیاست‌های QoS ویندوز (محدودیت آپلود / اولویت)
│  ├─ quota.rs         ارزیابی سهمیه‌ی روزانه/ماهانه و هشدارها
│  ├─ network.rs       پایش SSID و اسکن دستگاه‌های ARP
│  ├─ blocked.rs       ذخیره‌ی دائمی مسیرهای مسدود
│  ├─ icons.rs         استخراج و کش آیکون پردازه‌ها
│  ├─ commands.rs      سطح فرمان‌های Tauri (حدود ۷۰ فرمان)
│  ├─ state.rs         وضعیت مشترک درون‌حافظه
│  ├─ pipeline.rs      کانال‌های محدود بین ثبت/پردازش/ذخیره
│  └─ settings.rs      ذخیره‌ی تنظیمات
├─ ui/
│  ├─ index.html       نشانه‌گذاری پنجره‌ی اصلی
│  ├─ app.js           همه‌ی نماها، پایش، نمودارها و رندر Canvas
│  ├─ mini.html        پنجره‌ی مینی‌گراف
│  └─ style.css        پوسته‌های روشن/تیره
├─ capabilities/       فایل قابلیت Tauri v2
├─ icons/              آیکون برنامه
├─ build.rs            tauri-build
├─ build.cmd           اسکریپت بیلد ریلیز
├─ Cargo.toml / Cargo.lock
├─ tauri.conf.json     چیدمان پنجره، سینی و اطلاعات محصول
└─ dist/glasswire-rs.exe   فایل اجرایی آماده‌ی پرتابل
```

### 📦 پشته‌ی فناوری

- **هسته:** Rust 2021، Tauri 2.12 (سینی، دو پنجره، IPC سراسری)
- **ثبت ترافیک:** `wpcap.dll` با `LoadLibrary` در زمان اجرا + راو ساکت‌های ویندوز (`windows-sys`)
- **تجزیه:** `etherparse`
- **ذخیره‌سازی:** `rusqlite` (SQLite جاسازی‌شده، حالت WAL)
- **اطلاعات سیستم:** `sysinfo`، `netstat2`
- **هشدار ایمیلی:** `lettre` (SMTP با TLS بومی)
- **همروندی:** `crossbeam-channel` و صف‌های محدود
- **رابط کاربری:** HTML/CSS/JS خالص، Canvas 2D، بدون فریم‌ورک و بدون مرحله‌ی بیلد

### ⚠️ نکته‌ها و محدودیت‌ها

- مسیر راو ساکت **IPv4** است؛ مسیر Npcap فریم‌های Ethernet را می‌بیند.
- مسدودسازی با ساخت **قواعد Windows Firewall** انجام می‌شود — برنامه برای افزودن/حذف آن‌ها باید با دسترسی Administrator اجرا شود.
- رهگیری SSID به وجود کارت Wi-Fi و فعال‌بودن سرویس WLAN وابسته است.
- فایل اجرایی موجود در مخزن با VS 2026 Enterprise (MSVC 14.50) و Rust 1.100.1 ساخته شده؛ بیلد دوباره با ابزار جدیدتر هم مشکلی ندارد.

</div>

---

<div align="center">

Made with 🦀 Rust + 🧩 Tauri · UI in plain HTML/CSS/JS · all data stays on your machine.

</div>
