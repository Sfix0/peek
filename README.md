# Peek

> Fast, lightweight, and smart screenshot tool for Windows — built in pure **Rust** with a **D3D11 + egui** overlay (~33 ms launch), built-in annotations, and direct capture of occluded windows.

<p align="center">
  <img src=".github/assets/banner.png" alt="Peek — Fast, lightweight & smart screenshot tool for Windows" />
</p>

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6?logo=windows)](https://github.com/Sfix0/peek)
[![Language: Rust](https://img.shields.io/badge/Language-Rust-EA580C?logo=rust)](Cargo.toml)
[![Overlay: D3D11 + egui](https://img.shields.io/badge/Overlay-D3D11%20%2B%20egui-FB923C)](Cargo.toml)
[![Overlay Launch: ~33 ms](https://img.shields.io/badge/Overlay%20Launch-~33%20ms-22C55E)](CHANGELOG.md)
[![Locales: 7 Languages](https://img.shields.io/badge/Locales-7%20Languages-38BDF8)](Assets/Locales/)

---

## <img src=".github/assets/icons/star.svg" width="20" height="20"> Key Highlights

* **Instant D3D11 Overlay (~33 ms Launch):** Uses a persistent hidden Win32 window with a minimal custom **D3D11 `egui` renderer** (`vs_4_0`/`ps_4_0`) and a shared `ID3D11Device` reused across DXGI capture and rendering — cutting overlay launch time from **~299 ms** to **~33 ms** (~9× faster). Frame latency is capped with `SetMaximumFrameLatency(1)` + `Present(1, 0)` and a real hardware Win32 `HCURSOR` crosshair for zero-lag tracking.
* **DXGI Desktop Duplication & Game Support:** Captures via `IDXGIOutputDuplication` (D3D11/DXGI) with multi-monitor, rotation (`0/90/180/270°`), and basic HDR → sRGB support, automatically falling back to GDI `BitBlt` when needed. Optional **Run as Administrator** and **Restore Focus** toggles handle elevated and fullscreen games (e.g. DirectInput titles).
* **Window Framing & Titlebar Cropping:** Dedicated **Window** settings tab with a sticky live preview for **border inset** (`Auto`/`Manual 0–20 px`), **Windows 11 DWM rounded corners** (`Auto`/`Off`/`Custom 0–32 px`), **corner fill** (`Clear` alpha or `Auto` edge-color match, optionally applied on clipboard copy too), and **standard Win32 titlebar cropping** (automatically ignoring custom frameless titlebars).
* **Direct Occluded Window Capture:** Double-click any window to snap precisely to its visual bounds (`DwmGetWindowAttribute`, excluding invisible Windows 10/11 drop shadows). If the window is partially or fully covered by other windows, Peek renders it directly via `PrintWindow(PW_RENDERFULLCONTENT)` (with `WM_PRINT` fallback) **without bringing it to the foreground or stealing focus**.
* **Built-in Annotation Tools:** Draw **Arrows**, **Rectangles**, **Freehand Pen**, **Highlighter**, **Text** (with live width-constrained wrapping matching final rasterization), and **Pixelate/Blur** directly inside the selection overlay, with customizable color palette, brush size (or mouse wheel), and `Ctrl+Z` undo.
* **Clean, Distraction-Free Overlay:** Dimmed backdrop, crisp pixel dimensions readout, high-contrast hardware crosshair, 8-point resize handles, floating Lucide icon toolbars, and zero noisy hover highlights.
* **Flexible Hotkeys & Saving:** Supports both **single-key** (e.g. `PrintScreen`, `Insert`, `F1`) and **combo** (e.g. `Alt + F1`, `Ctrl + Shift + S`) triggers. Save as **PNG** or **JPEG** (configurable quality) with timestamp or sequential counter naming, or copy straight to clipboard.
* **Modern Settings UI, Logs & 7 Languages:** Native-feeling Dark, Light, and System themes, an optional **Logs** tab with a built-in monospace log viewer (`peek.log`, 512 KB rotation), and **7 built-in languages** (`en`, `uk`, `de`, `es`, `fr`, `pl`, `pt`) with hot-reloadable `.lang` files in `Assets/Locales/`.

---

## <img src=".github/assets/icons/speed.svg" width="20" height="20"> Resource Footprint

Measured on Windows 11 (1920×1080, RTX 3060, v0.1.5 release build, persistent D3D11 overlay host):

| State | Working Set | Private (Commit) | Launch / CPU | Notes |
|:---|:---:|:---:|:---:|:---|
| **Background Daemon (before 1st shot)** | **37.8 MB** | **52.9 MB** | 0% CPU | Persistent Win32 loop + shared `ID3D11Device` |
| **Selection Overlay (D3D11)** | **71.1 MB** | **90.4 MB** | **~33 ms** launch / 0% idle | Down from ~299 ms & 100.8 MB WS in v0.1.4 |
| **Background Daemon (after overlay)** | **63.3 MB** | **82.4 MB** | 0% CPU | Textures freed on hide; D3D11 device stays warm |
| **Settings Window (`eframe`/`glow`)** | **~34.8 MB** | — | 0% idle | Runs in a separate short-lived process |

---

## <img src=".github/assets/icons/keyboard.svg" width="20" height="20"> Shortcuts & Controls

| Action | Shortcut / Gesture |
|:---|:---|
| **Snap to Window (even if occluded)** | **Double-click** on window |
| **Select Entire Screen** | **`Ctrl + A`** |
| **Copy to Clipboard & Close** | **`Ctrl + C`** |
| **Save to File & Close** | **`Ctrl + S`** |
| **Undo Last Annotation** | **`Ctrl + Z`** |
| **Adjust Tool Size** | **Mouse wheel** |
| **Deselect Active Drawing Tool** | **Right-click** |
| **New Line in Text Tool** | **`Shift + Enter`** |
| **Cancel / Close Overlay** | **`Esc`** |

---

## <img src=".github/assets/icons/settings.svg" width="20" height="20"> CLI & Configuration

Peek stores its settings in `config.toml` next to the executable (auto-created on first launch) and can also be configured visually via **Tray → Settings...**:

```bash
peek.exe              # Start background tray daemon
peek.exe --overlay    # Open screenshot overlay immediately (-o)
peek.exe --settings   # Open settings window directly (-s)

peek.exe --help       # Show CLI help
peek.exe windows      # List visible windows (--json supported)
peek.exe monitors     # List connected monitors (--json supported)
peek.exe shot         # Take a headless screenshot (use --screen, --active, --window, --hwnd, --monitor, --region, --out, --clip, --delay, --grid [STEP], --crop-titlebar / --no-crop-titlebar, --restore, --settle <MS>, --json)
```

> **Minimized windows:** when `--window`, `--pid` or `--hwnd` points at a minimized window, Peek refuses unless `--restore` is passed. With `--restore` it momentarily shows the window **without stealing focus**, captures it, then minimizes it again. Use `--settle <MS>` (default `250`) to tune how long it waits for a repaint.

> **Note (Windows CLI output):** Because `peek.exe` is built with `windows_subsystem = "windows"` (no console window), `cmd` and PowerShell do not wait on plain `>` redirection (`peek.exe windows > out.txt`). Use a pipe (`.\peek.exe windows | Out-File out.txt` / `.\peek.exe windows | Out-String`) or `Start-Process -Wait -RedirectStandardOutput` when capturing output.

---

## <img src=".github/assets/icons/folder.svg" width="20" height="20"> Project Structure

```text
peek/
├── .github/assets/   # README banner & section icons
├── Assets/
│   ├── Locales/      # Plain-text runtime translations (en, uk, de, es, fr, pl, pt)
│   ├── lucide.ttf    # Embedded Lucide icon font
│   └── peek.ico      # Application icon embedded into peek.exe
├── src/
│   ├── i18n/         # Locale loader & embedded fallbacks
│   ├── overlay/      # D3D11 egui renderer, persistent Win32 host, selection & annotations
│   ├── settings/     # Settings UI (General, Capture, Window, Hotkeys, Saving, Logs, Guide, About)
│   ├── win_util/     # Win32 capture (DXGI + GDI), DWM bounds, log rotation, dialogs & elevation
│   ├── cli.rs        # Headless CLI (windows, monitors, shot, --grid, --crop-titlebar, --restore, --json)
│   ├── config.rs     # TOML configuration
│   ├── grid.rs       # Coordinate ruler canvas & grid overlay
│   ├── icon.rs       # Procedural tray & window icon
│   ├── icons.rs      # Lucide icon font constants & registration
│   ├── tray.rs       # System tray integration
│   └── main.rs       # Entry point, daemon loop & WH_KEYBOARD_LL hook
├── build.rs          # Embeds Windows icon resource
├── Cargo.toml
├── CHANGELOG.md      # Release history
├── peek_icon.svg     # Vector source icon
└── RESOURCE_TEST.md  # Detailed CPU/RAM/GPU benchmark report
```

---

## <img src=".github/assets/icons/rocket.svg" width="20" height="20"> Getting Started

### 1. Download Releases

Pre-built Windows binaries are available on the [**Releases**](https://github.com/Sfix0/peek/releases) page — just download `peek.exe` (or the `.zip` archive) and run it. No installation required.

### 2. Build from Source

Requires the **Rust** toolchain (`edition 2024`) on Windows:

```bash
git clone https://github.com/Sfix0/peek.git
cd peek
cargo build --release
```

The optimized binary will be generated at `target/release/peek.exe`.

---

## <img src=".github/assets/icons/license.svg" width="20" height="20"> License

This project is licensed under the **MIT License** — see the [LICENSE](LICENSE) file for details.
