<div align="center">

<img src="icons/icon.ico" width="88" alt="Data Tracker" />

# Data Tracker

**See where your internet really goes — and decide which apps are allowed to use it.** Live speed graph, per-app usage, daily and monthly history, a small always-on-top mini graph, and one switch to cut any app off. Free, local, and ready in a double-click.

[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?logo=windows&logoColor=white)](#requirements)
[![License](https://img.shields.io/badge/License-MIT-22c55e)](LICENSE)
[![Size](https://img.shields.io/badge/portable-13.1%20MB%20%C2%B7%20setup%203.3%20MB-8b5cf6)](#download)
[![Release](https://img.shields.io/github/v/release/MohammadSQ2/data-tracker?label=release&color=22c55e)](https://github.com/MohammadSQ2/data-tracker/releases/latest)

[**English**](#english) · [**فارسی**](#فارسی) · [**Website**](https://mohammadsq2.github.io/data-tracker/)

</div>

---

## Screenshots / تصاویر

| Traffic Monitor | Protect |
| :---: | :---: |
| ![Traffic Monitor](docs/screenshots/01-traffic-monitor.webp) | ![Protect](docs/screenshots/02-protect.webp) |
| **History — daily calendar & Wi-Fi profiles** | **Firewall rules** |
| ![History](docs/screenshots/03-history.webp) | ![Firewall](docs/screenshots/04-firewall.webp) |
| **Connections** | **LAN devices** |
| ![Connections](docs/screenshots/05-connections.webp) | ![Network](docs/screenshots/06-network.webp) |
| **Dark theme** | **Mini graph (always on top)** |
| ![Dark theme](docs/screenshots/07-dark-theme.webp) | ![Mini graph](docs/screenshots/08-mini-graph.webp) |

---

<a id="english"></a>

## English

**Data Tracker is the friendly little dashboard that answers one question: what is my internet doing right now — and who is using it?** It shows live download and upload speed, tracks how much data every app uses, remembers your usage day by day and month by month (even split by Wi-Fi network), and lets you cut any app off the internet with a single switch.

No account, no cloud, no mystery background service. Just one small Windows app that keeps your numbers on your own PC.

### ❤️ Why Data Tracker?

- **You can finally see who's eating your connection.** When the internet feels slow, the live graph and the per-app list tell you in seconds whether it's a game update, a browser tab or that one app you forgot about.
- **Your data cap stops surprising you.** Daily and monthly quotas with alerts — and optional email notifications — so you find out before the limit is gone, not after.
- **You're in control of your own PC.** Block incoming or outbound traffic for any app with one switch, save profiles for home, work or travel, and see every firewall rule the app created.
- **It stays out of your way.** Close the window and it keeps running quietly in the tray. A tiny always-on-top mini graph keeps the live speed and today's total in sight.
- **Your data never leaves your computer.** Everything is stored locally next to the app — no cloud sync, no telemetry.

### 💡 Everyday scenarios

- **The internet is crawling — who's to blame?** Watch the live graph and sort the app list by usage. There it is: `steam.exe` downloading a game, or a browser tab left playing video.
- **An app keeps updating itself behind your back?** Flip its outbound switch off in **Protect**. It stays offline until you say otherwise.
- **On a metered connection?** Pick a day in **History** and see exactly which apps used the most data, or check the **Network Profiles** view to compare home Wi-Fi with your phone hotspot.
- **Curious where an app connects?** **Connections** lists live TCP/UDP sessions with the app name and remote address.
- **What's on my home network?** **Network** shows the devices around you — IP, MAC address and manufacturer.

### ✨ What you get

- **📈 Live traffic graph** — animated download/upload speed chart. Hover for exact values, drag to zoom into any moment, click to reset.
- **🧮 Per-app usage** — every running app with session total, period total and live speed. Search, sort, open its folder, or end the process right from the list.
- **🛡 Protect** — block incoming or outbound traffic per app with one switch, add manual rules, use profiles (Home / Office / …), an IP blocklist, bulk actions and a one-click **Block All**.
- **🕘 History** — a daily calendar of recorded traffic, per-app share bars, an hourly graph for any app on any day, plus monthly and yearly summaries.
- **📶 Wi-Fi tracking** — every byte is recorded under the network it travelled on, so you can compare home, work and hotspot usage.
- **🔥 Firewall rules** — every rule the app created in Windows Firewall, filterable and removable in place.
- **🔌 Connections** — live TCP/UDP connections with the owning app, local and remote endpoint and connection state.
- **🌐 Network devices** — the devices found on your local network with IP, MAC and vendor.
- **📊 Quotas, alerts & QoS** — daily or monthly data quotas with alerts and optional email notifications; per-app priority or upload limits through Windows QoS policies.
- **🪟 Tray & mini graph** — closing the window hides it to the tray; the tiny always-on-top **Mini Graph** shows live speed and today's total.
- **🖥 One-click desktop shortcut** — the **Desktop Shortcut** button in the top bar works from every view and points at the copy you're running.
- **📦 Two editions** — a portable `DataTracker.exe` (~13.1 MB) you can run from anywhere, or a small per-user installer (~3.3 MB) with Start Menu and Desktop shortcuts and a clean uninstall entry (no admin rights needed to install).
- **🚀 Runs itself when you want** — optional autostart at sign-in, active-app cleanup, and automatic UAC elevation when needed.
- **💾 100% local** — all history and settings live on your PC; no account, no cloud.

### ⬇️ Download

| File | What it is |
| --- | --- |
| `DataTracker.exe` | **Portable** — one standalone executable (~13.1 MB); double-click to run, nothing gets installed (v2.3.0) |
| `Data-Tracker-v2.3.0-windows-x64-setup.exe` | **Installer** — per-user setup (~3.3 MB); installs to `%LOCALAPPDATA%\Data Tracker`, adds Desktop and Start Menu shortcuts and a Data Tracker entry under *Settings → Apps* for clean uninstalling |
| `Data-Tracker-v2.3.0-windows-x64.zip` | **Source archive** — full source tree + `dist/DataTracker.exe` + the setup installer (~8.9 MB) |

Both editions are also kept in the repository under `dist/`:

```text
dist/DataTracker.exe
dist/Data-Tracker-v2.3.0-windows-x64-setup.exe
```

<a id="requirements"></a>

**Requirements**

- Windows 10 or 11, 64-bit
- Administrator rights to run the app — needed for packet capture and Windows Firewall rules; the app asks for it through UAC by itself
- WebView2 Runtime — already there on Windows 11 and up-to-date Windows 10
- Npcap is **not** required — it's used if present, otherwise Data Tracker captures traffic on its own

### 🚀 Quick start

1. Download `DataTracker.exe` for the portable edition, or `Data-Tracker-v2.3.0-windows-x64-setup.exe` for the installer.
2. Portable: double-click the exe. Installer: run the setup and follow the wizard. Either way, accept the UAC prompt so capture and firewall rules work.
3. Watch **Traffic Monitor** fill up, then head to **Protect** and flip the switch on any app you want to keep offline.
4. Want a shortcut? Click **Desktop shortcut** in the top bar from any view — `Data Tracker.lnk` appears on your Desktop pointing at the copy you're running.
5. Closing the window leaves it running in the tray; tray menu → **Quit** really exits.

### 🧩 Works with your Windows

- **Windows 10 and 11 (64-bit)** — both editions run without any extra runtime on a normal PC.
- **No Npcap needed** — if it's installed it gets used; if not, capture still works out of the box.
- **Both Wi-Fi and Ethernet**, with Wi-Fi names recorded per network when a Wi-Fi adapter is present.
- **Portable or installed** — move `DataTracker.exe` on a USB stick with its data, or install it once for your user account.

### 🛠 For developers

<details>
<summary><b>Build from source &amp; command line</b></summary>

**Prerequisites:** Rust (stable, `x86_64-pc-windows-msvc`), Visual Studio Build Tools with the **C++** workload, and WebView2 (already on Windows 10/11). No Node.js is needed. Building the installer also needs the Tauri CLI 2.x.

**Portable build**

```powershell
cargo build --release
```

or simply `cmd /c build.cmd` — the output is `target\release\DataTracker.exe`.

**Installer build (NSIS, per-user)**

```powershell
cargo install tauri-cli --version "^2"
cmd /c build-setup.cmd
```

The setup lands in `src-tauri` build output (`target\release\bundle\nsis\`), and `build-setup.cmd` copies it to `dist\Data-Tracker-v2.3.0-windows-x64-setup.exe`.

**Command line**

```powershell
DataTracker.exe --version
DataTracker.exe --create-shortcut
DataTracker.exe --autostart
```

`--create-shortcut` writes `Data Tracker.lnk` to the Desktop; `--autostart` starts hidden to the tray, ready for a Windows sign-in task.

</details>

---

<a id="فارسی"></a>

<div dir="rtl">

## فارسی

**داشبورد Data Tracker همون برنامه‌ی ساده و دوست‌داشتنی‌ایه که جواب یک سؤال رو می‌ده: اینترنت من همین الان داره چیکار می‌کنه و کی داره ازش استفاده می‌کنه؟** سرعت لحظه‌ای دانلود و آپلود رو نشون می‌ده، مصرف داده‌ی هر برنامه رو حساب می‌کنه، مصرف روزانه و ماهانه‌ات رو یادش می‌مونه (حتی به تفکیک شبکه‌ی Wi-Fi) و می‌ذاره هر برنامه‌ای رو با یک کلید از اینترنت قطع کنی.

نه حساب کاربری می‌خواد، نه فضای ابری و نه سرویس مخفی‌ای که پشت سرت بدوه. فقط یک برنامه‌ی کوچک ویندوزی که همه‌ی عدد و رقم‌ها رو روی همون کامپیوتر خودت نگه می‌داره.

### ❤️ چرا Data Tracker؟

- **بالاخره می‌فهمی کی داره اینترنتت رو می‌خوره.** وقتی اینترنت کند می‌شه، نمودار زنده و لیست برنامه‌ها توی چند ثانیه می‌گن تقصیر آپدیت بازی است، یک تب مرورگر یا اون برنامه‌ای که یادت رفته.
- **دیگه سقف حجم غافلگیرت نمی‌کنه.** سقف روزانه و ماهانه با هشدار — و در صورت تمایل ایمیل هم بفرست — تا قبل از تموم‌شدن حجم خبردار بشی، نه بعدش.
- **کنترل دست خودت است.** اینترنت ورودی یا خروجی هر برنامه رو با یک کلید ببند، برای خونه، محل کار یا سفر پروفایل بساز و همه‌ی قانون‌هایی که برنامه ساخته رو ببین.
- **سر راهت سبزه.** پنجره رو ببند، توی سینی سیستم بی‌صدا ادامه می‌ده. مینی‌گراف کوچک همیشه‌روی‌صفحه هم سرعت و مصرف امروز رو دم دستت نگه می‌داره.
- **داده‌هات از کامپیوترت بیرون نمی‌ره.** همه‌چیز کنار خود برنامه ذخیره می‌شه؛ نه همگام‌سازی ابری، نه تلمتری.

### 💡 چند مثال از کاربرد واقعی

- **اینترنت خیلی کند شده و نمی‌دونی تقصیر کیه؟** نمودار زنده رو ببین و لیست برنامه‌ها رو بر اساس مصرف مرتب کن. مثلاً می‌بینی `steam.exe` داره بازی آپدیت می‌کنه یا یک تب مرورگر داره ویدیو پخش می‌کنه.
- **یک برنامه داره پشت سرت خودش رو آپدیت می‌کنه؟** توی **Protect** کلید خروجش رو ببند؛ تا خودت دوباره اجازه ندی راهی اینترنت نمی‌شه.
- **اینترنتت حجمیه؟** توی **History** یک روز رو انتخاب کن و ببین کدوم برنامه‌ها بیشترین داده رو خوردن، یا توی بخش **Network Profiles** مصرف روی Wi-Fi خونه و هاتفون رو با هم مقایسه کن.
- **می‌خوای بدونی یک برنامه به کجا وصل می‌شه؟** بخش **Connections** اتصال‌های زنده‌ی TCP و UDP رو با اسم برنامه و آدرس مقصد نشون می‌ده.
- **چه دستگاه‌هایی روی مودم هستن؟** بخش **Network** دستگاه‌های اطرافت رو با IP، آدرس MAC و نام سازنده نشون می‌ده.

### ✨ چه چیزهایی می‌گیری

- **📈 نمودار زنده‌ی ترافیک** — سرعت دانلود و آپلود به‌صورت لحظه‌ای و متحرک. با نگه‌داشتن ماوس مقدار دقیق رو ببین، با کشیدن روی هر بازه‌ای زوم کن و با یک کلیک برگرد.
- **🧮 مصرف هر برنامه** — همه‌ی برنامه‌های در حال اجرا با مصرف این جلسه، مصرف این دوره و سرعت لحظه‌ای. جست‌وجو و مرتب‌سازی کن، پوشه‌اش رو باز کن یا همان‌جا ببندش.
- **🛡 Protect** — قطع اینترنت ورودی یا خروجی هر برنامه با یک کلید، قانون دستی، پروفایل‌های آماده (خونه / محل کار / ...)، فهرست سیاه IP، عمل‌های گروهی و حالت **Block All**.
- **🕘 History** — تقویم روزانه‌ی ترافیک ثبت‌شده، سهم هر برنامه، نمودار ساعتی هر برنامه در هر روز و خلاصه‌ی ماهانه و سالانه.
- **📶 ثبت به تفکیک Wi-Fi** — هر بایت زیر اسم شبکه‌ای که روش رد شده ثبت می‌شه تا مصرف خونه، محل کار و هاتفون رو مقایسه کنی.
- **🔥 قانون‌های فایروال** — همه‌ی قانون‌هایی که برنامه در Windows Firewall ساخته، با فیلتر و امکان حذف همان‌جا.
- **🔌 اتصال‌ها** — اتصال‌های زنده‌ی TCP و UDP با برنامه‌ی صاحب اتصال، آدرس و پورت محلی و مقصد و وضعیت اتصال.
- **🌐 دستگاه‌های شبکه** — دستگاه‌های شبکه‌ی محلی با IP، آدرس MAC و نام سازنده.
- **📊 سهمیه، هشدار و QoS** — سقف داده‌ی روزانه یا ماهانه با هشدار و در صورت تمایل ایمیل؛ اولویت یا محدودیت سرعت آپلود هر برنامه از طریق سیاست‌های QoS ویندوز.
- **🪟 سینی سیستم و مینی‌گراف** — بستن پنجره یعنی می‌ره توی سینی؛ مینی‌گراف کوچک همیشه‌روی‌صفحه سرعت لحظه‌ای و مصرف امروز رو نشون می‌ده.
- **🖥 میانبر دسکتاپ یک‌کلیکی** — دکمه‌ی **Desktop Shortcut** توی نوار بالا از هر صفحه‌ای در دسترسه و به همون نسخه‌ای اشاره می‌کنه که داری اجراش می‌کنی.
- **📦 دو نسخه** — فایل پرتابل `DataTracker.exe` (حدود ۱۳٫۱ مگابایت) که از هر جایی اجرا می‌شه، یا نصب‌کننده‌ی سبک کاربر جاری (حدود ۳٫۳ مگابایت) با میانبر دسکتاپ و استارت‌منو و حذف تمیز (نصبش ادمین نمی‌خواد).
- **🚀 هر جور بخوای خودش راه می‌افته** — اجرای خودکار موقع ورود به ویندوز، پاک‌سازی برنامه‌های بی‌استفاده و درخواست خودکار دسترسی Administrator در صورت نیاز.
- **💾 کاملاً محلی** — همه‌ی تاریخچه و تنظیمات روی کامپیوتر خودت می‌مونه؛ نه حساب کاربری، نه فضای ابری.

### ⬇️ دانلود

| فایل | توضیح |
| --- | --- |
| `DataTracker.exe` | **پرتابل** — یک فایل اجرایی مستقل (حدود ۱۳٫۱ مگابایت)؛ دوبار کلیکش می‌کنی و اجرا می‌شه، چیزی هم نصب نمی‌شه (نسخه‌ی ۲٫۳٫۰) |
| `Data-Tracker-v2.3.0-windows-x64-setup.exe` | **نصب‌کننده** — نصب برای کاربر جاری (حدود ۳٫۳ مگابایت)؛ توی `%LOCALAPPDATA%\Data Tracker` نصب می‌شه، میانبر دسکتاپ و استارت‌منو می‌سازه و توی *تنظیمات → برنامه‌ها* برای حذف ثبت می‌شه |
| `Data-Tracker-v2.3.0-windows-x64.zip` | **بسته‌ی سورس** — سورس کامل + `dist/DataTracker.exe` + نصب‌کننده (حدود ۸٫۹ مگابایت) |

هر دو نسخه توی مخزن هم زیر پوشه‌ی `dist/` هستن:

<div dir="ltr" style="text-align:left">

```text
dist/DataTracker.exe
dist/Data-Tracker-v2.3.0-windows-x64-setup.exe
```

</div>

**چی لازم داری**

- ویندوز ۱۰ یا ۱۱، ۶۴ بیتی
- دسترسی Administrator برای اجرای برنامه — برای ثبت ترافیک و قانون‌های فایروال ویندوز لازمه؛ خود برنامه از طریق UAC درخواستش می‌کنه
- WebView2 Runtime — روی ویندوز ۱۱ و ویندوز ۱۰ به‌روز از قبل هست
- Npcap **لازم نیست** — اگه نصب باشه ازش استفاده می‌کنه، وگرنه Data Tracker خودش ترافیک رو می‌گیره

### 🚀 شروع سریع

۱. فایل `DataTracker.exe` رو برای نسخه‌ی پرتابل دانلود کن، یا نصب‌کننده‌ی `Data-Tracker-v2.3.0-windows-x64-setup.exe` رو بگیر.  
۲. پرتابل: روی فایل اجرایی دوبار کلیک کن. نصب‌کننده: فایل setup رو اجرا کن و مراحلش رو برو جلو. توی هر دو حالت تأیید UAC رو بزن تا ثبت ترافیک و قانون‌های فایروال کار کنن.  
۳. نمودار توی **Traffic Monitor** جان می‌گیره؛ بعد برو به **Protect** و کلید هر برنامه‌ای که می‌خوای آفلاین بمونه رو ببند.  
۴. میانبر می‌خوای؟ از هر صفحه‌ای دکمه‌ی **Desktop shortcut** توی نوار بالا رو بزن تا `Data Tracker.lnk` روی دسکتاپت ساخته بشه و به همین نسخه‌ای که داری اجراش می‌کنی اشاره کنه.  
۵. بستن پنجره برنامه رو توی سینی سیستم نگه می‌داره؛ برای خروج کامل از منوی سینی گزینه‌ی **Quit** رو بزن.

### 🧩 با کدام ویندوزها کار می‌کنه؟

- **ویندوز ۱۰ و ۱۱ (۶۴ بیتی)** — هر دو نسخه روی یک کامپیوتر معمولی بدون نصب اضافه اجرا می‌شن.
- **به Npcap نیازی نیست** — اگه نصب باشه ازش استفاده می‌کنه، وگرنه ثبت ترافیک بدون هیچ نصب اضافه کار می‌کنه.
- **Wi-Fi و کابل، هر دو** — و اسم شبکه‌ی Wi-Fi برای هر ترافیک ثبت می‌شه.
- **پرتابل یا نصب‌شده** — فایل پرتابل رو با داده‌هاش روی فلش ببر، یا یک بار برای حساب کاربری خودت نصبش کن.

### 🛠 برای توسعه‌دهنده‌ها

<details>
<summary><b>ساخت از روی سورس و خط فرمان</b></summary>

**پیش‌نیازها:** Rust (stable، `x86_64-pc-windows-msvc`)، Visual Studio Build Tools با workload **C++** و WebView2 (روی ویندوز ۱۰/۱۱ از قبل هست). به Node.js نیازی نیست. برای ساخت نصب‌کننده به Tauri CLI نسخه‌ی ۲ هم نیاز داری.

**ساخت نسخه‌ی پرتابل**

<div dir="ltr" style="text-align:left">

```powershell
cargo build --release
```

</div>

یا ساده‌تر: `cmd /c build.cmd` — خروجی `target\release\DataTracker.exe` هست.

**ساخت نصب‌کننده (NSIS، کاربر جاری)**

<div dir="ltr" style="text-align:left">

```powershell
cargo install tauri-cli --version "^2"
cmd /c build-setup.cmd
```

</div>

فایل نصب توی خروجی بیلد ساخته می‌شه (`target\release\bundle\nsis\`) و `build-setup.cmd` کپیش می‌کنه توی `dist\Data-Tracker-v2.3.0-windows-x64-setup.exe`.

**خط فرمان**

<div dir="ltr" style="text-align:left">

```powershell
DataTracker.exe --version
DataTracker.exe --create-shortcut
DataTracker.exe --autostart
```

</div>

`--create-shortcut` فایل `Data Tracker.lnk` رو روی دسکتاپ می‌سازه و `--autostart` برنامه رو مخفی در سینی بالا می‌آره، آماده برای تسک ورود به ویندوز.

</details>

</div>

---

<div align="center">

Made for Windows · all data stays on your machine.

</div>
