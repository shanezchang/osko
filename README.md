<div align="center">

<img src="docs/assets/logo.png" alt="Osko Logo" width="112" height="112" />

# Osko

**A local flight recorder for Windows and Apple Silicon Macs. Revisit a slowdown, compare app usage and understand energy costs without a cloud service.**

[![Website](https://img.shields.io/badge/Website-osko--mac.vercel.app-0B6E58?style=flat-square)](https://osko-mac.vercel.app)
[![Release](https://img.shields.io/github/v/release/shanezchang/osko?style=flat-square&color=E04322&label=Release)](https://github.com/shanezchang/osko/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/shanezchang/osko/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/shanezchang/osko/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/macOS-26%2B%20Apple%20Silicon-1D1D1F?style=flat-square&logo=apple&logoColor=white)](https://github.com/shanezchang/osko/releases)
[![Stack](https://img.shields.io/badge/Swift%206.2-Rust-2B6CB0?style=flat-square)](PRODUCT.md)
[![License](https://img.shields.io/badge/License-MIT-2F855A?style=flat-square)](LICENSE)

<p>
  <a href="https://osko-mac.vercel.app"><strong>Website</strong></a> &nbsp;·&nbsp;
  <a href="https://osko-mac.vercel.app/zh/">中文官网</a> &nbsp;·&nbsp;
  <a href="#highlights">Highlights</a> &nbsp;·&nbsp;
  <a href="#screenshots">Screenshots</a> &nbsp;·&nbsp;
  <a href="#installation">Installation</a> &nbsp;·&nbsp;
  <a href="#cli">CLI</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="PRODUCT.md">Design Doc</a>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/overview-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/overview-light.webp" />
  <img src="docs/assets/overview-light.webp" alt="Osko Overview — macOS 26 Liquid Glass Telemetry Workbench" width="100%" />
</picture>

<sub>Osko Overview running natively on macOS 26 Liquid Glass — adapts automatically to Light and Dark appearance.</sub>

</div>

<br />

## Highlights

**Osko** keeps recording when you close the window. Open the Windows or macOS timeline to replay a moment or diagnose a range. The report separates observed time, legacy estimates and gaps, and compares CPU load with nearby intervals and the preceding week. Check the recorder with `osko doctor` or share a [read-only brief](#local-diagnostics-and-agent-access-18) with an existing assistant.

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>24/7 Background Recording</strong><br />
      The Rust collector writes local SQLite WAL history: system samples every 2–5s (25m), minutes (48h), then permanent hourly summaries, daily bills, saved scenes and incidents.
    </td>
    <td width="50%" valign="top">
      <strong>Native macOS 26 Liquid Glass</strong><br />
      Built exclusively for macOS 26+ with real Metal refraction, batched <code>LiquidGlassPanel</code> cockpits, floating glass HUD decks, native <code>.inspector</code>, and 120Hz scrolling.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Apple Silicon Hardware Depth</strong><br />
      Per-core E/P-cluster load, multi-core GPU 3-pipeline utilization (Device / Renderer / Tiler) and VRAM, unprivileged AppleSMC 4-zone thermals (CPU / GPU / SSD / Battery), and dual-fan RPM.
    </td>
    <td width="50%" valign="top">
      <strong>4-Track Timeline &amp; Window Attribution</strong><br />
      Synchronized <code>15m / 1h / 6h / 24h / 7d</code> monotone spline curves across CPU, Memory &amp; Swap, Power &amp; Thermal, and Disk &amp; Network. Drag any window to see per-app attribution.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Automated Incidents &amp; Leak Tracking</strong><br />
      Hysteresis-guarded anomaly detector captures CPU spikes, memory pressure, swap surges, disk storms, thermal throttling, and wakeup storms—plus monotonic net memory growth rankings.
    </td>
    <td width="50%" valign="top">
      <strong>Bilingual (English &amp; Simplified Chinese)</strong><br />
      Defaults to <strong>English</strong> with instant, no-restart switching to <strong>简体中文</strong> from the toolbar globe menu or Settings. The <code>osko</code> CLI also supports <code>--lang zh</code> and <code>--json</code>.
    </td>
  </tr>
</table>

---

## Screenshots

### Synchronized 4-Track Timeline

Hover across synchronized CPU, Memory & Swap, Power & Thermal, and Disk & Network curves at 120Hz, or drag across any spike to inspect exact per-app attribution for that time window.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/timeline-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/timeline-light.webp" />
  <img src="docs/assets/timeline-light.webp" alt="Osko 4-Track Timeline with Brushed Window Attribution" width="100%" />
</picture>

<br />

### Apple Silicon Cockpit — Per-Core E/P, GPU Pipelines & Thermals

Inspect Efficiency and Performance cluster utilization per core, GPU Device / Renderer / Tiler breakdown with VRAM allocation, AppleSMC 4-zone temperatures, and dual-fan speeds without root privileges.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/silicon-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/silicon-light.webp" />
  <img src="docs/assets/silicon-light.webp" alt="Osko Apple Silicon Per-Core, GPU, and Thermal Cockpit" width="100%" />
</picture>

<br />

### Grouped Processes & Native macOS 26 Inspector

Processes are grouped automatically by `.app` bundle and parent chain with active listening port badges. Select any group to reveal sub-processes, command-line role hints, and one-click Quit / Force Quit / Finder actions.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/processes-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/processes-light.webp" />
  <img src="docs/assets/processes-light.webp" alt="Osko Grouped Processes and Native macOS 26 Inspector" width="100%" />
</picture>

<br />

### Resident Menu Bar Live Monitor

<table>
  <tr>
    <td width="340" align="center" valign="middle">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/menubar-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/assets/menubar-light.webp" />
        <img src="docs/assets/menubar-light.webp" alt="Osko Menu Bar Liquid Glass Popover" width="310" />
      </picture>
    </td>
    <td valign="middle">
      <strong>Always-on vitals, zero idle GPU footprint.</strong>
      <br /><br />
      <ul>
        <li>Built on pure AppKit <code>NSStatusBar</code> + on-demand <code>NSPopover</code> — releases its SwiftUI/Metal hosting view whenever closed.</li>
        <li>Four menu bar styles: <strong>Compact</strong> (<code>CPU · Temp</code>), <strong>Full</strong> (<code>CPU · Temp · Watts</code>), <strong>Thermal</strong> (<code>Temp · Watts</code>), and <strong>Icon</strong>.</li>
        <li>Click any metric tile, recent incident, or top process to jump straight into the corresponding module in the main window.</li>
        <li>Close the main window anytime while keeping menu bar telemetry and background recording running silently.</li>
      </ul>
    </td>
  </tr>
</table>

---

## Installation

### Download Prebuilt DMG (Recommended)

1. Download the latest **`Osko-v*-arm64.dmg`** from [**GitHub Releases**](https://github.com/shanezchang/osko/releases/latest).
2. Open the DMG and drag **Osko.app** into **Applications**.
3. Open **Osko**, navigate to **Settings**, and click **Install & Start Daemon** to register the user-level `oskod` LaunchAgent (no root required, auto-starts at login).

> **Note on ad-hoc signing:** Prebuilt releases are locally ad-hoc signed without an Apple Developer ID. If macOS 26 Gatekeeper blocks first launch, allow it in **System Settings → Privacy & Security → Open Anyway**, or run:
> ```bash
> xattr -dr com.apple.quarantine /Applications/Osko.app
> ```

### Build from Source

Requires **macOS 26+** on **Apple Silicon**, **Xcode 26+ (Swift 6.2)**, and **Rust (stable)**.

```bash
git clone https://github.com/shanezchang/osko.git
cd osko

# Build release binaries, install /Applications/Osko.app, upgrade LaunchAgent, and launch
./scripts/install-app.sh
```

Or run build steps individually:

```bash
./scripts/build-app.sh        # Assemble signed .build/app/Osko.app only
./scripts/install-daemon.sh   # Install/upgrade LaunchAgent & ~/.local/bin/osko only
```

### Windows 11 (Cross-Platform Support)

Osko also supports **Windows 10/11 (x64)** via a native Rust daemon (`oskod.exe`, unprivileged PDH RAPL + NVIDIA NVML + Win32 TCP/process telemetry), permanent non-expiring hourly/daily energy storage, the `osko` CLI, and a **Tauri v2** desktop workbench (`desktop/`).

- **Prebuilt Releases**: Download **`Osko-v*-windows-x64-setup.exe`** (NSIS installer with bundled daemon/CLI) or **`Osko-v*-windows-x64-portable.zip`** (unzip and run `setup-daemon.ps1` + `Osko.exe`) from [**GitHub Releases**](https://github.com/shanezchang/osko/releases/latest).
- **Build from Source**:

```powershell
# Isolated preview (PowerShell 7.4+): no install, no scheduled task, no production DB.
# Omit -Build after building once. Close the preview window to stop its collector.
# Preview history lives under daemon/target/preview and is removed by cargo clean.
pwsh -File .\scripts\windows\preview.ps1 -Build

# Install & start 24/7 user-level scheduled task (no admin required) + CLI
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\windows\install-daemon.ps1

# Build & install the Tauri v2 Windows desktop app (Start Menu shortcut + tray)
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\windows\install-app.ps1 -Launch

# Package local portable ZIP (or full NSIS setup.exe when MSVC/NSIS is installed)
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\windows\package-release.ps1 -PortableOnly
```

---

## CLI

Once the daemon is installed, the native `osko` CLI is available at `~/Library/Application Support/Osko/bin/osko` (and automatically symlinked to `~/.local/bin/osko` when `~/.local/bin` exists).

```bash
osko status                 # Daemon health, hardware vitals, CPU, memory, GPU, power & I/O
osko why                    # Last 24h incidents, top consumers, and 1h memory growth
osko top --by mem           # Live top 15 app groups (--by cpu|mem|wakeups)
osko leaks --hours 6        # Rank sustained net memory growth over the last 6 hours
osko dev                    # Active local dev services, listening ports & working directories
osko energy --breakdown --tariff 0.55  # Component readings, coverage and cost
osko mark --note "Video export stutter" # Save up to five minutes of recent samples
osko why --at 2026-12-14T10:00:00       # Local wall-clock time or Unix seconds
osko incidents --hours 24   # Clustered events and bookmarks
osko app --days 7           # Observed applications and developer directories
osko report --month 2026-12 # Also accepts --year YYYY or --days N
```

The CLI supports `--json` for scripting and `--lang zh` (or `OSKO_LANG=zh`) for Simplified Chinese. `osko mcp` is a separate stdio mode, not a human-readable command.

### Local diagnostics and agent access (1.8)

```bash
osko doctor --json
osko why --at 2026-12-13T10:16:15 --brief --json
osko diagnose --from 2026-12-13T10:00 --to 2026-12-13T11:00 --json
```

A time is a Unix second or a local date/time. Intervals include the start and exclude the end (maximum 30 days, no future end). Omit `--json` for a readable report. A successful doctor query exits 0 even when it reports a degraded recorder: read `status` and `issues`. An offline daemon does not prevent querying recorded history. Unknown time is not idle time. Older, estimated energy is included in the total and reported separately.

Use the optional [agent skill](skills/osko-diagnostics/SKILL.md) in a compatible skills directory, or configure a local MCP client to launch the **1.8 CLI**, not the desktop executable. Replace `osko` with its absolute path if the client does not inherit your shell PATH.

```json
{
  "mcpServers": {
    "osko": { "command": "osko", "args": ["mcp"] }
  }
}
```

The server reads newline-delimited JSON-RPC from stdin and exits at EOF. It never opens a network port. Its only tools are `osko_doctor` (no arguments), `osko_replay` (`ts`) and `osko_diagnose` (`from_ts`, `to_ts`), with integer Unix seconds. They expose `osko.doctor.v1`, `osko.replay.v1` and `osko.diagnose.v1`, respectively. The evidence includes up to five app display names, but no raw process lists, command lines, file paths, bookmark notes or OS log payloads. No tool accepts SQL, a database location, process actions or server management operations. The connected client decides where it sends results.

<details>
<summary>Sample <code>osko status</code> output</summary>

```text
Apple M1 Max (MacBookPro18,2 · 10-core CPU 2E+8P · 32-core GPU · 64.00 GiB · macOS 26.2)
oskod v1.3.1 (PID 1284, uptime 4d 1h, self CPU 0.2%, mem 9.4 MiB)
Database: ~/Library/Application Support/Osko/telemetry.sqlite (4.8 MiB) · hot 300 / min 2880 / hour 168 / incidents 12
──────────────────────────────────────────────────────────────────────
CPU:     42.1% (User 33.1% · Sys 9.0%)  Load 4.82 / 5.14 / 4.38  Temp 66.8°C
Memory: 36.40 GiB / 64.00 GiB (App 25.80 GiB · Wired 5.40 GiB · Comp 5.20 GiB)  Swap 256.0 MiB
GPU:    38% (Temp 59.4°C)  Fans: Left Fan 1680 RPM / Right Fan 1810 RPM
Power:  31.4 W (140W Adapter)  Battery: 100% (Health 91.2% · 128 cycles)
Disk:   1.94 TiB / 4.00 TiB (2.06 TiB free · SSD 36.2°C)  Live R 17.5 MB/s W 6.9 MB/s
Net:    en0 (192.168.1.42)  Live ↓2.7 MB/s ↑410 KB/s  Since Boot ↓14.80 GiB ↑3.90 GiB
Procs:  614 tracked (482 native · 132 ps fallback · 41.2 ms)
```

</details>

---

## Architecture

```mermaid
flowchart LR
    K["macOS Kernel & Sensors\nMach · IOKit · AppleSMC · libproc"] --> D["oskod\nRust + C FFI LaunchAgent\n~9 MB RAM · <0.5% CPU"]
    D -->|3-tier WAL rollups| DB[("telemetry.sqlite\nhot 2–5s · min 1m · hour 1h\npermanent hours, energy and events")]
    D -->|Live snapshots| SOCK(["Unix Socket\noskod.sock"])
    DB -->|Read-only| APP["Osko.app\nmacOS 26 SwiftUI Liquid Glass\n+ AppKit NSStatusBar"]
    SOCK --> APP
    DB <-->|Read history / save bookmarks| CLI["osko CLI\nstatus · why · incidents · mark · app · report · energy"]
    SOCK --> CLI
```

See [PRODUCT.md](PRODUCT.md) for the full design specification, retention tiers, and module breakdown.

---

## Project Layout & Development

```text
daemon/
├── crates/osko-core/        # SQLite WAL schema (permanent hour/daily/incidents), IPC, incident detector
├── crates/oskod/            # Resident daemon (macOS C FFI + Windows PDH RAPL/NVML/Win32)
└── crates/osko-cli/         # Native CLI (`osko`)
desktop/                     # Cross-platform Tauri v2 + React 19 desktop & tray app (Windows)
Sources/Osko/
├── Data/                    # Read-only SQLite WAL reader, Unix socket client, LaunchAgent manager
├── UI/                      # Liquid Glass design system, reactive localization, monotone splines
└── Views/                   # 8-module NavigationSplitView workbench & AppKit status bar controller
scripts/
├── build-app.sh             # Build release Rust + SwiftUI & assemble self-contained Osko.app
├── install-app.sh           # Build, install to /Applications & hot-upgrade daemon
├── package-release.sh       # Package drag-to-Applications DMG, ZIP & SHA256SUMS.txt
├── install-daemon.sh        # Install and start user-level LaunchAgent
└── uninstall-daemon.sh      # Stop and remove LaunchAgent (preserves SQLite history by default)
site/
├── build.mjs                # Static HTML/sitemap/robots generator for EN (/) & ZH (/zh/)
├── content.mjs              # Bilingual copy, release links & CLI sample transcripts
├── styles.css               # Swiss Precision Instrument Sheet design system
├── app.js                   # Progressive-enhancement tabs, Light/Dark sync & copy helpers
└── analytics.js             # Privacy-guarded Vercel Web Analytics (DNT/GPC + beforeSend)
```

```bash
# Run Rust & Swift test suites
(cd daemon && cargo clippy --all-targets -- -D warnings && cargo test)
swift test

# Build local release artifacts (DMG, ZIP, SHA256SUMS.txt)
./scripts/package-release.sh

# Uninstall background daemon
./scripts/uninstall-daemon.sh              # Stop LaunchAgent, keep telemetry history
./scripts/uninstall-daemon.sh --purge-data # Also delete ~/Library/Application Support/Osko
```

---

## License

Released under the [MIT License](LICENSE).
