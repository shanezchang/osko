# Osko

Persistent Apple Silicon telemetry, hardware vitals, and historical load diagnostics for **macOS 26+**.

Osko separates background collection from the UI using a **Rust resident daemon (`oskod`) + 3-tier SQLite WAL database + native SwiftUI macOS 26 Liquid Glass client (`Osko.app`) + CLI (`osko`)**:

- **Continuous Recording When Closed**: The user-level LaunchAgent uses **~8–16 MB RAM and <0.5% idle CPU**, automatically maintaining 3 retention tiers: 25 minutes hot (5s), 48 hours minute-level (1m), and 30 days hourly (1h).
- **Native macOS 26 Liquid Glass UI & Live Menu Bar**: Translucent desktop-refracting window chrome, batched `LiquidGlassPanel` telemetry cockpits, pinned floating glass HUD decks across all 8 views, native floating inspector, and an AppKit `NSStatusBar` live monitor (Compact / Full / Thermal / Icon modes) with an on-demand Liquid Glass popover.
- **Bilingual (English & Simplified Chinese)**: Defaults to **English** with instant, no-restart switching to **Simplified Chinese (`简体中文`)** from the toolbar globe menu or **Settings**. The `osko` CLI defaults to English and accepts `--lang zh` (or `OSKO_LANG=zh`).
- **Apple Silicon Hardware Depth**: Per-core E/P-cluster breakdown, multi-core GPU 3-pipeline utilization (Device / Renderer / Tiler) and VRAM allocation, unprivileged AppleSMC 4-zone thermals (CPU / GPU / SSD / Battery), and dual-fan RPM.
- **Synchronized 4-Track Timeline**: Interactive `15m / 1h / 6h / 24h / 7d` curves (CPU, Memory & Swap, Power & Thermal, Disk & Network) with 120Hz hover crosshair and drag-to-brush attribution for any historical window.
- **Storage, Network, Power & Local Dev Ports**: APFS SSD capacity & SMART, since-boot and windowed disk/network totals, live system wattage & DC-in power, battery health & cycles, high-wakeup ranking, and active local dev services / TCP listening ports.
- **Automated Incident Detection & Memory Growth Tracking**: Hysteresis-guarded anomaly records (CPU spikes, memory pressure, swap surges, heavy disk I/O, thermal throttling, wakeup storms) with one-click timeline jump, plus monotonic net memory growth tracking to catch Electron/browser leaks early.

## Installation

### Option 1: Prebuilt DMG (Recommended)

Download the latest `Osko-v*-arm64.dmg` from [GitHub Releases](https://github.com/shanezchang/osko/releases):

1. Open the DMG and drag **Osko.app** into **Applications**.
2. On first launch, open **Settings** and click **Install & Start Daemon** to register the unprivileged `oskod` LaunchAgent (auto-starts at login).

> Note: Releases are ad-hoc signed locally. If Gatekeeper blocks first launch, right-click `Osko.app` → **Open**, or run `xattr -dr com.apple.quarantine /Applications/Osko.app`.

### Option 2: Build & Install from Source

Requires **macOS 26+** on **Apple Silicon**, **Xcode 26+ (Swift 6.2)**, and **Rust (stable)**.

```bash
git clone https://github.com/shanezchang/osko.git
cd osko

# Build release binaries, install /Applications/Osko.app, upgrade LaunchAgent, and launch
./scripts/install-app.sh
```

Or run steps individually:

```bash
./scripts/build-app.sh        # Build and assemble .build/app/Osko.app only
./scripts/install-daemon.sh   # Install/upgrade LaunchAgent & ~/.local/bin/osko only
```

## Command-Line Interface

After installing the daemon, the `osko` CLI lives at `~/Library/Application Support/Osko/bin/osko` (and is automatically symlinked into `~/.local/bin/osko` if `~/.local/bin` exists):

```bash
osko status                 # Daemon health + live hardware, CPU, memory, and power overview
osko why                    # Last 24h incidents, top consumers, and 1h memory growth
osko top --by mem           # Live top 15 apps (--by cpu|mem|wakeups)
osko leaks --hours 6        # Rank sustained net memory growth over the last 6 hours
osko dev                    # Active local dev services, listening ports, and working directories
```

Every subcommand supports `--json` for scripting and `--lang zh` (or `OSKO_LANG=zh`) for Simplified Chinese output.

## Packaging & Releases

```bash
# Build dist/Osko-v<version>-arm64.dmg, .zip, and SHA256SUMS.txt locally
./scripts/package-release.sh

# Pushing a v* tag triggers GitHub Actions (macos-26) to test, package, and publish a GitHub Release
git tag v1.3.0 && git push origin v1.3.0
```

## Project Layout

```text
daemon/
├── crates/osko-core/        # 3-tier SQLite WAL schema, IPC protocol, incident detector
├── crates/oskod/            # Rust + C FFI resident daemon (Mach / IOKit / AppleSMC / libproc)
└── crates/osko-cli/         # Native CLI (`osko`)
Sources/Osko/
├── Data/                    # Read-only SQLite WAL reader, Unix socket client, LaunchAgent manager
├── UI/                      # Liquid Glass design system, reactive localization, monotone splines
└── Views/                   # NavigationSplitView 8-module workbench & AppKit menu bar controller
scripts/
├── build-app.sh             # Build Rust + SwiftUI release & assemble self-contained Osko.app
├── install-app.sh           # Build, install to /Applications, and upgrade background daemon
├── package-release.sh       # Package drag-to-Applications DMG, ZIP, and SHA256SUMS.txt
├── install-daemon.sh        # Install and start user-level LaunchAgent
└── uninstall-daemon.sh      # Stop and remove LaunchAgent (preserves history by default)
.github/workflows/
├── ci.yml                   # Automated clippy / cargo test / swift test on macos-26
└── release.yml              # Automated DMG/ZIP build & GitHub Release publish on v* tags
```

## Development & Uninstallation

```bash
# Run Rust & Swift test suites
(cd daemon && cargo clippy --all-targets -- -D warnings && cargo test)
swift test

# Uninstall background daemon
./scripts/uninstall-daemon.sh              # Stop LaunchAgent, keep telemetry history
./scripts/uninstall-daemon.sh --purge-data # Also delete ~/Library/Application Support/Osko
```

## License

MIT — see [LICENSE](LICENSE).
