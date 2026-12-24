# Peek

> Fast, lightweight, and smart screenshot tool for Windows — built in pure **Rust** with **egui (glow/OpenGL)**, featuring built-in annotations and direct capture of occluded windows.

<p align="center">
  <img src=".github/assets/banner.png" alt="Peek — Fast, lightweight & smart screenshot tool for Windows" />
</p>

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6?logo=windows)](https://github.com/Sfix0/peek)
[![Language: Rust](https://img.shields.io/badge/Language-Rust-EA580C?logo=rust)](Cargo.toml)
[![UI: egui + glow](https://img.shields.io/badge/UI-egui%20%2F%20glow-FB923C)](Cargo.toml)
[![Idle RAM: 1.4 MB](https://img.shields.io/badge/Idle%20RAM-1.4%20MB-22C55E)](RESOURCE_TEST.md)
[![Locales: 7 Languages](https://img.shields.io/badge/Locales-7%20Languages-38BDF8)](Assets/Locales/)

---

## <img src=".github/assets/icons/star.svg" width="20" height="20"> Key Highlights

* **Ultra-Light Background Daemon (`1.4 MB` RAM):** Runs silently in the system tray using pure Win32 API (`RegisterHotKey` + passive `WH_KEYBOARD_LL` backup hook + `GetMessageW`) with **0% CPU/GPU** usage and **no console window**. The OpenGL overlay process spawns only when taking a screenshot and frees all RAM/VRAM immediately on close.
* **DXGI Desktop Duplication & Game Support:** Captures via `IDXGIOutputDuplication` (D3D11/DXGI) with multi-monitor, rotation (`0/90/180/270°`), and basic HDR → sRGB support, automatically falling back to GDI `BitBlt` when needed. Optional **Run as Administrator** and **Restore Focus** toggles handle elevated and fullscreen games (e.g. DirectInput titles).
* **Direct Occluded Window Capture:** Double-click any window to snap precisely to its visual bounds (`DwmGetWindowAttribute`, excluding invisible Windows 10/11 drop shadows). If the window is partially or fully covered by other windows, Peek renders it directly via `PrintWindow(PW_RENDERFULLCONTENT)` (with `WM_PRINT` fallback) **without bringing it to the foreground or stealing focus**.
* **Built-in Annotation Tools:** Draw **Arrows**, **Rectangles**, **Freehand Pen**, **Highlighter**, **Text**, and **Pixelate/Blur** directly inside the selection overlay, with customizable color palette, brush size (or mouse wheel), and `Ctrl+Z` undo.
* **Clean, Distraction-Free Overlay:** Dimmed backdrop, crisp pixel dimensions readout, high-contrast custom crosshair, 8-point resize handles, floating Lucide icon toolbars, and zero noisy hover highlights.
* **Flexible Hotkeys & Saving:** Supports both **single-key** (e.g. `PrintScreen`, `Insert`, `F1`) and **combo** (e.g. `Alt + F1`, `Ctrl + Shift + S`) triggers. Save as **PNG** or **JPEG** (configurable quality) with timestamp or sequential counter naming, or copy straight to clipboard.
* **Modern Settings UI, Logs & 7 Languages:** Native-feeling Dark, Light, and System themes, an optional **Logs** tab with a built-in monospace log viewer (`peek.log`, 512 KB rotation), and **7 built-in languages** (`en`, `uk`, `de`, `es`, `fr`, `pl`, `pt`) with hot-reloadable `.lang` files in `Assets/Locales/`.

---

## <img src=".github/assets/icons/speed.svg" width="20" height="20"> Resource Footprint

Measured on Windows 11 Pro (1920×1080, release build, `glow` OpenGL renderer — see [RESOURCE_TEST.md](RESOURCE_TEST.md) for full methodology):

| State | Private Working Set (Task Manager) | CPU (Idle) | GPU (Idle) | Notes |
|:---|:---:|:---:|:---:|:---|
| **Background Daemon (Tray)** | **1.4 MB** | 0% | 0% | Pure Win32 message loop; ~21 ms startup |
| **Selection Overlay** | **~51.5 MB** | 0% | 0.0–0.3% | Spawned on demand; 0 MB after `Esc` / `Ctrl+C` / `Ctrl+S` |
| **Settings Window** | **34.8 MB** | 0% | 0% | Runs in a separate short-lived process |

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
peek.exe shot         # Take a headless screenshot (use --screen, --active, --window, --hwnd, --monitor, --region, --out, --clip, --delay, --grid [STEP], --restore, --settle <MS>, --json)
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
│   ├── overlay/      # Selection overlay, annotations submodule & toolbars
│   ├── settings/     # Settings UI (General, Capture, Hotkeys, Saving, Logs, Guide, About)
│   ├── win_util/     # Win32 capture (DXGI + GDI), DWM bounds, log rotation, dialogs & elevation
│   ├── cli.rs        # Headless CLI (windows, monitors, shot, --grid, --restore, --json)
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
