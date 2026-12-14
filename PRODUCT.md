# Osko Architecture

## Design Goals

Osko records local system history on Windows and macOS. The Rust daemon and CLI share the same storage, replay and analysis code; the Windows Tauri and macOS SwiftUI clients have separate interfaces.

### Flight recorder milestones

- **1.5 — Measurement.** On Windows, separate system commit, page file occupancy and pages read from disk. Physical throughput is independent from process logical I/O. Whole-machine CPU tops out at 100%; a process can use 100% per logical core. Missing readings are not proof of zero activity. Tray-hidden Windows clients stop periodic queries.
- **1.6 — Replay.** On Windows, select a local time, open an event or save the last five minutes from the tray. An explicit bookmark keeps the available high-resolution system and top-app samples even after normal pruning. Critical incidents also retain context after recovery. A local Windows log query adds context, not proof of causality. Adjacent incidents of the same type and CPU scope are grouped for display only.
- **1.7 — Usage and energy.** Full collector snapshots feed group and development-directory profiles, independent of the Top-N history. Starts are observed group transitions, not all process launches. Compare with the preceding equal window. Summaries distinguish measured time, legacy estimates and missing coverage. A Windows session with no input for at least five minutes counts as idle; this is not a measure of CPU activity. Only the Windows estimate applies the additional 30 W and 87% PSU efficiency. The CLI exposes historical queries on both platforms.

### 1.8 — From a symptom to shareable evidence

A user who felt a stutter should be able to find the relevant time, inspect the evidence and hand it to a local agent without configuring a service. Keep the 1.7 database, local-only operation and the distinction between Windows component power and macOS system power. No account, model download, background agent or automatic process action.

| Priority | User outcome | Acceptance gate |
|---|---|---|
| First slice: desktop navigation | Open a recent event or inspect a sample from Overview. Select a time span and return from replay without losing the selection. | Live readings and historical samples have distinct timestamps. Selection totals and apps use the same half-open interval, including the left tick and excluding the right tick. A point replay never claims to explain a whole span. Support keyboard, narrow windows, both themes and missing data. |
| First slice: local handoff | Preview and copy a point brief, or request the same evidence via `osko why --at <time> --brief --json`. | One `osko.replay.v1` projection shared by Rust and the Windows client. Keep target and sample times, resolution, application interval, before/after and baseline, CPU units and up to five app names. Omit paths, PIDs, command lines, notes and system logs. Preserve zero vs unknown and never claim causation. |
| Ranges and reliability | Diagnose an explicit interval, check recorder freshness and understand blind spots. | `osko.diagnose.v1` separates observed, legacy-estimated and unresolved seconds. Known gaps are only a subset of unresolved time. Compare the selected interval with its neighbours and earlier seven days. `osko.doctor.v1` uses a passive probe and an independent read-only database check. |
| Agent and Mac integration | Let an existing assistant request evidence without an always-on web service. | The optional `osko mcp` stdio adapter and [CLI Skill](skills/osko-diagnostics/SKILL.md) expose only the three read-only projections. No raw SQL, arbitrary paths, process control or mutation tools. SwiftUI uses the bundled CLI for the same projections, not a second diagnostic engine. |

Release gate: exercise the first two flows against a copy of real history and an empty store, cover the upgrade edge case and pass Windows and macOS CI. Keep public downloads on the last published tag until release.

### Original macOS goals

1. **Historical Retrospection**: Stutters, thermal spikes, and memory leaks usually start before you open a monitor. Silent background collection ensures you can inspect hours to weeks of synchronized curves and per-app attribution whenever you open the app.
2. **Low Overhead with Hardware Depth**: Heavy polling is isolated inside an unprivileged Rust LaunchAgent (`oskod`), while the desktop client stays read-only against SQLite WAL and Unix domain sockets—delivering full Apple Silicon visibility (E/P core clusters, multi-core GPU pipelines, 4-zone AppleSMC thermals and dual fans, APFS SSD, network interfaces, and system wattage).

## Split Architecture

| Layer | Component | Responsibilities | Measured Overhead |
|---|---|---|---|
| Collector & Storage | `oskod` (Rust + C FFI, LaunchAgent) | Polls Mach CPU & per-core E/P clusters, VM memory & swap, IOKit GPU & power, AppleSMC thermals & fans, disk/network counters & rates, 100% process coverage, and low-frequency TCP listeners; writes 3-tier SQLite WAL and serves live snapshots over Unix socket | ~8–16 MB RSS, 0.1%–0.5% idle CPU |
| History Database | `~/Library/Application Support/Osko/telemetry.sqlite` | Rolling samples (25m), minutes (48h), permanent hours, daily ledger, incidents and saved scenes | Grows with recorded history |
| Desktop Client | `Osko.app` (macOS 26 SwiftUI + AppKit `NSStatusBar`) | Read-only SQLite + Unix socket client, native Liquid Glass UI, instant English / Simplified Chinese localization, safe Quit / Force Quit process actions, and on-demand menu bar popover | Zero background GPU overhead when window & popover are closed |
| CLI | `osko` (Rust) | Shares `osko-core`; supports `status`, `why`, `top`, `leaks`, and `dev` with `--json` and `--lang en\|zh` | On-demand execution |

## macOS Workbench Modules

1. **Overview**: Floating hardware glass HUD deck, system health verdict banner, batched 2×2 Liquid Glass subsystem cockpits (CPU, Memory, Power & Battery, GPU/Storage/Net), recent incidents, top 30s consumers, 1h memory growth, and listening ports.
2. **Timeline**: `15m / 1h / 6h / 24h / 7d` synchronized 4-track spline charts (CPU, Memory & Swap, Power & Thermal, Disk & Network) with 120Hz hover crosshair and drag-to-brush window attribution.
3. **Silicon**: Per-core E/P-cluster real-time bars, multi-core GPU 3-pipeline utilization and VRAM allocation, 4-zone AppleSMC thermals, dual-fan RPM bars, and thermal history.
4. **Memory**: Memory composition and swap trends, plus `15m / 1h / 6h / 24h` net memory delta ranking with monotonicity scores and sparklines.
5. **Storage & Net**: APFS SSD model, capacity, SMART status, windowed and since-boot read/write totals, active disk processes; active network interface, IPv4, VPN tunnel badge, and traffic curves.
6. **Power & Ports**: Adapter wattage, live system & DC-in power, battery health & cycle count, 24h energy estimate & peak power, high-wakeup offenders, and local dev services / listening port management.
7. **Processes**: App-bundle and parent-chain grouped process list with native macOS 26 `.inspector` detail drawer (sub-processes, command-line role hints, Quit / Force Quit / Reveal in Finder / Copy Summary).
8. **Settings**: `oskod` daemon controls & health metrics, live Language switcher (`English` default / `简体中文`), Menu Bar live vitals configuration, 3-tier SQLite storage stats, and CLI reference.
