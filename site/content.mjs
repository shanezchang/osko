export const SITE_ORIGIN = new URL(
  process.env.SITE_URL || "https://osko-mac.vercel.app",
).origin;
export const VERSION = "1.4.0";
export const TAG = `v${VERSION}`;
export const REPO_URL = "https://github.com/shanezchang/osko";
export const RELEASE_PAGE = `${REPO_URL}/releases/tag/${TAG}`;
export const DMG_URL = `${REPO_URL}/releases/download/${TAG}/Osko-${TAG}-arm64.dmg`;
export const ZIP_URL = `${REPO_URL}/releases/download/${TAG}/Osko-${TAG}-arm64.zip`;
export const WIN_SETUP_URL = `${REPO_URL}/releases/download/${TAG}/Osko-${TAG}-windows-x64-setup.exe`;
export const WIN_ZIP_URL = `${REPO_URL}/releases/download/${TAG}/Osko-${TAG}-windows-x64-portable.zip`;
export const CHECKSUM_URL = `${REPO_URL}/releases/download/${TAG}/SHA256SUMS.txt`;
export const DESIGN_DOC_URL = `${REPO_URL}/blob/main/PRODUCT.md`;
export const LICENSE_URL = `${REPO_URL}/blob/main/LICENSE`;

export const SOURCE_COMMAND = `git clone ${REPO_URL}.git
cd osko
./scripts/install-app.sh`;

export const WIN_SOURCE_COMMAND = `git clone ${REPO_URL}.git
cd osko
powershell -NoProfile -ExecutionPolicy Bypass -File .\\scripts\\windows\\install-daemon.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\\scripts\\windows\\install-app.ps1 -Launch`;

export const GATEKEEPER_COMMAND =
  "xattr -dr com.apple.quarantine /Applications/Osko.app";

