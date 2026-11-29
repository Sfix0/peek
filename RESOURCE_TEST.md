# Peek — Resource Consumption Benchmark

**Date:** November 29, 2026  
**Build:** `target\release\peek.exe` (`glow` / OpenGL renderer)

---

## Test Environment

| Parameter | Value |
|---|---|
| OS | Windows 11 Pro (10.0.26100) |
| CPU | AMD Ryzen 5 5600 (6 cores / 12 threads) |
| GPU | NVIDIA (`nvoglv64.dll` OpenGL driver) |
| RAM | 31.9 GB |
| Display | 1920 × 1080 |
| Hotkey | `Insert` (`single` key mode) |

---

## Methodology

- Background daemon started from scratch; startup and 12s idle baseline measured.
- Selection overlay opened 3 times via the registered hotkey (`Insert`) and closed via `Esc`.
- Settings window (`--settings`) measured separately.
- Sampling rate: ~200 ms per data point; GPU utilization and VRAM tracked via Windows PDH counters (`GPU Engine(*)\Utilization Percentage`, `GPU Process Memory(*)\Dedicated/Shared Usage`).
- Memory reported as **Private Working Set** (matches Windows Task Manager), alongside Working Set and Commit (Private Bytes).

---

## Summary Results

| State | Private WS (Task Manager) | Working Set | Commit | CPU (Idle) | CPU (Peak) | GPU (Idle) | GPU (Peak) | VRAM (Dedicated / Shared) |
|---|---|---|---|---|---|---|---|---|
| **Background Daemon (Tray)** | **1.4 MB** | 10.7 MB | 2.2 MB | 0% | 0% | 0% | 0% | 0 / 0 |
| **Selection Overlay** | **~51.5 MB** | ~81.5 MB | ~76 MB | 0% | ~1 core (startup/drag) | 0.0–0.3% | 8.3% (startup) | **40.1 / 15.4 MB** |
| **Settings Window** | **34.8 MB** | 65.7 MB | 50.4 MB | 0% | ~0% | 0% | 0% | 9.4 / 6.4 MB |

- **Daemon startup:** Ready in ~21 ms with stable memory from the first sample.
- **Zero leaks:** Overlay and Settings run as short-lived processes — closing them (`Esc`, `Ctrl+C`, `Ctrl+S`) terminates the process and frees 100% of RAM and VRAM immediately.

---

## Overlay Multi-Cycle Stability (3 Cycles)

| Cycle | Private WS | Working Set | Commit | CPU (7s avg) | GPU (avg) | GPU (peak) |
|---|---|---|---|---|---|---|
| 1 | 78.8 MB (peak) | 81.5 MB | 76.1 MB | 4.1% core | 0.26% | 8.3% |
| 2 | 78.2 MB | 81.2 MB | 75.4 MB | 3.4% core | 0.0% | 0.11% |
| 3 | 78.2 MB | 81.6 MB | 75.5 MB | 3.6% core | 0.25% | 8.3% |

- Working Set and Commit remain within ~1 MB across cycles; the background daemon stays at **1.4 MB Private WS / 2.2 MB Commit** throughout.

---

## GPU & Window Snap Metrics

- **Idle overlay GPU:** 0.0–0.3%.
- **Window snap (double-click):** Peak GPU 0.47–0.54%, average 0.17–0.21% during the ~1s burst, dropping back to 0% immediately after.
- **VRAM during snap:** Unchanged (`40.1–42.1 MB` dedicated, `16.4 MB` shared).

---

## Occluded Window Capture Verification

Two overlapping test windows (Window A occluded underneath Window B) were snapped via double-click:

| Target | Render Path | Captured Size | Overlap Region |
|---|---|---|---|
| **Window B (visible)** | Screen capture | 484 × 291 px | Top window pixels ✔ |
| **Window A (occluded)** | `PrintWindow` (direct render) | 484 × 291 px | Direct Window A content ✔ |

- Visual bounds via `DwmGetWindowAttribute` are pixel-accurate (excluding invisible DWM drop shadows).
- In the occluded region where Window B visually covered Window A on screen, the captured image contains **Window A's actual content** without bringing Window A to the foreground or stealing focus.
