<p align="center">
  <img src="app/src/main/res/drawable-xhdpi/stream_any_banner_art.png" alt="Stream Any Banner" width="720" />
</p>

<h1 align="center">Stream Any</h1>

<p align="center">
  A Pure Liquid Glass streaming client for <strong>Android</strong>, <strong>Android TV</strong>, <strong>Windows</strong>, and <strong>Linux</strong> with 32+ built-in CloudStream repositories, pre-installed Megix Repo providers, and an interactive first-run walkthrough.
</p>

<p align="center">
  <a href="https://github.com/tmk69545-gif/stream-any/releases/tag/v5.2.1">
    <img src="https://img.shields.io/badge/Android-v5.2.1%20APK-34C759?style=for-the-badge&logo=android&logoColor=white" alt="Download Android APK v5.2.1" />
  </a>
  <a href="https://github.com/tmk69545-gif/stream-any/releases/tag/desktop-v0.1.2">
    <img src="https://img.shields.io/badge/Windows-v0.1.2%20Setup%20.exe-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Download Windows Installer v0.1.2" />
  </a>
  <a href="https://github.com/tmk69545-gif/stream-any/releases/tag/desktop-v0.1.2">
    <img src="https://img.shields.io/badge/Linux-v0.1.2%20.deb%20%7C%20.tar.gz-FCC624?style=for-the-badge&logo=linux&logoColor=black" alt="Download Linux v0.1.2" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-GPL--3.0-blue?style=for-the-badge" alt="License GPL-3.0" />
  </a>
</p>

---

## Downloads