export const CLI_SAMPLES = {
  en: {
    status: {
      cmd: "osko status",
      label: "status",
      output: `Apple M1 Max (MacBookPro18,2 · 10-core CPU 2E+8P · 32-core GPU · 64.00 GiB · macOS 26.2)
oskod ${TAG} (PID 1284, uptime 4d 1h, self CPU 0.2%, mem 9.4 MiB)
Database: ~/Library/Application Support/Osko/telemetry.sqlite (4.8 MiB)
Tiers:    hot 300 / min 2880 / hour 168 / incidents 12
──────────────────────────────────────────────────────────────────────
CPU:     42.1% (User 33.1% · Sys 9.0%)  Load 4.82 / 5.14 / 4.38  Temp 66.8°C
Memory: 36.40 GiB / 64.00 GiB (App 25.80 GiB · Wired 5.40 GiB · Comp 5.20 GiB)  Swap 256.0 MiB
GPU:    38% (Temp 59.4°C)  Fans: Left Fan 1680 RPM / Right Fan 1810 RPM
Power:  31.4 W (140W Adapter)  Battery: 100% (Health 91.2% · 128 cycles)
Disk:   1.94 TiB / 4.00 TiB (2.06 TiB free · SSD 36.2°C)  Live R 17.5 MB/s W 6.9 MB/s
Net:    en0 (192.168.1.42)  Live ↓2.7 MB/s ↑410 KB/s  Since Boot ↓14.80 GiB ↑3.90 GiB`,
    },
    why: {
      cmd: "osko why --hours 24",
      label: "why",
      output: `=== Diagnostics (Last 24h) ===
• Detected 3 incident(s):
  [WARNING ] CPU Spike 86%            Sustained 240s · Xcode 412%, swift-frontend 218% (15m ago)
  [WARNING ] Heavy Disk I/O 620 MB/s  Sustained 180s · Primary: Docker Desktop (1h 11m ago)
  [WARNING ] High Wakeups 1840/s      Google Chrome frequently waking CPU (2h 32m ago)

=== Notable 1h Memory Growth (>50 MiB) ===
  Xcode                    5.90 GiB -> 6.24 GiB (+384.0 MiB, 91% monotonic)
  Cursor                   4.90 GiB -> 5.14 GiB (+248.0 MiB, 82% monotonic)`,
    },
    leaks: {
      cmd: "osko leaks --hours 6",
      label: "leaks",
      output: `App                            Start     Current    Net Delta  Monotonic
────────────────────────────────────────────────────────────────────────
Xcode                        5.90 GiB    6.24 GiB   +384.0 MiB       91%
Cursor                       4.90 GiB    5.14 GiB   +248.0 MiB       82%
Google Chrome                4.03 GiB    4.22 GiB   +192.0 MiB       74%
Docker Desktop               3.73 GiB    3.85 GiB   +118.0 MiB       56%`,
    },
    dev: {
      cmd: "osko dev",
      label: "dev",
      output: `PID      Process          Type         Memory          Ports  Working Directory
────────────────────────────────────────────────────────────────────────────────────────────
21804    vite             node      312.0 MiB          :5173  ~/Projects/osko-web
41098    postgres         db        486.0 MiB          :5432  /var/lib/postgresql/data
48240    cargo-watch      rust      248.0 MiB          :8080  ~/Projects/osko/daemon
41112    redis-server     db        124.0 MiB          :6379  /data`,
    },
    energy: {
      cmd: "osko energy --tariff 0.55",
      label: "energy",
      output: `Permanent Energy Ledger (never expires · tariff ¥0.55/kWh)
──────────────────────────────────────────────────────────────────────────────
Today:      642.4 Wh core · est. wall 1.124 kWh (¥0.62) · active 7h 18m
Month:     8420.5 Wh core · est. wall 14.860 kWh (¥8.17) · active 4d 3h
Year:     42180.0 Wh core · est. wall 74.310 kWh (¥40.87) · active 21d 9h
All-Time: 42180.0 Wh core · est. wall 74.310 kWh (¥40.87) · peak 318.4 W`,
    },
  },
  zh: {
    status: {
      cmd: "osko status --lang zh",
      label: "status",
      output: `Apple M1 Max (MacBookPro18,2 · 10核 CPU 2E+8P · 32核 GPU · 64.00 GiB · macOS 26.2)
oskod ${TAG} (PID 1284, 运行 4d 1h, 自身 CPU 0.2%, 内存 9.4 MiB)
数据库: ~/Library/Application Support/Osko/telemetry.sqlite (4.8 MiB)
分层:   hot 300 / min 2880 / hour 168 / incidents 12
──────────────────────────────────────────────────────────────────────
CPU:    42.1% (用户 33.1% · 系统 9.0%)  Load 4.82 / 5.14 / 4.38  温度 66.8°C
内存:  36.40 GiB / 64.00 GiB (App 25.80 GiB · 联动 5.40 GiB · 压缩 5.20 GiB)  Swap 256.0 MiB
GPU:   38% (温度 59.4°C)  风扇: 左风扇 1680 RPM / 右风扇 1810 RPM
电源:  31.4 W (140W 适配器)  电池: 100% (健康 91.2% · 128 次循环)
硬盘:  1.94 TiB / 4.00 TiB (剩余 2.06 TiB · SSD 36.2°C)  实时 ↓17.5 MB/s ↑6.9 MB/s
网络:  en0 (192.168.1.42)  实时 ↓2.7 MB/s ↑410 KB/s  开机累计 ↓14.80 GiB ↑3.90 GiB`,
    },
    why: {
      cmd: "osko why --hours 24 --lang zh",
      label: "why",
      output: `=== 近 24 小时诊断结论 ===
• 检测到 3 条异常事件：
  [WARNING ] CPU 飙升 86%              持续 240s · Xcode 412%, swift-frontend 218% (约 15m 前)
  [WARNING ] 高强度磁盘 I/O 620 MB/s   持续 180s · 主要来源: Docker Desktop (约 1h 11m 前)
  [WARNING ] 高频唤醒 1840/s           Google Chrome 频繁唤醒 CPU (约 2h 32m 前)

=== 近 1 小时内存净增长明显 (>50 MiB) ===
  Xcode                    5.90 GiB -> 6.24 GiB (+384.0 MiB, 单调率 91%)
  Cursor                   4.90 GiB -> 5.14 GiB (+248.0 MiB, 单调率 82%)`,
    },
    leaks: {
      cmd: "osko leaks --hours 6 --lang zh",
      label: "leaks",
      output: `应用                         起始内存     当前内存       净变化     单调率
────────────────────────────────────────────────────────────────────────
Xcode                        5.90 GiB    6.24 GiB   +384.0 MiB       91%
Cursor                       4.90 GiB    5.14 GiB   +248.0 MiB       82%
Google Chrome                4.03 GiB    4.22 GiB   +192.0 MiB       74%
Docker Desktop               3.73 GiB    3.85 GiB   +118.0 MiB       56%`,
    },
    dev: {
      cmd: "osko dev --lang zh",
      label: "dev",
      output: `PID      进程             类型           内存        监听端口  工作目录
────────────────────────────────────────────────────────────────────────────────────────────
21804    vite             node      312.0 MiB          :5173  ~/Projects/osko-web
41098    postgres         db        486.0 MiB          :5432  /var/lib/postgresql/data
48240    cargo-watch      rust      248.0 MiB          :8080  ~/Projects/osko/daemon
41112    redis-server     db        124.0 MiB          :6379  /data`,
    },
    energy: {
      cmd: "osko energy --tariff 0.55 --lang zh",
      label: "energy",
      output: `永久能耗与电费账单（永不过期 · 电价 ¥0.55/度）
──────────────────────────────────────────────────────────────────────────────
今日累计:   642.4 Wh 核心 · 估算墙插 1.124 度 (¥0.62) · 记录时长 7h 18m
本月累计:  8420.5 Wh 核心 · 估算墙插 14.860 度 (¥8.17) · 记录时长 4d 3h
今年累计: 42180.0 Wh 核心 · 估算墙插 74.310 度 (¥40.87) · 记录时长 21d 9h
历史总计: 42180.0 Wh 核心 · 估算墙插 74.310 度 (¥40.87) · 历史峰值 318.4 W`,
    },
  },
};

