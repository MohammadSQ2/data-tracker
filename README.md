<div align="center">

<img src="icons/icon.ico" width="88" alt="Data Tracker" />

# Data Tracker

**Real-time network traffic monitor, per-app bandwidth accounting and Windows Firewall manager — as one portable exe or a per-user installer.**

[![Rust](https://img.shields.io/badge/Rust-1.100%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2.12-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?logo=windows&logoColor=white)](#requirements)
[![Capture](https://img.shields.io/badge/Npcap-optional-22c55e)](#how-capture-works)
[![UI](https://img.shields.io/badge/UI-HTML%20%C2%B7%20Canvas%20%C2%B7%20No%20framework-0ea5e9)](#project-structure)
[![Size](https://img.shields.io/badge/portable-13.1%20MB%20%C2%B7%20setup%203.3%20MB-8b5cf6)](#download)
[![Release](https://img.shields.io/github/v/release/MohammadSQ2/data-tracker?label=release&color=22c55e)](https://github.com/MohammadSQ2/data-tracker/releases/latest)

[**English**](#english) · [**فارسی**](#فارسی) · [**Website**](https://mohammadsq2.github.io/data-tracker/)

</div>

---

## Screenshots / تصاویر

| Traffic Monitor | Protect |
| :---: | :---: |
| ![Traffic Monitor](docs/screenshots/01-traffic-monitor.webp) | ![Protect](docs/screenshots/02-protect.webp) |
| **History — Daily calendar & Wi-Fi profiles** | **Firewall rules** |
| ![History](docs/screenshots/03-history.webp) | ![Firewall](docs/screenshots/04-firewall.webp) |
| **Connections** | **LAN devices** |
| ![Connections](docs/screenshots/05-connections.webp) | ![Network](docs/screenshots/06-network.webp) |
| **Dark theme** | **Mini graph (always on top)** |
| ![Dark theme](docs/screenshots/07-dark-theme.webp) | ![Mini graph](docs/screenshots/08-mini-graph.webp) |

---

<a id="english"></a>

## English

**Data Tracker** is a native Windows desktop application that shows you where every byte goes. It captures network traffic in real time, attributes it to the exact process that sent or received it, keeps a permanent per-app / per-day / per-Wi-Fi accounting in a local SQLite database, and lets you block any application's inbound or outbound traffic with one switch.

Built in **Rust** with **Tauri 2** (WebView2 front-end, no Node.js toolchain required), it ships in two editions: a single portable `.exe` (no installer, no service, no background daemon beyond itself) or a per-user setup installer that installs under `%LOCALAPPDATA%\Data Tracker` with Desktop and Start Menu shortcuts and a standard uninstall entry. Both editions include a one-click **Desktop Shortcut** button in the top bar, reachable from every view.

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
- **🖥 Desktop shortcut** — the **Desktop Shortcut** button in the top bar is reachable from every view: one click writes `Data Tracker.lnk` to the current user's Desktop pointing at the running executable (portable copy or installed copy) and confirms with a toast.
- **📦 Two editions** — a portable `DataTracker.exe` (about 13.1 MB: run it from anywhere, state stays next to the exe) **or** a per-user setup installer (about 3.3 MB) that installs under `%LOCALAPPDATA%\Data Tracker`, creates Desktop and Start Menu shortcuts and registers a Data Tracker entry in Windows *Settings → Apps* for uninstalling — no admin rights needed to install.
- **🧹 Cleanup** — removes uninstalled or long-inactive apps from your lists (configurable), with a persistent cleanup log.
- **🚀 Autostart** — optional scheduled task (`--autostart` starts hidden to tray) managed from Settings.
- **🔐 Self-elevation** — asks for Administrator via UAC when launched without it.
- **💾 100 % local** — all state lives next to the executable.

### ⬇️ Download

Every release ships two editions:

| File | What it is |
| --- | --- |
| `DataTracker.exe` | **Portable** — one standalone executable (about 13.1 MB); double-click to run, nothing is installed (v2.3.0) |
| `Data-Tracker-v2.3.0-windows-x64-setup.exe` | **Installer** — per-user setup (about 3.3 MB); installs to `%LOCALAPPDATA%\Data Tracker`, creates Desktop and Start Menu shortcuts and adds a Data Tracker entry to *Settings → Apps* for uninstalling (no admin rights needed to install) |
| `Data-Tracker-v2.3.0-windows-x64.zip` | **Source archive** — full source tree + `dist/DataTracker.exe` + the setup installer (about 8.9 MB) |

[![Download](https://img.shields.io/badge/Download-Data--Tracker--v2.3.0-22c55e?style=for-the-badge&logo=github)](https://github.com/MohammadSQ2/data-tracker/releases/latest)

Both editions are also kept in the repository under `dist/`:

```
dist/DataTracker.exe
dist/Data-Tracker-v2.3.0-windows-x64-setup.exe
```

**Requirements**

- Windows 10 / 11 **x64**.
- **Administrator rights to run the app** — required for packet capture and Windows Firewall rules; the app offers to elevate itself via UAC.
- **WebView2 Runtime** — pre-installed on Windows 11 and current Windows 10.
- **Npcap is optional** — see [How capture works](#how-capture-works).

### 🚀 Quick start

1. Download `DataTracker.exe` (portable) or `Data-Tracker-v2.3.0-windows-x64-setup.exe` (installer) — or build them below.
2. Portable: double-click `DataTracker.exe`. Installer: run the setup and follow the wizard — it installs under `%LOCALAPPDATA%\Data Tracker` and adds a Desktop and Start Menu shortcut. Either way, accept the UAC prompt so capture and firewall rules work.
3. Watch **Traffic Monitor** fill up, then switch to **Protect** to block an app's inbound or outbound traffic with one switch.
4. **Desktop shortcut:** click the **Desktop Shortcut** button in the top bar from any view — `Data Tracker.lnk` is written to your Desktop, pointing at the executable that is currently running, and a toast confirms it. From a terminal, `DataTracker.exe --create-shortcut` does the same and `DataTracker.exe --version` prints the version.
5. Close the window to send it to the tray; use the tray menu → **Quit** to really exit.

### 🛠 Build from source

**Prerequisites**

| Requirement | Notes |
| --- | --- |
| Rust (stable, `x86_64-pc-windows-msvc`) | https://rustup.rs |
| Visual Studio Build Tools with the **C++** workload (MSVC + Windows SDK) | VS 2022 / 2026 Community or Enterprise works |
| WebView2 Runtime | already present on Windows 10/11 |

No Node.js is needed — the front-end is plain HTML/CSS/JS embedded into the binary. The portable build needs only Cargo; building the installer additionally needs the Tauri CLI 2.x.

**Build the portable exe**

```powershell
# In a VS Developer PowerShell (or use build.cmd — it sets the environment itself)
cargo build --release
```

or simply:

```powershell
cmd /c build.cmd
```

The output is `target\release\DataTracker.exe` — a single self-contained executable. The first build downloads crates and takes a few minutes; incremental builds take seconds.

**Build the installer (NSIS, per-user)**

Install the Tauri CLI once (or point `TAURI_CLI_BIN` at a downloaded `cargo-tauri.exe`):

```powershell
cargo install tauri-cli --version "^2"
```

Then run:

```powershell
cmd /c build-setup.cmd
```

or directly:

```powershell
cargo tauri build --bundles nsis
```

The setup is written to `target\release\bundle\nsis\Data Tracker_2.3.0_x64-setup.exe`, and `build-setup.cmd` copies it to `dist\Data-Tracker-v2.3.0-windows-x64-setup.exe`. The first bundle run downloads NSIS into the Tauri cache.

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

With the installer, these files live next to the installed executable in `%LOCALAPPDATA%\Data Tracker`.

### 🧱 Project structure

```text
├─ src/
│  ├─ main.rs          app bootstrap, tray, elevation, desktop shortcut command, --version / --create-shortcut flags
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
├─ build.cmd           one-shot portable release build script
├─ build-setup.cmd     per-user NSIS installer build script (needs Tauri CLI 2.x)
├─ Cargo.toml / Cargo.lock
├─ tauri.conf.json     window layout, tray, product metadata, NSIS installer config
└─ dist/               prebuilt portable DataTracker.exe + Data-Tracker-v2.3.0-windows-x64-setup.exe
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
- **Packaging:** portable `cargo build --release`; per-user NSIS installer built with Tauri CLI 2.x (`cargo tauri build --bundles nsis`, `currentUser` mode, English + Farsi installer UI)

### ⚠️ Notes & limitations

- **Two editions** — the portable exe installs nothing; the setup installer installs per-user under `%LOCALAPPDATA%\Data Tracker`, creates a Desktop and a Start Menu shortcut and writes the standard per-user uninstall entry. Uninstalling removes the files, both shortcuts and the registry entry.
- **Desktop shortcut** — the in-app **Desktop Shortcut** button always points at the executable that is currently running (portable copy or installed copy) and overwrites an existing `Data Tracker.lnk` on the Desktop. `DataTracker.exe --create-shortcut` runs the same routine from a terminal.
- Capture is **IPv4** on the raw-socket path (Npcap path sees Ethernet frames).
- Blocking works by creating **Windows Firewall rules** — the app must run as Administrator to add/remove them.
- SSID tracking relies on the Wi-Fi adapter being present and the WLAN service running.
- The bundled binary was compiled with VS 2026 Enterprise (MSVC 14.50) and Rust 1.100.1; rebuilding with a newer toolchain is fine.

### 🔎 Keywords

<div dir="ltr" style="text-align:left">

Data Tracker · Windows network monitor · network traffic monitor · per-app bandwidth usage · data usage tracker · real-time download/upload speed graph · Windows Firewall manager · block app internet access · Wi-Fi SSID traffic tracker · LAN device scanner · ARP scan · connections monitor · process network monitor · quota and alerts · QoS upload limit · portable exe · per-user installer · desktop shortcut · Rust · Tauri 2 · NetLimiter alternative · open source

#network_monitor #traffic_monitor #bandwidth_monitor #data_usage #windows_firewall #network_traffic #wifi_monitor #process_monitor #system_monitor #rust #tauri #windows #desktop_app #portable_app #desktop_shortcut #installer #open_source

</div>

---

<a id="فارسی"></a>

<div dir="rtl">

## فارسی

برنامه‌ی **Data Tracker** رایگان است، برای ویندوز ساخته شده و نشان می‌دهد اینترنت شما کجا خرج می‌شود: سرعت لحظه‌ای دانلود و آپلود، مصرف هر برنامه به‌صورت جدا، تاریخچه‌ی مصرف روزانه و ماهانه، و یک کلید ساده برای قطع اینترنت هر برنامه.

به زبان ساده، برنامه سه کار اصلی می‌کند:

- **نشان می‌دهد** همین الان چقدر اینترنت مصرف می‌شود و کدام برنامه‌ها دارند از آن استفاده می‌کنند.
- **ثبت می‌کند** هر روز و هر ماه چقدر مصرف کرده‌ای؛ هم به تفکیک برنامه و هم به تفکیک شبکه‌ی Wi-Fi.
- **کنترل می‌کند** کدام برنامه حق دارد به اینترنت وصل شود؛ می‌توانی اینترنت ورودی یا خروجی هر برنامه را با یک کلیک قطع کنی.

برنامه دو نسخه دارد: یک فایل پرتابل `.exe` که نصب‌کننده ندارد و کاری با رجیستری و سرویس‌های ویندوز نمی‌کند، یا یک نصب‌کننده‌ی کاربر جاری که برنامه را در `%LOCALAPPDATA%\Data Tracker` نصب می‌کند و میانبر دسکتاپ و منوی شروع می‌سازد. همه‌ی داده‌ها فقط روی کامپیوتر خودت ذخیره می‌شود و جایی ارسال نمی‌شود.

### 💡 چند مثال از کاربرد واقعی

- **اینترنت کم سرعت شده و نمی‌دانی تقصیر کیست؟** در صفحه‌ی اصلی نمودار زنده را ببین و از فهرست پایین صفحه، برنامه‌ای که بیشترین مصرف را دارد پیدا کن. مثلاً می‌بینی `Steam.exe` دارد بازی آپدیت می‌کند یا `chrome.exe` یک ویدیو باز گذاشته.
- **یک برنامه‌ی ناشناس خودش را آپدیت می‌کند؟** برو به تب **Protect** و جلوی خروج آن برنامه را ببند؛ از آن به بعد راهی اینترنت نمی‌شود تا دوباره خودت اجازه بدهی.
- **اینترنت حجمی داری و آخر ماه می‌خواهی بدانی حجمت کجا رفته؟** در تب **History** روز مورد نظر را از تقویم انتخاب کن؛ می‌بینی در آن روز کدام برنامه‌ها بیشترین داده را خورده‌اند.
- **می‌خواهی بدانی روی Wi-Fi خانه چقدر مصرف کردی و روی هاتفون چقدر؟** در **History → Network Profiles** مصرف هر شبکه‌ی Wi-Fi جداگانه ثبت شده است.
- **می‌خواهی ببینی یک برنامه به کدام سرورها وصل می‌شود؟** در تب **Connections** اتصال‌های باز هر برنامه را با IP و پورت مقصد ببین.
- **دستگاه‌های وصل‌شده به مودم چه کسانی هستند؟** تب **Network** لیست دستگاه‌های شبکه‌ی خانگی را با IP، MAC و نام سازنده نشان می‌دهد.

### ✨ امکانات

- **📈 نمودار لحظه‌ای** — سرعت دانلود و آپلود را همین حالا نشان می‌دهد. با نگه‌داشتن ماوس روی نمودار مقدار دقیق را می‌بینی، با کشیدن می‌توانی روی یک بازه زوم کنی و با یک کلیک به حالت عادی برمی‌گردی.
- **🧮 مصرف هر برنامه** — لیست همه‌ی برنامه‌های در حال اجرا با مصرف این جلسه، مصرف این دوره و سرعت لحظه‌ای. می‌توانی جست‌وجو کنی، مرتب کنی، پوشه‌ی برنامه را باز کنی یا همان‌جا ببندی‌اش.
- **🛡 Protect** — قطع‌کردن اینترنت ورودی یا خروجی هر برنامه با یک کلید، ساخت قانون دستی، پروفایل‌های آماده (مثل *Default / Home / Office*)، فهرست سیاه IP و حالت **Block All** برای قطع همه‌چیز.
- **🕘 History** — تقویم روزانه؛ برای هر روز می‌بینی چقدر مصرف شده، روی چه Wi-Fi، سهم هر برنامه چقدر بوده و نمودار ساعتی آن برنامه. خلاصه‌ی ماهانه و سالانه هم دارد.
- **🔥 Firewall** — قانون‌هایی که برنامه در Windows Firewall ساخته (با پیشوند `DT-`) را لیست می‌کند؛ می‌توانی فیلتر کنی و هر کدام را خواستی همان‌جا حذف کنی.
- **🔌 Connections** — اتصال‌های زنده‌ی TCP و UDP همراه با اسم برنامه، آدرس و پورت محلی و مقصد و وضعیت اتصال.
- **🌐 Network** — دستگاه‌های شبکه‌ی محلی، از روی جدول ARP: آدرس IP، آدرس MAC و سازنده.
- **📶 Wi-Fi** — ترافیک به اسم شبکه‌ای که به آن وصل بودی ثبت می‌شود تا فرق بین مصرف روی Wi-Fi خانه، محل کار و هاتفون را ببینی.
- **📊 سهمیه و هشدار** — برای مصرف روزانه یا ماهانه سقف بگذار؛ وقتی نزدیک به سقف رسیدی هشدار می‌دهد و می‌تواند ایمیل هم بفرستد. برای هر برنامه هم می‌شود از طریق QoS ویندوز اولویت یا محدودیت سرعت آپلود تعیین کرد.
- **🪟 سینی سیستم و مینی‌گراف** — بستن پنجره یعنی برنامه می‌رود به سینی و ثبت ترافیک ادامه دارد. پنجره‌ی کوچک **Mini Graph** را هم می‌توانی همیشه روی دیگر پنجره‌ها نگه داری تا سرعت و مصرف امروز دم دست باشد.
- **🖥 میانبر دسکتاپ** — دکمه‌ی **Desktop Shortcut** در نوار بالای برنامه از هر صفحه‌ای در دسترس است: با یک کلیک فایل `Data Tracker.lnk` روی دسکتاپ کاربر جاری ساخته می‌شود و به فایل اجرایی در حال اجرا (نسخه‌ی پرتابل یا نسخه‌ی نصب‌شده) اشاره می‌کند؛ نتیجه با یک پیام داخل برنامه تأیید می‌شود.
- **📦 دو نسخه** — یک فایل پرتابل `DataTracker.exe` (حدود ۱۳٫۱ مگابایت: از هر جایی اجرا می‌شود و داده‌ها کنار همان فایل می‌مانند) **یا** یک نصب‌کننده‌ی کاربر جاری (حدود ۳٫۳ مگابایت) که در `%LOCALAPPDATA%\Data Tracker` نصب می‌شود، میانبر دسکتاپ و منوی شروع می‌سازد و در بخش «برنامه‌ها»ی تنظیمات ویندوز برای حذف ثبت می‌شود — نصب آن به دسترسی Administrator نیاز ندارد.
- **🧹 پاک‌سازی** — برنامه‌های حذف‌شده یا خیلی وقته بی‌استفاده را از لیست حذف می‌کند (قابل تنظیم) و گزارشش را نگه می‌دارد.
- **🚀 اجرای خودکار** — اگر بخواهی با بالا آمدن ویندوز خودش اجرا شود (با `--autostart` مستقیم در سینی بالا می‌آید).
- **🔐 دسترسی Administrator** — اگر بدون دسترسی ادمین اجرا کنی، خودش از ویندوز درخواست تأیید می‌کند.
- **💾 همه‌چیز محلی** — پایگاه‌داده و تنظیمات کنار فایل اجرایی می‌مانند؛ اینترنت لازم ندارد و چیزی به بیرون نمی‌فرستد.

### ⬇️ دانلود و نصب

برای هر انتشار دو نسخه منتشر می‌شود. از [صفحه‌ی ریلیزها](https://github.com/MohammadSQ2/data-tracker/releases/latest) یکی از این فایل‌ها را بردار:

| فایل | توضیح |
| --- | --- |
| `DataTracker.exe` | **پرتابل** — فقط خود برنامه (حدود ۱۳٫۱ مگابایت)؛ با دوبار کلیک اجرا می‌شود و چیزی نصب نمی‌کند (نسخه‌ی ۲٫۳٫۰) |
| `Data-Tracker-v2.3.0-windows-x64-setup.exe` | **نصب‌کننده** — نصب کاربر جاری (حدود ۳٫۳ مگابایت)؛ در `%LOCALAPPDATA%\Data Tracker` نصب می‌شود، میانبر دسکتاپ و منوی شروع می‌سازد و برای حذف در *تنظیمات → برنامه‌ها* ثبت می‌شود (نصب آن به دسترسی Administrator نیاز ندارد) |
| `Data-Tracker-v2.3.0-windows-x64.zip` | **بسته‌ی سورس** — سورس کامل + `dist/DataTracker.exe` + نصب‌کننده (حدود ۸٫۹ مگابایت) |

هر دو نسخه در مخزن هم زیر پوشه‌ی `dist/` نگهداری می‌شوند:

<div dir="ltr" style="text-align:left">

```
dist/DataTracker.exe
dist/Data-Tracker-v2.3.0-windows-x64-setup.exe
```

</div>

**پیش‌نیازها**

- ویندوز ۱۰ یا ۱۱ **۶۴ بیتی**
- دسترسی **Administrator** (برای ساخت قانون فایروال و ثبت ترافیک لازم است؛ خود برنامه از طریق UAC درخواست می‌دهد)
- **WebView2 Runtime** (روی ویندوز ۱۱ و ویندوز ۱۰ به‌روز از قبل نصب است)
- **Npcap لازم نیست** — اگر نصب باشد از آن استفاده می‌کند، اگر نباشد با راو ساکت‌های خود ویندوز ترافیک را می‌گیرد. ([توضیح بیشتر](#نحوه-ثبت-ترافیک))

### 🚀 شروع سریع

۱. فایل `DataTracker.exe` (پرتابل) یا نصب‌کننده‌ی `Data-Tracker-v2.3.0-windows-x64-setup.exe` را دانلود کن (یا اگر سورس را گرفتی، خودت بیلدشان کن؛ پایین توضیح داده شده).  
۲. پرتابل: روی `DataTracker.exe` دوبار کلیک کن. نصب‌کننده: فایل setup را اجرا کن و مراحل نصب را ادامه بده — برنامه در `%LOCALAPPDATA%\Data Tracker` نصب می‌شود و میانبر دسکتاپ و منوی شروع ساخته می‌شود. در هر دو حالت تأیید UAC را بزن.  
۳. در تب **Traffic Monitor** نمودار و لیست برنامه‌ها را ببین.  
۴. برای قطع اینترنت یک برنامه، برو به **Protect** و جلوی ورودی یا خروجی آن برنامه را ببند.  
۵. **میانبر دسکتاپ:** از هر تب و در هر لحظه، دکمه‌ی **Desktop Shortcut** در نوار بالا را بزن — فایل `Data Tracker.lnk` روی دسکتاپ ساخته می‌شود و به همان فایلی که اجرا کرده‌ای اشاره می‌کند؛ نتیجه با یک پیام داخل برنامه تأیید می‌شود. از خط فرمان هم `DataTracker.exe --create-shortcut` همین کار را می‌کند و `DataTracker.exe --version` نسخه را چاپ می‌کند.  
۶. بستن پنجره برنامه را به سینی می‌فرستد؛ برای بستن کامل، از منوی سینی گزینه‌ی **Quit** را بزن.

### 🛠 بیلد از روی سورس

**چیزهایی که لازم داری**

| نیاز | توضیح |
| --- | --- |
| Rust (نسخه‌ی stable، `x86_64-pc-windows-msvc`) | از https://rustup.rs نصب کن |
| Visual Studio Build Tools با workload **C++** (MSVC و Windows SDK) | Community یا Enterprise 2022/2026 هر دو کار می‌کنند |
| WebView2 Runtime | روی ویندوز ۱۰/۱۱ از قبل هست |

به Node.js نیازی نیست؛ رابط کاربری HTML/CSS/JS ساده است و داخل خود exe قرار می‌گیرد. برای ساخت نسخه‌ی پرتابل فقط Cargo لازم است و برای ساخت نصب‌کننده به Tauri CLI نسخه‌ی ۲ نیاز است.

**ساخت نسخه‌ی پرتابل**

<div dir="ltr" style="text-align:left">

```powershell
# در Developer PowerShell ویژوال استودیو
cargo build --release
```

</div>

یا اگر نمی‌خواهی محیط ویژوال استودیو را دستی ست کنی، از اسکریپت آماده استفاده کن:

<div dir="ltr" style="text-align:left">

```powershell
cmd /c build.cmd
```

</div>

خروجی `target\release\DataTracker.exe` است؛ یک فایل مستقل. بیلد اول چند دقیقه طول می‌کشد چون crateها دانلود می‌شوند، ولی بیلدهای بعدی چند ثانیه‌ای هستند.

**ساخت نصب‌کننده (NSIS، کاربر جاری)**

نصب‌کننده با Tauri CLI نسخه‌ی ۲ ساخته می‌شود. یک بار آن را نصب کن (یا مسیر `cargo-tauri.exe` دانلودشده را در `TAURI_CLI_BIN` قرار بده):

<div dir="ltr" style="text-align:left">

```powershell
cargo install tauri-cli --version "^2"
```

</div>

سپس اجرا کن:

<div dir="ltr" style="text-align:left">

```powershell
cmd /c build-setup.cmd
```

</div>

یا مستقیم:

<div dir="ltr" style="text-align:left">

```powershell
cargo tauri build --bundles nsis
```

</div>

فایل نصب در `target\release\bundle\nsis\Data Tracker_2.3.0_x64-setup.exe` ساخته می‌شود و `build-setup.cmd` آن را در `dist\Data-Tracker-v2.3.0-windows-x64-setup.exe` کپی می‌کند. اولین ساخت نصب‌کننده، ابزار NSIS را در حافظه‌ی نهان Tauri دانلود می‌کند.

**درباره‌ی نمودار ۲۴ ساعته**

در حالت پیش‌فرض (*24 Hours*) هر باکت تاریخچه ۱۲۰ ثانیه است، پس در یک `traffic.db` تازه حدود دو دقیقه طول می‌کشد تا دو باکت پر شود. تا آن موقع نمودار از بافر زنده‌ی یک‌ثانیه‌ای داده می‌گیرد تا از همان اول خط رسم شود و دیگر پیام «Waiting for network traffic…» نماند.

<a id="نحوه-ثبت-ترافیک"></a>

### 🔍 ترافیک چطور ثبت می‌شود؟

۱. اگر **Npcap** روی سیستم نصب باشد، اول از آن استفاده می‌شود. فایل `wpcap.dll` در زمان اجرا و به‌صورت داینامیک لود می‌شود؛ یعنی برنامه هیچ وابستگی اجباری به آن ندارد و روی سیستم‌های بدون Npcap هم اجرا می‌شود.  
۲. اگر Npcap نباشد، برنامه با **راو ساکت‌های ویندوز** کار می‌کند: برای هر آدرس IPv4 کامپیوتر یک سوکت `SOCK_RAW` باز می‌کند و `SIO_RCVALL` را فعال می‌کند تا بسته‌های IPv4 را بدون نصب هیچ درایوری ببیند. این حالت به دسترسی Administrator نیاز دارد.

در هر دو حالت، بسته‌ها با `etherparse` تجزیه می‌شوند و به برنامه‌ی فرستنده یا گیرنده نسبت داده می‌شوند (از روی پورت به PID و کش مسیر برنامه‌ها). بعد به WAN و LAN تفکیک می‌شوند و از یک خط لوله‌ی چندمرحله‌ای در SQLite نوشته می‌شوند تا ثبت ترافیک هرگز پشت دیتابیس قفل نشود.

### 🗂 فایل‌هایی که برنامه می‌سازد

همه‌ی این فایل‌ها کنار فایل اجرایی (`DataTracker.exe`) ساخته می‌شوند. در نسخه‌ی نصب‌شده، این فایل‌ها کنار فایل اجرایی در `%LOCALAPPDATA%\Data Tracker` ساخته می‌شوند:

| فایل | کاربرد |
| --- | --- |
| `traffic.db` (+ `-wal`، `-shm`) | تاریخچه‌ی ترافیک در SQLite: زمان، PID، نام برنامه، بایت‌ها، SSID |
| `settings.json` | پوسته، واحد سرعت، مقیاس نمودار، گزینه‌های پاک‌سازی |
| `rules.json` | قانون‌های دستی، پروفایل‌ها و گزارش پاک‌سازی |
| `blocked.json` | برنامه‌های مسدودشده (در شروع دوباره اعمال می‌شوند) |
| `procpaths.json` | کش اسم برنامه به مسیر فایل |
| `qos.json` | سیاست‌های QoS و محدودیت سرعت آپلود هر برنامه |
| `quota_alerts.json` | وضعیت هشدارهای سهمیه (برای جلوگیری از ارسال تکراری) |
| `glasswire-rs.log` | لاگ برنامه برای عیب‌یابی |


### 📦 فناوری‌های استفاده‌شده

- **هسته:** Rust 2021، Tauri 2.12 (سینی، دو پنجره، IPC سراسری)
- **ثبت ترافیک:** `wpcap.dll` با `LoadLibrary` در زمان اجرا + راو ساکت‌های ویندوز (`windows-sys`)
- **تجزیه‌ی بسته:** `etherparse`
- **ذخیره‌سازی:** `rusqlite` (SQLite داخلی، حالت WAL)
- **اطلاعات سیستم:** `sysinfo`، `netstat2`
- **هشدار ایمیلی:** `lettre` (SMTP با TLS)
- **همروندی:** `crossbeam-channel` و صف‌های محدود
- **رابط کاربری:** HTML/CSS/JS ساده، Canvas 2D، بدون فریم‌ورک و بدون مرحله‌ی بیلد
- **بسته‌بندی:** ساخت پرتابل با `cargo build --release`؛ نصب‌کننده‌ی NSIS برای کاربر جاری با Tauri CLI 2.x (`cargo tauri build --bundles nsis`، حالت `currentUser`، رابط نصب انگلیسی و فارسی)

### ⚠️ نکته‌ها و محدودیت‌ها

- **دو نسخه** — فایل پرتابل چیزی نصب نمی‌کند؛ نصب‌کننده برنامه را برای کاربر جاری در `%LOCALAPPDATA%\Data Tracker` نصب می‌کند، میانبر دسکتاپ و منوی شروع می‌سازد و ردیف استاندارد حذف برنامه را در رجیستری می‌نویسد. حذف برنامه، فایل‌ها، هر دو میانبر و ردیف رجیستری را پاک می‌کند.
- **میانبر دسکتاپ** — دکمه‌ی **Desktop Shortcut** داخل برنامه همیشه به فایل اجرایی در حال اجرا (نسخه‌ی پرتابل یا نسخه‌ی نصب‌شده) اشاره می‌کند و فایل `Data Tracker.lnk` موجود روی دسکتاپ را بازنویسی می‌کند. `DataTracker.exe --create-shortcut` همین عملیات را از خط فرمان انجام می‌دهد.
- در حالت راو ساکت فقط بسته‌های **IPv4** دیده می‌شوند؛ با Npcap فریم‌های کامل Ethernet هم قابل مشاهده‌اند.
- قطع‌کردن اینترنت با ساختن قانون در **Windows Firewall** انجام می‌شود، پس برنامه به دسترسی Administrator نیاز دارد.
- ثبت نام Wi-Fi به کارت Wi-Fi و روشن‌بودن سرویس WLAN ویندوز بستگی دارد.
- فایل اجرایی موجود با VS 2026 Enterprise (MSVC 14.50) و Rust 1.100.1 ساخته شده؛ با ابزار جدیدتر هم راحت بیلد می‌شود.

### 🔎 کلمات کلیدی

<div dir="ltr" style="text-align:left">

Data Tracker · Windows network monitor · network traffic monitor · per-app bandwidth usage · data usage tracker · real-time download/upload speed graph · Windows Firewall manager · block app internet access · Wi-Fi SSID traffic tracker · LAN device scanner · ARP scan · connections monitor · process network monitor · quota and alerts · QoS upload limit · portable exe · per-user installer · desktop shortcut · Rust · Tauri 2 · NetLimiter alternative · open source

#network_monitor #traffic_monitor #bandwidth_monitor #data_usage #windows_firewall #network_traffic #wifi_monitor #process_monitor #system_monitor #rust #tauri #windows #desktop_app #portable_app #desktop_shortcut #installer #open_source

</div>

</div>

---

<div align="center">

Made with 🦀 Rust + 🧩 Tauri · UI in plain HTML/CSS/JS · all data stays on your machine.

</div>