| Platform | Package | Version | Notes |
| --- | --- | --- | --- |
| **Android & Android TV** | [`StreamAny-5.2.1.apk`](https://github.com/tmk69545-gif/stream-any/releases/download/v5.2.1/StreamAny-5.2.1.apk) | `v5.2.1` | Signed APK (Android 6.0+) |
| **Windows (Installer)** | [`StreamAny-Setup-x86_64-v0.1.2.exe`](https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Setup-x86_64-v0.1.2.exe) | `desktop-v0.1.2` | All-in-one: bundled **OpenJDK 17**, **FFmpeg**, native Windows audio & `cs3-host` |
| **Windows (Portable)** | [`StreamAny-Windows-x86_64-v0.1.2.zip`](https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Windows-x86_64-v0.1.2.zip) | `desktop-v0.1.2` | No install needed — extract & run `StreamAny.exe` |
| **Linux (Ubuntu / Debian)** | [`StreamAny-Linux-x86_64-v0.1.2.deb`](https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Linux-x86_64-v0.1.2.deb) | `desktop-v0.1.2` | Bundles `cs3-host-all.jar` |
| **Linux (Portable)** | [`StreamAny-Linux-x86_64-v0.1.2.tar.gz`](https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Linux-x86_64-v0.1.2.tar.gz) | `desktop-v0.1.2` | Works on any x86_64 distro |

---

## Features

### Android & Android TV
- **Pure Liquid Glass UI** — Apple-inspired translucent frosted surfaces, diagonal specular rims, adaptive Haze blur, floating glass bottom navigation capsule, and tactile press/focus animations (`liquid_touch_scale`).
- **Pre-installed Megix Repo** — Bundled out of the box with 5 ready-to-stream providers (`Bollyflix`, `CineStream`, `MoviesDrive`, `Moviesmod`, `VegaMovies`) plus automatic online updates. User deletions are respected.
- **32+ Built-in Repositories** — Curated live repositories available directly in **Settings → Extensions**.
- **Upgraded Movie & Series Info Pages** — Elevated poster hero, frosted metadata pills, Liquid Glass synopsis card, tactile episode cards, quick circular top actions, and pill CTAs for Watch / Resume / Next Episode.
- **Redesigned Setup & Home Guide** — All 5 setup screens use Stream Any Liquid Glass styling, followed by a 5-step first-time Home Screen walkthrough with progress dots, tips, and a **Skip** button (replayable anytime via **Settings → Updates → Home Screen Guide**).
- **8 Profile Accent Themes** — Liquid Glass avatar presets and matching profile theme accents.
- **Clean, Ad-Free Experience** — No ads, no tracking/analytics, Chromecast, and offline downloads.

### Desktop (Windows & Linux — Native Rust)
- **CloudStream-Only `.cs3` Support** — Runs real CloudStream plugins through the bundled `cs3-host` JVM bridge across 32 built-in repositories (Megix pre-installed).
- **Built-in Player & Disk Cache** — Hardware-accelerated OpenGL YUV420P playback, 1 MiB chunked disk cache with background prefetch & seek-bar cache spans, auto-switch across failed mirrors while preserving resume position, embedded & external subtitles (SRT/WebVTT/ASS), multi-audio track switching, and `Auto` / `240p`–`4K` quality options.
- **Windows Zero-Setup Bundle** — Includes a trimmed **OpenJDK 17 Runtime** (`jre\`), **FFmpeg** (`ffmpeg.exe` + `ffprobe.exe`), and **native Windows audio** (`winmm.dll` / `waveOut`) — no separate Java or FFmpeg install needed.
- **Smooth Animations & Low Memory** — Scroll-linked hero parallax, kinetic inertia scrolling, damped spring glass navigation, pre-sized `260×380` JPEG poster caching, viewport culling across Home rows, live RAM readout, and external player fallback (`mpv`, `vlc`, `ffplay`).
- **Themes & Support** — Pure Dark, AMOLED Black, Light, Dracula, Silent Blue, and Lavender modes with accent presets, plus native UPI QR support popup (`8271390895@ybl`).

---

## Installation

### Android & Android TV

1. Open the [**Android Release (`v5.2.1`)**](https://github.com/tmk69545-gif/stream-any/releases/tag/v5.2.1) and download **`StreamAny-5.2.1.apk`**.
2. Enable **Install from unknown sources** for your browser or file manager if prompted.
3. Install the APK on your Android phone (Android 6.0+) or Android TV.
4. Launch **Stream Any**, complete or skip the setup & Home Screen guide, and start streaming with the pre-installed Megix providers.

### Windows (x86_64)

No separate Java or FFmpeg installation is required — **OpenJDK 17**, **FFmpeg**, and **native Windows audio** are built into both Windows packages.

#### Option 1: Setup Installer (`.exe`, recommended — per-user, no admin required)
Run in **PowerShell**:
```powershell
curl.exe -L -o "$env:TEMP\StreamAny-Setup-x86_64-v0.1.2.exe" `
  "https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Setup-x86_64-v0.1.2.exe"

# Optional: verify SHA-256 checksum
Get-FileHash -Algorithm SHA256 "$env:TEMP\StreamAny-Setup-x86_64-v0.1.2.exe"

# Launch installer (or add /S for silent install)
Start-Process "$env:TEMP\StreamAny-Setup-x86_64-v0.1.2.exe"
```
Installs to `%LOCALAPPDATA%\Programs\StreamAny` with optional Start Menu & Desktop shortcuts and an entry in **Apps & Features**.

#### Option 2: Portable Zip (`.zip`, no installation)
Run in **PowerShell**:
```powershell
curl.exe -L -o "$env:TEMP\StreamAny-Windows-x86_64-v0.1.2.zip" `
  "https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Windows-x86_64-v0.1.2.zip"

Expand-Archive -Path "$env:TEMP\StreamAny-Windows-x86_64-v0.1.2.zip" `
  -DestinationPath "$env:LOCALAPPDATA\Programs\StreamAny-Portable" -Force

Start-Process "$env:LOCALAPPDATA\Programs\StreamAny-Portable\StreamAny.exe"
```
*(User data and settings are stored in `%APPDATA%\stream-any`.)*

### Linux (x86_64)

Linux requires **Java 17+**, **FFmpeg**, and **PipeWire (`pw-cat`)** or **ALSA (`aplay`)** for built-in audio (`mpv` or `vlc` optional for external playback).

#### Option 1: Ubuntu / Debian (`.deb`, recommended)
```bash
# 1. Install runtime dependencies (skip if already installed)
sudo apt update && sudo apt install -y openjdk-17-jre ffmpeg pipewire-audio-client-libraries

# 2. Download Stream Any Desktop .deb
curl -fL -o /tmp/StreamAny-Linux-x86_64-v0.1.2.deb \
  "https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Linux-x86_64-v0.1.2.deb"

# 3. Optional: verify SHA-256 checksum
echo "f3339dea61463b0746c68596d0d8f016c29e283d7aba75caf449a41d84dda77c  /tmp/StreamAny-Linux-x86_64-v0.1.2.deb" | sha256sum -c -

# 4. Install and launch
sudo apt install -y /tmp/StreamAny-Linux-x86_64-v0.1.2.deb
stream-any
```
*(Uninstall anytime with `sudo apt remove stream-any`.)*

#### Option 2: Portable Tarball (`.tar.gz`, any x86_64 distro)
```bash
# 1. Download and extract
curl -fL -o /tmp/StreamAny-Linux-x86_64-v0.1.2.tar.gz \
  "https://github.com/tmk69545-gif/stream-any/releases/download/desktop-v0.1.2/StreamAny-Linux-x86_64-v0.1.2.tar.gz"
mkdir -p ~/.local/opt && tar -xzf /tmp/StreamAny-Linux-x86_64-v0.1.2.tar.gz -C ~/.local/opt

# 2. Optional: verify SHA-256 checksum
echo "f28b53e08d91da9a40e2002e7c0b940324487fd8b7d7bc5894ff6e0e95b69789  /tmp/StreamAny-Linux-x86_64-v0.1.2.tar.gz" | sha256sum -c -

# 3. Launch
~/.local/opt/stream-any-linux-x86_64/stream-any
```
*(Fedora/Arch equivalents for runtime dependencies: `sudo dnf install java-17-openjdk ffmpeg pipewire-utils` or `sudo pacman -S jre17-openjdk ffmpeg pipewire-audio`.)*

For full desktop details, SHA-256 checksums, and build-from-source instructions, see [`desktop-rust/README.md`](desktop-rust/README.md).

---

**GNU General Public License v3.0** — see [`LICENSE`](LICENSE) for full terms.