export const LOCALES = {
  en: {
    key: "en",
    lang: "en",
    ogLocale: "en_US",
    path: "/",
    altPath: "/zh/",
    altLabel: "中文",
    selfLabel: "EN",
    skip: "Skip to content",
    title: "Osko — Persistent Hardware Telemetry & Energy Diagnostics for macOS & Windows",
    description:
      "Unprivileged Rust background daemon (~9–12 MB RAM, permanent SQLite WAL) with native macOS 26 Liquid Glass and Windows 11 Tauri v2 clients for CPU/GPU power, 4-track timelines, and memory leak tracking.",
    specLine: `macOS 26+ · Windows 11 · ${TAG}`,
    nav: [
      { href: "#plates", label: "Screens" },
      { href: "#architecture", label: "Architecture" },
      { href: "#cli", label: "CLI" },
      { href: "#install", label: "Install" },
    ],
    githubLabel: "GitHub",
    hero: {
      title: "Persistent hardware telemetry for macOS & Windows.",
      lead: "System monitors only see what happens after you open them. Osko records continuously in a ~10 MB Rust daemon so you can rewind CPU spikes, GPU/CPU power draw, and memory leaks across macOS 26+ and Windows 11.",
      proof: "~10 MB RAM daemon · <0.5% idle CPU · Permanent SQLite WAL energy & load history",
      primaryCta: `macOS ${TAG} (.dmg)`,
      winCta: `Windows ${TAG} (.exe)`,
      secondaryCta: "Install from source",
      requirements: "Apple Silicon (macOS 26+) · Windows 10/11 (x64) · MIT License · Free & Open Source",
      lightLabel: "Light",
      darkLabel: "Dark",
      sampleBadge: `Captured from Osko ${TAG} on macOS 26 (sanitized workstation sample)`,
      tabs: [
        {
          id: "overview",
          label: "Overview",
          caption: "Overview — Floating hardware glass HUD, 2×2 subsystem cockpits, recent incidents, top 30s consumers, and 1h memory growth.",
          alt: "Osko Overview window on macOS 26 Liquid Glass showing Apple M1 Max metrics, CPU per-core pulse, memory bar, power, GPU, incidents, and memory growth.",
        },
        {
          id: "timeline",
          label: "Timeline",
          caption: "4-Track Timeline — Synchronized 15m to 7d curves across CPU, Memory & Swap, Power & Thermal, and Disk & Network with drag-to-brush attribution.",
          alt: "Osko 4-Track Timeline showing synchronized monotone spline curves with a brushed 8-minute selection window and per-app attribution table.",
        },
        {
          id: "silicon",
          label: "Silicon",
          caption: "Apple Silicon Cockpit — Per-core E/P-cluster load, multi-core GPU 3-pipeline utilization and VRAM, 4-zone AppleSMC thermals, and dual-fan RPM.",
          alt: "Osko Silicon view displaying E-cluster and P-cluster per-core bars, 32-core GPU Device/Renderer/Tiler pipelines, 4-zone thermals, and Left/Right fan RPM.",
        },
        {
          id: "processes",
          label: "Processes",
          caption: "Processes & Native Inspector — App-bundle and parent-chain grouping with listening port badges, sub-process role hints, and Quit / Force Quit controls.",
          alt: "Osko Processes view with app groups, listening port badges, and the native macOS 26 floating inspector drawer open on Xcode.",
        },
        {
          id: "menubar",
          label: "Menu Bar",
          caption: "Resident Menu Bar — Pure AppKit NSStatusBar live readouts with an on-demand Liquid Glass popover that releases all Metal views when closed.",
          alt: "Osko native macOS 26 Liquid Glass Menu Bar popover showing 2x2 quick vitals, recent incident jump, top 3 processes, and 4 menu bar display modes.",
        },
      ],
    },
    ledger: {
      heading: "Hardware & Daemon Specification — Measured on Apple M1 Max",
      items: [
        {
          label: "Daemon Footprint",
          value: "~9 MB RAM · <0.5% CPU",
          detail: "Unprivileged Rust + C FFI LaunchAgent (oskod) keeps recording after you close the window.",
        },
        {
          label: "Retention Strata",
          value: "5s / 1m · Permanent 1h & Daily",
          detail: "SQLite WAL: 25m hot (5s), 48h minute, plus non-expiring hourly, daily energy ledger & incidents.",
        },
        {
          label: "Hardware Sensors",
          value: "AppleSMC · PDH RAPL · NVML",
          detail: "macOS E/P clusters & 4-zone SMC; Windows CPU RAPL wattage/Wh, NVIDIA NVML & HWiNFO bridge.",
        },
        {
          label: "Desktop Clients",
          value: "macOS SwiftUI · Win Tauri v2",
          detail: "Read-only SQLite + local socket clients with tray/menu bar, Light/Dark & instant EN / 中文 switch.",
        },
      ],
    },
    plates: {
      heading: "Every subsystem, captured live.",
      intro: "Toggle Light or Dark above to inspect Osko's real macOS 26 Liquid Glass surfaces across every diagnostic view.",
      timeline: {
        heading: "Rewind stutters across four synchronized tracks",
        body: "When fans spin up or an app freezes, open Timeline and drag across the spike. Osko aligns CPU, Memory & Swap, Power & Die Temp, and Disk & Network over 15m, 1h, 6h, 24h, or 7d—and queries SQLite for the exact apps driving that brushed interval.",
        facts: [
          "120Hz hover crosshair isolated from spline Canvas layers",
          "One-click incident bands jump directly to the brushed anomaly window",
          "Fritsch-Carlson monotone cubic splines with zero curve overshoot",
        ],
      },
      silicon: {
        heading: "Apple Silicon visibility without root",
        body: "Read E-core and P-core clusters per core, 3-pipeline GPU utilization (Device, Renderer, Tiler) with active and allocated VRAM, plus direct AppleSMC 4-zone temperatures and dual-fan RPM—all from an unprivileged user LaunchAgent.",
        facts: [
          "Per-core user vs. kernel split across E-cluster and P-cluster",
          "CPU Die, GPU Die, APFS SSD, and Battery thermal sensors",
          "Live fan RPM ratio bars with windowed peak temperature curves",
        ],
      },
      processes: {
        heading: "Grouped processes, native inspector, and zero-idle menu bar",
        body: "Instead of hundreds of raw helper rows, Osko merges processes by .app bundle and parent chain while surfacing active TCP ports. Close the main window anytime and keep Compact, Full, Thermal, or Icon readouts in the menu bar.",
        facts: [
          "Sub-process command-line role hints for Chromium/Electron, rustc, swiftc, Python",
          "Safe Quit (SIGTERM), Force Quit (SIGKILL), Reveal in Finder, and Copy Diagnostic Summary",
          "Pure AppKit NSStatusBar + on-demand NSPopover destroys SwiftUI/Metal layers on close",
        ],
      },
    },
    architecture: {
      heading: "Split architecture built for quiet permanence",
      lead: "Heavy Mach, IOKit, AppleSMC, and libproc polling stays isolated inside a tiny Rust binary. The SwiftUI desktop client and CLI are strictly read-only against SQLite WAL and a local Unix socket.",
      columns: ["Component", "Implementation", "Role", "Overhead"],
      rows: [
        [
          "oskod daemon",
          "Rust (macOS C FFI / Windows Win32)",
          "Samples CPU, memory, GPU, AppleSMC / PDH RAPL / NVML, I/O, processes & TCP listeners; detects incidents",
          "~9–16 MB RSS · <0.8% CPU",
        ],
        [
          "telemetry.sqlite",
          "Permanent SQLite WAL",
          "Stores hot (5s / 25m), minute (1m / 48h), and permanent hourly, daily energy ledger & incidents locally",
          "~2–15 MB on disk",
        ],
        [
          "Desktop Client",
          "SwiftUI (macOS) · Tauri v2 (Win)",
          "Native macOS 26 Liquid Glass & Windows 11 workbench, EN / 简体中文, safe process controls & tray",
          "0 GPU when closed",
        ],
        [
          "osko CLI",
          "Rust binary",
          "Terminal status, energy, why, top, leaks, and dev commands with --json and --lang en|zh",
          "On-demand",
        ],
      ],
      cliHeading: "Terminal diagnostics, same live data",
      cliLead: "Every subcommand reads the live daemon socket and SQLite history. Pass --json for scripting or --lang zh for Simplified Chinese.",
      copyLabel: "Copy",
      copiedLabel: "Copied",
    },
    install: {
      heading: "Install Osko",
      dmgTitle: `macOS 26+ · Apple Silicon (${TAG})`,
      dmgBody: "Download the Apple Silicon (arm64) disk image, drag Osko.app into Applications, and enable the background LaunchAgent in Settings.",
      dmgButton: `Download Osko-${TAG}-arm64.dmg`,
      zipLink: `ZIP archive (.zip)`,
      shaLink: "SHA256SUMS.txt",
      gatekeeperTitle: "Ad-hoc signed build note",
      gatekeeperBody: "Osko.app is locally ad-hoc signed without an Apple Developer ID. If Gatekeeper blocks first launch on macOS 26, allow it in System Settings → Privacy & Security → Open Anyway, or clear the quarantine attribute:",
      winTitle: `Windows 10/11 · x64 (${TAG})`,
      winBody: "Download the NSIS installer (with bundled oskod & osko CLI) or the self-contained portable ZIP. Runs completely unprivileged via a user-level logon task.",
      winButton: `Download Osko-${TAG}-windows-x64-setup.exe`,
      winZipLink: "Portable ZIP (.zip)",
      sourceTitle: "Build & install from source",
      sourceBody: "macOS (Apple Silicon + Xcode 26 + Rust) or Windows (Rust + pnpm):",
      uninstallNote: "macOS: ./scripts/uninstall-daemon.sh · Windows: .\\scripts\\windows\\uninstall-daemon.ps1 (preserves SQLite history by default).",
    },
    footer: {
      tagline: "Local-first macOS & Windows hardware telemetry. Zero accounts, zero cloud upload.",
      privacy: "Osko sends zero telemetry off your device. This website uses cookie-free Vercel Web Analytics strictly on public / and /zh/ pages, honoring Do Not Track and Global Privacy Control.",
      links: [
        { label: "GitHub Repository", href: REPO_URL },
        { label: `Release ${TAG}`, href: RELEASE_PAGE },
        { label: "Architecture Doc", href: DESIGN_DOC_URL },
        { label: "MIT License", href: LICENSE_URL },
      ],
    },
  },
  zh: {
    key: "zh",
    lang: "zh-Hans",
    ogLocale: "zh_CN",
    path: "/zh/",
    altPath: "/",
    altLabel: "EN",
    selfLabel: "中文",
    skip: "跳到正文",
    title: "Osko — 面向 macOS 与 Windows 的持续硬件遥测与永久能耗诊断",
    description:
      "基于免提权 Rust 后台守护进程（~10 MB 内存、永久 SQLite WAL）与 macOS 26 原生 Liquid Glass / Windows 11 Tauri v2 桌面端的硬件功耗、四轨时间轴与内存增长追踪工具。",
    specLine: `macOS 26+ · Windows 11 · ${TAG}`,
    nav: [
      { href: "#plates", label: "界面预览" },
      { href: "#architecture", label: "分离架构" },
      { href: "#cli", label: "命令行" },
      { href: "#install", label: "下载安装" },
    ],
    githubLabel: "GitHub",
    hero: {
      title: "面向 macOS 与 Windows 的持续硬件遥测工作台。",
      lead: "系统监视器只能看到打开之后的瞬间。Osko 通过约 10 MB 内存的 Rust 常驻后台持续落库，让你在 macOS 26+ 与 Windows 11 上随时回看卡顿、CPU/GPU 功耗账单与内存持续增长现场。",
      proof: "~10 MB 常驻后台 · <0.5% 稳态 CPU · 永久 SQLite WAL 能耗与负载历史",
      primaryCta: `macOS ${TAG} (.dmg)`,
      winCta: `Windows ${TAG} (.exe)`,
      secondaryCta: "从源码编译安装",
      requirements: "Apple Silicon (macOS 26+) · Windows 10/11 (x64) · MIT 开源协议 · 免费",
      lightLabel: "浅色",
      darkLabel: "深色",
      sampleBadge: `截取自 macOS 26 实机运行的 Osko ${TAG}（脱敏工作站样例）`,
      tabs: [
        {
          id: "overview",
          label: "概览",
          caption: "概览 — 顶部悬浮液态玻璃硬件 HUD、2×2 子系统仪表盘、近期异常、30s 主要进程与近 1 小时内存增长。",
          alt: "Osko 在 macOS 26 液态玻璃界面下的概览页面，展示 Apple M1 Max 指标、每核负载、内存分布、功耗、GPU、近期异常与内存增长。",
        },
        {
          id: "timeline",
          label: "时间轴",
          caption: "四轨同步时间轴 — 15m 至 7d 同步展示 CPU、内存与 Swap、功耗与温度、磁盘与网络曲线，拖动即可框选归因。",
          alt: "Osko 四轨同步时间轴页面，展示单调样条曲线、已框选的 8 分钟区间与对应的历史应用占用排行。",
        },
        {
          id: "silicon",
          label: "芯片",
          caption: "Apple Silicon 硬件视图 — E/P 分簇每核实时负载、多核 GPU 三管线与显存、免提权 AppleSMC 四区温度与双风扇转速。",
          alt: "Osko 芯片页面，展示能效核与性能核柱状图、32 核 GPU 整体/渲染/几何分块管线、四区温度与左右风扇转速。",
        },
        {
          id: "processes",
          label: "进程",
          caption: "进程分组与原生 Inspector — 按 .app 包与父进程链自动归组、标记监听端口，侧边抽屉查看子进程角色并执行安全退出。",
          alt: "Osko 进程页面，左侧为按应用归组的进程列表与监听端口徽章，右侧为 macOS 26 原生悬浮 Inspector 抽屉。",
        },
        {
          id: "menubar",
          label: "菜单栏",
          caption: "菜单栏常驻微指标 — 纯 AppKit NSStatusBar 实时读数，点击展开液态玻璃浮窗，关闭即释放全部 Metal 视图零常驻开销。",
          alt: "Osko 原生 macOS 26 液态玻璃菜单栏浮窗，展示 2×2 核心指标、近期异常直达、前 3 进程与 4 种菜单栏显示模式。",
        },
      ],
    },
    ledger: {
      heading: "硬件采集与后台开销实测 — Apple M1 Max",
      items: [
        {
          label: "后台开销",
          value: "~9 MB 内存 · <0.5% CPU",
          detail: "免提权 Rust + C FFI LaunchAgent（oskod），关掉主窗口依然静默采集落库。",
        },
        {
          label: "永久留存",
          value: "5s / 1m · 小时与日账单永久",
          detail: "SQLite WAL 自动归档：25 分钟高频、48 小时分钟级，小时历史、每日耗电账单与异常记录永不过期。",
        },
        {
          label: "硬件传感器",
          value: "AppleSMC · PDH RAPL · NVML",
          detail: "macOS E/P 分簇与四区 SMC；Windows 免提权 CPU RAPL 瓦数/度数、NVIDIA NVML 与 HWiNFO 桥接。",
        },
        {
          label: "跨平台桌面端",
          value: "macOS SwiftUI · Win Tauri v2",
          detail: "只读 SQLite + 本地 Socket 客户端，配菜单栏/系统托盘与浅暗外观，一键热切 EN / 简体中文。",
        },
      ],
    },
    plates: {
      heading: "每个子系统，真实界面直览。",
      intro: "在顶部切换浅色 / 深色模式，即可同步查看 Osko 在 macOS 26 原生 Liquid Glass 下的各模块实机画面。",
      timeline: {
        heading: "四轨同步时间轴，拖动框选定位卡顿元凶",
        body: "风扇突然起转或系统短暂卡顿后，打开时间轴拖动框选峰值区间。Osko 将 CPU、内存与 Swap、功耗与芯片温度、磁盘与网络对齐在 15m 至 7d 标尺上，即时从 SQLite 查出该时段的高占用应用排行。",
        facts: [
          "120Hz 悬停十字准星与样条 Canvas 严格隔离，滑动与交互零重绘卡顿",
          "点击任意异常事件带，自动切换时间尺度并框选对应历史区间",
          "Fritsch-Carlson 单调三次样条绘制，曲线顺滑且无数值过冲",
        ],
      },
      silicon: {
        heading: "免 Root 深入 Apple Silicon 硬件传感",
        body: "无需提权即可持续读取 E/P 分簇每核负载、GPU 整体/渲染/几何分块三管线及活跃显存，以及 AppleSMC 四区温度与双风扇转速，完整记录硬件热力趋势。",
        facts: [
          "E 核与 P 核分簇展示用户态与系统内核态拆分占比",
          "CPU Die、GPU Die、APFS SSD 与电池四区温度实时与峰值追踪",
          "左右双风扇 RPM 占比进度条与窗口温度峰值曲线",
        ],
      },
      processes: {
        heading: "应用归组、原生 Inspector 与零闲置开销菜单栏",
        body: "不再淹没在数百条散乱 Helper 进程中——Osko 按 .app 包与父进程链合并归组并高亮本地 TCP 监听端口。关闭主窗口后，仍可在顶部菜单栏保留精简、全指标、温功或图标常驻监控。",
        facts: [
          "自动解析 Chromium/Electron 渲染器、rustc、swiftc、Python 子进程角色",
          "支持安全退出（SIGTERM）、强制结束（SIGKILL）、Finder 定位与复制诊断摘要",
          "纯 AppKit NSStatusBar + 按需 NSPopover，关闭即销毁 SwiftUI/Metal 视图",
        ],
      },
    },
    architecture: {
      heading: "为长久静默运行设计的分离架构",
      lead: "所有重度 Mach、IOKit、AppleSMC 与 libproc 采集均隔离在轻量 Rust 后台进程中；SwiftUI 客户端与命令行工具仅通过只读 SQLite WAL 与本地 Unix Socket 读取数据。",
      columns: ["组件", "实现栈", "职责", "实测开销"],
      rows: [
        [
          "oskod 守护进程",
          "Rust (macOS C FFI / Windows Win32)",
          "持续采集 CPU、内存、GPU、AppleSMC / PDH RAPL / NVML、磁盘网络、进程与监听端口并检测异常",
          "~9–16 MB 内存 · <0.8% CPU",
        ],
        [
          "telemetry.sqlite",
          "永久 SQLite WAL",
          "本地留存高频（5s/25m）、分钟（1m/48h），小时历史、每日能耗账单与异常记录永久保存",
          "约 2–15 MB 磁盘",
        ],
        [
          "桌面客户端",
          "SwiftUI (macOS) · Tauri v2 (Win)",
          "macOS 26 液态玻璃与 Windows 11 工作台、中英即时切换、安全进程控制与托盘常驻",
          "关闭窗口零 GPU 占用",
        ],
        [
          "osko CLI",
          "Rust 原生命令行",
          "终端执行 status / energy / why / top / leaks / dev，支持 --json 与 --lang en|zh",
          "按需运行",
        ],
      ],
      cliHeading: "终端速查，共享同一份实时与历史数据",
      cliLead: "所有命令直接连接本地守护进程与历史库，支持 --json 便于脚本处理，或加 --lang zh 输出中文。",
      copyLabel: "复制",
      copiedLabel: "已复制",
    },
    install: {
      heading: "下载与安装 Osko",
      dmgTitle: `macOS 26+ · Apple Silicon（${TAG}）`,
      dmgBody: "下载 Apple Silicon (arm64) 镜像，将 Osko.app 拖入「应用程序」，首次打开后在「设置」页一键启用后台采集服务即可。",
      dmgButton: `下载 Osko-${TAG}-arm64.dmg`,
      zipLink: "压缩包 (.zip)",
      shaLink: "SHA256SUMS.txt",
      gatekeeperTitle: "关于本地自签名构建",
      gatekeeperBody: "当前开源发行版采用本地 ad-hoc 签名，未购买 Apple Developer 公证；若 macOS 26 首次拦截，请在「系统设置 → 隐私与安全性」点击「仍要打开」，或在终端执行：",
      winTitle: `Windows 10/11 · x64（${TAG}）`,
      winBody: "下载 NSIS 安装向导（内置 oskod 与 osko CLI）或免编译绿色便携包；通过普通用户级计划任务 7×24 免提权后台采集。",
      winButton: `下载 Osko-${TAG}-windows-x64-setup.exe`,
      winZipLink: "绿色便携包 (.zip)",
      sourceTitle: "从源码一键编译安装",
      sourceBody: "macOS（Apple Silicon + Xcode 26 + Rust）或 Windows（Rust + pnpm）：",
      uninstallNote: "macOS：./scripts/uninstall-daemon.sh · Windows：.\\scripts\\windows\\uninstall-daemon.ps1（默认均保留 SQLite 历史数据）。",
    },
    footer: {
      tagline: "完全本地运行的 macOS & Windows 硬件遥测工具。无账号、无云端上传。",
      privacy: "Osko 桌面端与后台服务不上传任何本机数据。本官网仅在公开页面 / 与 /zh/ 启用免 Cookie 的 Vercel Web Analytics，严格遵守 DNT 与 GPC 隐私信号。",
      links: [
        { label: "GitHub 仓库", href: REPO_URL },
        { label: `发行版 ${TAG}`, href: RELEASE_PAGE },
        { label: "架构说明", href: DESIGN_DOC_URL },
        { label: "MIT 协议", href: LICENSE_URL },
      ],
    },
  },
};
