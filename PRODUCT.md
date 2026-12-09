# Osko Architecture

## Design Goals

Osko addresses two core limitations of macOS Activity Monitor:

1. **Historical Retrospection**: Stutters, thermal spikes, and memory leaks usually start before you open a monitor. Silent background collection ensures you can inspect hours to weeks of synchronized curves and per-app attribution whenever you open the app.
2. **Low Overhead with Hardware Depth**: Heavy polling is isolated inside an unprivileged Rust LaunchAgent (`oskod`), while the desktop client stays read-only against SQLite WAL and Unix domain sockets—delivering full Apple Silicon visibility (E/P core clusters, multi-core GPU pipelines, 4-zone AppleSMC thermals and dual fans, APFS SSD, network interfaces, and system wattage).

## Split Architecture

| Layer | Component | Responsibilities | Measured Overhead |
|---|---|---|---|
| Collector & Storage | `oskod` (Rust + C FFI, LaunchAgent) | Polls Mach CPU & per-core E/P clusters, VM memory & swap, IOKit GPU & power, AppleSMC thermals & fans, disk/network counters & rates, 100% process coverage, and low-frequency TCP listeners; writes 3-tier SQLite WAL and serves live snapshots over Unix socket | ~8–16 MB RSS, 0.1%–0.5% idle CPU |
| History Database | `~/Library/Application Support/Osko/telemetry.sqlite` | Three retention tiers: `hot` (5s / 25m), `minute` (1m / 48h), `hour` (1h / 30d), plus `incidents` (14d) | ~1–10 MB on disk |
| Desktop Client | `Osko.app` (macOS 26 SwiftUI + AppKit `NSStatusBar`) | Read-only SQLite + Unix socket client, native Liquid Glass UI, instant English / Simplified Chinese localization, safe Quit / Force Quit process actions, and on-demand menu bar popover | Zero background GPU overhead when window & popover are closed |
| CLI | `osko` (Rust) | Shares `osko-core`; supports `status`, `why`, `top`, `leaks`, and `dev` with `--json` and `--lang en\|zh` | On-demand execution |

## Eight Workbench Modules

1. **Overview**: Floating hardware glass HUD deck, system health verdict banner, batched 2×2 Liquid Glass subsystem cockpits (CPU, Memory, Power & Battery, GPU/Storage/Net), recent incidents, top 30s consumers, 1h memory growth, and listening ports.
2. **Timeline**: `15m / 1h / 6h / 24h / 7d` synchronized 4-track spline charts (CPU, Memory & Swap, Power & Thermal, Disk & Network) with 120Hz hover crosshair and drag-to-brush window attribution.
3. **Silicon**: Per-core E/P-cluster real-time bars, multi-core GPU 3-pipeline utilization and VRAM allocation, 4-zone AppleSMC thermals, dual-fan RPM bars, and thermal history.
4. **Memory**: Memory composition and swap trends, plus `15m / 1h / 6h / 24h` net memory delta ranking with monotonicity scores and sparklines.
5. **Storage & Net**: APFS SSD model, capacity, SMART status, windowed and since-boot read/write totals, active disk processes; active network interface, IPv4, VPN tunnel badge, and traffic curves.
6. **Power & Ports**: Adapter wattage, live system & DC-in power, battery health & cycle count, 24h energy estimate & peak power, high-wakeup offenders, and local dev services / listening port management.
7. **Processes**: App-bundle and parent-chain grouped process list with native macOS 26 `.inspector` detail drawer (sub-processes, command-line role hints, Quit / Force Quit / Reveal in Finder / Copy Summary).
8. **Settings**: `oskod` daemon controls & health metrics, live Language switcher (`English` default / `简体中文`), Menu Bar live vitals configuration, 3-tier SQLite storage stats, and CLI reference.
