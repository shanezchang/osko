export const SITE_ORIGIN = new URL(
  process.env.SITE_URL || "https://osko-mac.vercel.app",
).origin;
export const VERSION = "1.8.1";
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
──────────────────────────────────────────────────────────────────────
CPU:     42.1% (User 33.1% · Sys 9.0%)  Load 4.82 / 5.14 / 4.38  Temp 66.8°C
Memory: 36.40 GiB / 64.00 GiB (App 25.80 GiB · Wired 5.40 GiB · Comp 5.20 GiB)  Swap 256.0 MiB
GPU:    38% (Temp 59.4°C)  Fans: Left Fan 1680 RPM / Right Fan 1810 RPM
Power:  31.4 W (140W Adapter)  Battery: 100% (Health 91.2% · 128 cycles)
Disk:   1.94 TiB / 4.00 TiB (2.06 TiB free · SSD 36.2°C)  Live R 17.5 MB/s W 6.9 MB/s
Net:    en0  Live ↓2.7 MB/s ↑410 KB/s  Since Boot ↓14.80 GiB ↑3.90 GiB`,
    },
    diagnose: {
      cmd: "osko diagnose --from 2026-12-14T14:55 --to 2026-12-14T15:05",
      label: "diagnose",
      output: `## Osko · Local time [2026-12-14T14:55:00, 2026-12-14T15:05:00)
- Observed / legacy / unknown: 10m 0s / 0s / 0s
- Tiers: minute · Located gaps: 0 · Incident records: 1
- Host CPU mean / peak: 38.2% / 89.1% (minute)
- CPU before / after / prior 7d: 9.0% / 11.5% / 14.0%`,
    },
    doctor: {
      cmd: "osko doctor",
      label: "doctor",
      output: `Osko · ok · 2026-12-14T15:20:00
Collector online: yes · ${VERSION}
Database readable: yes · Last write: 2026-12-14T15:19:58 · Write failures: 0`,
    },
    mcp: {
      cmd: "osko mcp",
      label: "mcp",
      output: `# Read-only MCP over stdio (zero network port, zero API key)
{
  "mcpServers": {
    "osko": { "command": "osko", "args": ["mcp"] }
  }
}

# Exposed read-only tools (allowlisted app names only; no paths, PIDs, cmdlines or raw logs)
  osko_doctor    Passive collector & SQLite freshness check (never elevates sampling cadence)
  osko_replay    Single-point replay brief (osko.replay.v1) for a Unix timestamp
  osko_diagnose  Interval summary (osko.diagnose.v1) with coverage, gaps and 7d CPU baseline`,
    },
    mark: {
      cmd: 'osko mark --note "Export stutter"',
      label: "mark",
      output: "Saved #1 · 2026-12-14T15:00:00 · osko why --at 1797260400",
    },
    why: {
      cmd: "osko why --at 2026-12-14T15:00:00",
      label: "why",
      output: `2026-12-14T15:00:00 · saved capture · resolution 5s · 61 samples
Sample 2026-12-14T15:00:00 · Host CPU 68.0% · Memory 12.10 GiB · GPU 48.0%
Host CPU before / after / prior 7d baseline: 53.0% / — / 14.0%
App CPU: 100% = one core · observed apps, not proven causes
  Blender · CPU 312.0% / 465.0% · Memory avg/peak 4.20 GiB / 5.10 GiB · Process logical I/O 82.0 MiB`,
    },
    app: {
      cmd: "osko app --days 7",
      label: "app",
      output: `App CPU: 100% = one core · 7d · observed time, not foreground use
  [App] Blender · observed 3h 24m · starts 4 · last seen 2026-12-14T15:00:00
    Avg/peak: CPU 85.0% / 465.0% · Memory 3.20 GiB / 5.10 GiB · Process logical I/O 4.20 GiB
    Previous equal window, avg: CPU 62.0% · Memory 2.80 GiB · Version —`,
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
      cmd: "osko energy --breakdown --tariff 0.55",
      label: "energy",
      output: `Permanent energy ledger · ¥0.55/kWh
CPU/GPU counters; wall estimate: +30 W, 87% efficiency, covered intervals only.
Today        recorded 8h 0m · measured 630.00 Wh (8h 0m) · legacy estimate — (0s) · est. wall 1.000 kWh · est. cost ¥0.55
    CPU 250.00 Wh · GPU 380.00 Wh · Idle 2h 0m / 90.00 Wh · Active 6h 0m / 540.00 Wh · Unknown input 0s`,
    },
  },
  zh: {
    status: {
      cmd: "osko status --lang zh",
      label: "status",
      output: `Apple M1 Max (MacBookPro18,2 · 10核 CPU 2E+8P · 32核 GPU · 64.00 GiB · macOS 26.2)
oskod ${TAG} (PID 1284, 运行 4d 1h, 自身 CPU 0.2%, 内存 9.4 MiB)
数据库: ~/Library/Application Support/Osko/telemetry.sqlite (4.8 MiB)
──────────────────────────────────────────────────────────────────────
CPU:    42.1% (用户 33.1% · 系统 9.0%)  Load 4.82 / 5.14 / 4.38  温度 66.8°C
内存:  36.40 GiB / 64.00 GiB (App 25.80 GiB · 联动 5.40 GiB · 压缩 5.20 GiB)  Swap 256.0 MiB
GPU:   38% (温度 59.4°C)  风扇: 左风扇 1680 RPM / 右风扇 1810 RPM
电源:  31.4 W (140W 适配器)  电池: 100% (健康 91.2% · 128 次循环)
硬盘:  1.94 TiB / 4.00 TiB (剩余 2.06 TiB · SSD 36.2°C)  实时 ↓17.5 MB/s ↑6.9 MB/s
网络:  en0  实时 ↓2.7 MB/s ↑410 KB/s  开机累计 ↓14.80 GiB ↑3.90 GiB`,
    },
    diagnose: {
      cmd: "osko diagnose --from 2026-12-14T14:55 --to 2026-12-14T15:05 --lang zh",
      label: "diagnose",
      output: `## Osko · 本地时间 [2026-12-14T14:55:00, 2026-12-14T15:05:00)
- 观测 / 旧版估算 / 未知: 10m 0s / 0s / 0s
- 数据层: 分钟 · 可定位缺口: 0 · 异常原始记录: 1
- 整机 CPU 均值 / 峰值: 38.2% / 89.1% (分钟)
- CPU 前一段 / 后一段 / 此前 7 天: 9.0% / 11.5% / 14.0%`,
    },
    doctor: {
      cmd: "osko doctor --lang zh",
      label: "doctor",
      output: `Osko · ok · 2026-12-14T15:20:00
采集器在线: 是 · ${VERSION}
数据库可读: 是 · 最近落库: 2026-12-14T15:19:58 · 写入失败次数: 0`,
    },
    mcp: {
      cmd: "osko mcp",
      label: "mcp",
      output: `# 通过 stdio 暴露只读 MCP 服务（无网络端口、无需 API Key）
{
  "mcpServers": {
    "osko": { "command": "osko", "args": ["mcp"] }
  }
}

# 仅暴露 3 个只读诊断工具（白名单应用名；不含路径、PID、命令行与日志原文）
  osko_doctor    被动检查采集器与本地库新鲜度（不会提升采样频率）
  osko_replay    单点回放摘要（osko.replay.v1），接收 Unix 秒时间戳
  osko_diagnose  区间诊断（osko.diagnose.v1），含覆盖率、缺口与 7 天基线`,
    },
    mark: {
      cmd: 'osko mark --note "导出时卡顿" --lang zh',
      label: "mark",
      output: "已保存现场 #1 · 2026-12-14T15:00:00 · osko why --at 1797260400",
    },
    why: {
      cmd: "osko why --at 2026-12-14T15:00:00 --lang zh",
      label: "why",
      output: `2026-12-14T15:00:00 · 已保存现场 · 分辨率 5s · 61 个样本
样本 2026-12-14T15:00:00 · 整机 CPU 68.0% · 内存 12.10 GiB · GPU 48.0%
整机 CPU 前 / 后 / 此前 7 天基线: 53.0% / — / 14.0%
应用 CPU：单核 100% · 同期应用，不代表因果
  Blender · CPU 312.0% / 465.0% · 内存均值/峰值 4.20 GiB / 5.10 GiB · 进程逻辑 I/O 82.0 MiB`,
    },
    app: {
      cmd: "osko app --days 7 --lang zh",
      label: "app",
      output: `应用 CPU：单核 100% · 7d · 观测时长，非前台使用时长
  [应用] Blender · 观测 3h 24m · 启动 4 · 最后观测 2026-12-14T15:00:00
    均值/峰值: CPU 85.0% / 465.0% · 内存 3.20 GiB / 5.10 GiB · 进程逻辑 I/O 4.20 GiB
    上一等长时段均值: CPU 62.0% · 内存 2.80 GiB · 版本 —`,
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
      cmd: "osko energy --breakdown --tariff 0.55 --lang zh",
      label: "energy",
      output: `永久能耗账单 · ¥0.55/kWh
CPU/GPU 计量；仅对有功率数据的时段估算墙插，额外 30 W、效率 87%。
今日           记录 8h 0m · 实测 630.00 Wh (8h 0m) · 历史估算 — (0s) · 估算墙插 1.000 kWh · 估算电费 ¥0.55
    CPU 250.00 Wh · GPU 380.00 Wh · 空闲 2h 0m / 90.00 Wh · 活跃 6h 0m / 540.00 Wh · 输入状态未知 0s`,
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
    title: "Osko — A local flight recorder for Windows and macOS",
    description:
      "Revisit slowdowns, compare app and project resource use, and estimate electricity costs. Osko records system history locally on Windows 10/11 and Apple Silicon Macs.",
    specLine: `Windows 10/11 · macOS 26+ · ${TAG}`,
    nav: [
      { href: "#windows", label: "Windows" },
      { href: "#plates", label: "macOS" },
      { href: "#architecture", label: "Architecture" },
      { href: "#cli", label: "CLI & MCP" },
      { href: "#install", label: "Install" },
    ],
    githubLabel: "GitHub",
    themeToggleLabel: "Switch site color theme",
    lightbox: {
      close: "Close preview",
      openOriginal: "Open image",
      zoomHint: "Inspect full size",
    },
    hero: {
      title: "What was running when things slowed down?",
      lead: "Osko is a local flight recorder for Windows and macOS. It records system load and app activity in the background, so you can revisit a spike, compare apps and estimate electricity costs.",
      proof: "No account · No uploads · Free under MIT",
      download: `Download Osko ${TAG}`,
      alternatives: "ZIP, checksums & source",
      lightLabel: "Light",
      darkLabel: "Dark",
      platformLabel: "Platform preview",
      winPlatform: "Windows 11",
      macPlatform: "macOS 26",
      original: "Inspect full size",
      winTabs: [
        {
          id: "win-overview",
          label: "Overview",
          caption: "Live 15-minute sparklines, 24h incidents, top apps and daily wall-power estimate on Windows 11.",
          alt: "Osko on Windows 11: AMD Ryzen 7 9700X and RTX 5070 Ti live load, recent events, top apps and daily energy estimate.",
        },
        {
          id: "win-events",
          label: "Events & replay",
          caption: "Replay a saved slowdown against the prior 7-day baseline, top apps and ±5 min Windows event logs.",
          alt: "Osko Windows replay view showing a bookmarked CPU spike, timeline cursor, 7-day baseline and top apps.",
        },
        {
          id: "win-energy",
          label: "Energy",
          caption: "Split recorded energy across CPU, GPU, active and idle hours with permanent daily and monthly bills.",
          alt: "Osko Windows energy ledger showing live watts, 24h curve, CPU and GPU watt-hours, and daily estimated wall cost.",
        },
        {
          id: "win-profiles",
          label: "Profiles",
          caption: "Compare observed app and project resource footprints against the previous 7 days, with version tracking.",
          alt: "Osko Windows app profiles comparing 7-day observed duration, CPU, memory, logical I/O and version stability.",
        },
      ],
      macTabs: [
        {
          id: "overview",
          label: "Overview",
          caption: "Compare live readings with recent incidents and memory growth.",
          alt: "Osko on macOS: M1 Max system load, recent CPU spikes and memory growth by app.",
        },
        {
          id: "timeline",
          label: "Timeline",
          caption: "Select a spike to see which apps were busy at the time.",
          alt: "macOS timeline with an eight-minute interval selected across four graphs and a table of apps.",
        },
        {
          id: "silicon",
          label: "Silicon",
          caption: "Check individual cores, GPU load, temperatures and fan speed.",
          alt: "Osko on macOS showing efficiency and performance cores, GPU pipelines, temperatures and fan speeds.",
        },
        {
          id: "processes",
          label: "Processes",
          caption: "Inspect helper processes and listening ports by app.",
          alt: "macOS process groups and port badges with the inspector open on Xcode.",
        },
        {
          id: "menubar",
          label: "Menu Bar",
          caption: "Check recent incidents without opening the main window.",
          alt: "macOS menu bar popover with live readings, recent incidents and top processes.",
        },
      ],
    },
    ledger: {
      heading: `Windows workbench · ${TAG}`,
      intro: "Native Tauri v2 client for Windows 10/11 (x64). Throttles background polling automatically when unfocused and pauses completely in the tray.",
      showcase: [
        {
          id: "win-events",
          title: "Replay with Windows Event Logs",
          caption: "Compare any saved spike against the preceding 7 days and inspect ±5 min system logs without storing raw logs.",
          alt: "Osko Windows Events and Replay panel showing a saved stutter capture and app breakdown.",
        },
        {
          id: "win-energy",
          title: "Permanent CPU + GPU energy ledger",
          caption: "Integrates actual sampling intervals from CPU RAPL and NVIDIA NVML, split by active vs. idle hours.",
          alt: "Osko Windows permanent energy ledger with monthly report and daily wall estimates.",
        },
      ],
      items: [
        {
          label: "Bookmark a slowdown",
          value: "osko mark",
          detail: "Choose “Record last 5 min” in the tray or toolbar. Osko keeps the available system and top-app samples even after the rolling history expires.",
        },
        {
          label: "Replay or diagnose a range",
          value: "osko diagnose",
          detail: "Pick a moment or drag across a slowdown. Compare CPU load with the preceding week, see gaps and preview a brief. Busy apps are clues, not proof of cause.",
        },
        {
          label: "App & project profiles",
          value: "osko app --days 7",
          detail: "Compare CPU and memory by app or developer working directory with the previous seven days. Time observed isn’t time in the foreground.",
        },
        {
          label: "Energy breakdown",
          value: "osko energy --breakdown",
          detail: "Split recorded energy by CPU and GPU, or by active and idle time. Wall power and cost are estimates for periods with readings only.",
        },
      ],
    },
    plates: {
      heading: "Osko on macOS",
      intro: "Native SwiftUI client built for Apple Silicon on macOS 26. Switch the site theme to inspect every view in Light or Dark.",
      timeline: {
        heading: "What changed during those eight minutes?",
        body: "In this example, disk traffic rises at 13:14. Drag across the spike to compare CPU, memory, power and I/O on the same time scale, then check the apps recorded in that interval.",
        facts: [
          "Switch from the last 15 minutes to a full week",
          "Select an incident to jump to its time window",
          "Compare average CPU, peak memory, wakeups and disk I/O by app",
        ],
      },
      silicon: {
        heading: "See which cores are busy",
        body: "Watch work move between Apple Silicon’s efficiency and performance cores. Compare GPU activity with the temperature and fan readings your Mac exposes, without root access.",
        facts: [
          "User and kernel load per core",
          "GPU utilization by pipeline and video memory use",
          "CPU, GPU, SSD and battery temperatures where available",
        ],
      },
      processes: {
        heading: "Follow a process back to its app",
        body: "Osko groups helpers by app bundle and parent process. Open the inspector to check what each helper does, or keep an eye on the busiest apps from the menu bar.",
        facts: [
          "See which processes have listening TCP ports",
          "Reveal an app in Finder or copy a diagnostic summary",
          "Jump from a menu bar alert to the relevant view",
        ],
      },
    },
    architecture: {
      heading: "What stays on your computer",
      lead: "Closing the window doesn’t stop the background recorder. Windows and macOS have different interfaces but share the same collector, local database and CLI.",
      columns: ["Component", "Implementation", "Role", "Operation"],
      rows: [
        [
          "oskod",
          "Rust",
          "Samples system load, processes and available sensors. On Windows, some temperature and fan readings require HWiNFO shared memory.",
          "System: every 2–5 s",
        ],
        [
          "telemetry.sqlite",
          "SQLite WAL",
          "Keeps high-resolution samples for 25 minutes and minute summaries for 48 hours. Hourly summaries, daily bills, incidents and saved captures don’t expire.",
          "Local disk",
        ],
        [
          "Desktop",
          "Tauri (Windows) · SwiftUI (macOS)",
          "English & Chinese UI. On Windows, polling drops to 15 s when unfocused, pauses in the tray, supports --hidden launch and reuses a read-only WAL handle.",
          "Tray or menu bar",
        ],
        [
          "osko CLI & MCP",
          "Rust",
          "Inspect history with osko doctor / diagnose, or connect an optional local MCP client over stdio for read-only diagnostics without any network port.",
          "On demand / stdio",
        ],
      ],
      cliHeading: "Read the same history in a terminal or MCP client",
      cliLead: "Example outputs below. Use your own local timestamp for replay. Add --json for scripts, --lang zh for Chinese, or wire osko mcp into local agents.",
      copyLabel: "Copy",
      copiedLabel: "Copied",
    },
    install: {
      heading: `Install Osko ${TAG}`,
      dmgTitle: "macOS 26+ · Apple Silicon",
      dmgBody: "Open the disk image, drag Osko.app into Applications, then start the background collector in Osko’s Settings.",
      dmgButton: "Download macOS DMG",
      zipLink: "macOS ZIP",
      shaLink: "SHA256SUMS.txt",
      gatekeeperTitle: "First launch on macOS",
      gatekeeperBody: "The app is ad-hoc signed, not notarized by Apple. Verify the download first. If Gatekeeper blocks it, use System Settings → Privacy & Security → Open Anyway, or run:",
      winTitle: "Windows 10/11 · x64",
      winBody: "The installer includes the collector and CLI. Open Osko and choose Settings → Start Daemon if the collector is offline.",
      winButton: "Download Windows installer (.exe)",
      winZipLink: "Windows portable ZIP",
      portableTitle: "Using the portable ZIP",
      portableBody: "Extract the ZIP, run setup-daemon.ps1 in PowerShell, then open Osko.exe (or pass --hidden to start quietly in the tray). The script registers a user logon task.",
      sourceTitle: "Build from source",
      macSource: "macOS · Apple Silicon, Xcode 26+ and Rust",
      winSource: "Windows · PowerShell, Rust and pnpm",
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
    title: "Osko — Windows 与 macOS 的本地飞行记录仪",
    description:
      "回看卡顿时的系统负载，比较应用与项目的资源占用，按分项用电量估算电费。Osko 在本机保存记录，支持 Windows 10/11 和搭载 Apple Silicon 的 Mac。",
    specLine: `Windows 10/11 · macOS 26+ · ${TAG}`,
    nav: [
      { href: "#windows", label: "Windows" },
      { href: "#plates", label: "macOS" },
      { href: "#architecture", label: "架构" },
      { href: "#cli", label: "CLI 与 MCP" },
      { href: "#install", label: "下载安装" },
    ],
    githubLabel: "GitHub",
    themeToggleLabel: "切换全站明暗外观",
    lightbox: {
      close: "关闭预览",
      openOriginal: "打开原图",
      zoomHint: "放大查看原图",
    },
    hero: {
      title: "刚才卡顿时，\n电脑在忙什么？",
      lead: "Osko 是 Windows 和 macOS 的本地飞行记录仪。它在后台持续记录系统负载和应用活动。即使错过了卡顿的那一刻，也能回看现场、比较应用占用、估算电费。",
      proof: "无需账号 · 数据不上传 · MIT 免费开源",
      download: `下载 Osko ${TAG}`,
      alternatives: "ZIP、校验与源码",
      lightLabel: "浅色",
      darkLabel: "深色",
      platformLabel: "平台预览切换",
      winPlatform: "Windows 11",
      macPlatform: "macOS 26",
      original: "放大查看",
      winTabs: [
        {
          id: "win-overview",
          label: "总览",
          caption: "Windows 11 实时 15 分钟曲线、24 小时异常、Top 应用与今日墙插用电估算。",
          alt: "Windows 11 端 Osko 总览：Ryzen 7 9700X 与 RTX 5070 Ti 实时负载、24 小时事件、主要应用与今日用电估算。",
        },
        {
          id: "win-events",
          label: "事件与回放",
          caption: "将保存的卡顿现场与前 7 天基线、同期应用及前后 5 分钟 Windows 事件日志同屏对照。",
          alt: "Windows 端 Osko 事件与回放界面：展示已保存的卡顿曲线、时间游标、7 天基线与同期应用。",
        },
        {
          id: "win-energy",
          label: "能耗账单",
          caption: "按 CPU 与 GPU、活跃与闲置时段拆分实测能耗，持续沉淀每日与每月电费账单。",
          alt: "Windows 端 Osko 永久能耗账单：实时功率、24 小时曲线、CPU/GPU 分项耗电与每日估算电费。",
        },
        {
          id: "win-profiles",
          label: "应用画像",
          caption: "按 7 天观测时长对比应用与项目目录的资源开销，并跟踪版本号变更。",
          alt: "Windows 端 Osko 应用画像：对比 7 天观测时长、CPU、内存、逻辑 I/O 与版本号变化。",
        },
      ],
      macTabs: [
        {
          id: "overview",
          label: "概览",
          caption: "对照实时读数、近期异常和各应用的内存增长。",
          alt: "macOS 概览：M1 Max 系统负载、近期 CPU 峰值与各应用的内存增长。",
        },
        {
          id: "timeline",
          label: "时间轴",
          caption: "框选负载峰值，查看同一时段有哪些应用在忙。",
          alt: "macOS 四轨时间轴，已框选 8 分钟区间，下方列出同期应用占用。",
        },
        {
          id: "silicon",
          label: "芯片",
          caption: "查看每个核心的负载、GPU 占用、温度与风扇转速。",
          alt: "macOS 芯片视图：能效核与性能核、GPU 管线、温度和风扇转速。",
        },
        {
          id: "processes",
          label: "进程",
          caption: "按应用查看辅助进程和监听端口。",
          alt: "macOS 进程分组与监听端口，右侧展开 Xcode 检查器。",
        },
        {
          id: "menubar",
          label: "菜单栏",
          caption: "不用打开主窗口，也能从菜单栏查看近期异常。",
          alt: "macOS 菜单栏浮窗，显示实时读数、近期异常和主要进程。",
        },
      ],
    },
    ledger: {
      heading: `Windows 工作台 · ${TAG}`,
      intro: "专为 Windows 10/11（x64）打造的 Tauri v2 桌面端。窗口失焦自动降频，隐藏到托盘后彻底暂停轮询，不给后台采集添负担。",
      showcase: [
        {
          id: "win-events",
          title: "单点回放联动 Windows 事件日志",
          caption: "任意已保存现场均可对照前 7 天 CPU 基线，并按需拉取前后 5 分钟系统日志（原文不落库）。",
          alt: "Windows 端 Osko 事件与回放界面截图，展示卡顿波形、基线对比与同期应用。",
        },
        {
          id: "win-energy",
          title: "CPU + GPU 分项永久能耗账单",
          caption: "按实际采样间隔积分 CPU RAPL 与 NVIDIA NVML 读数，区分活跃与闲置时段估算墙插电费。",
          alt: "Windows 端 Osko 永久能耗账单截图，展示月报汇总与每日用电条形图。",
        },
      ],
      items: [
        {
          label: "标记刚才的卡顿",
          value: "osko mark",
          detail: "在托盘或顶栏点「记录刚才」，保存最近 5 分钟已有的系统和主要应用样本。常规历史滚动清理后，现场仍会保留。",
        },
        {
          label: "单点回放与整段诊断",
          value: "osko diagnose",
          detail: "点选一个时刻，或框选整段卡顿。对照此前 7 天的 CPU 负载，查看采集缺口，预览诊断摘要。同期应用只是线索，不能据此判定原因。",
        },
        {
          label: "应用与项目画像",
          value: "osko app --days 7",
          detail: "按应用或开发进程的工作目录，对比最近 7 天和此前 7 天的 CPU 与内存占用。观测时长不等于前台使用时长。",
        },
        {
          label: "分项能耗账单",
          value: "osko energy --breakdown",
          detail: "分别查看 CPU、GPU 耗电和活跃、闲置时段的用电量。墙插用电和电费只按有功耗记录的时段估算。",
        },
      ],
    },
    plates: {
      heading: "macOS 版实机预览",
      intro: "为 Apple Silicon 原生打造的 macOS 26 SwiftUI 客户端。切换全站浅色或深色外观，所有实机图会同步响应。",
      timeline: {
        heading: "这 8 分钟里，哪些指标变了？",
        body: "图中从 13:14 开始，磁盘吞吐量突然升高。沿时间轴框选这段区间，对照 CPU、内存、功耗和读写变化，再看当时有哪些应用在运行。",
        facts: [
          "时间跨度可从最近 15 分钟切换到一周",
          "点选异常事件，直接跳到对应时段",
          "逐个应用比较平均 CPU 占用、内存峰值、唤醒次数与磁盘读写量",
        ],
      },
      silicon: {
        heading: "看看哪些核心在忙",
        body: "观察 Apple Silicon 的能效核与性能核如何分担负载，结合 GPU 占用、温度与风扇转速查看散热情况。无需管理员权限。",
        facts: [
          "逐核查看用户态与内核态占用",
          "对照 GPU 各管线负载和显存用量",
          "按机型查看可用的 CPU、GPU、SSD 和电池温度",
        ],
      },
      processes: {
        heading: "从辅助进程找到所属应用",
        body: "Osko 按应用包和父进程归组。打开检查器查看各个辅助进程的用途，或直接在菜单栏查看当前占用最高的应用。",
        facts: [
          "查看进程正在监听的 TCP 端口",
          "在访达中定位应用，或复制诊断摘要",
          "从菜单栏中的异常记录跳到相应视图",
        ],
      },
    },
    architecture: {
      heading: "哪些数据保存在本机？",
      lead: "关闭主窗口，后台仍会记录。Windows 和 macOS 各有自己的界面，共用同一套采集器、本地数据库和命令行工具。",
      columns: ["组件", "实现", "职责", "运行方式"],
      rows: [
        [
          "oskod",
          "Rust",
          "采集系统负载、进程和可用传感器读数。Windows 的部分温度和风扇读数需要 HWiNFO 共享内存。",
          "系统采样间隔 2–5 秒",
        ],
        [
          "telemetry.sqlite",
          "SQLite WAL",
          "高频样本保留 25 分钟，分钟汇总保留 48 小时。小时汇总、每日账单、事件和已保存的现场不会自动过期。",
          "本地磁盘",
        ],
        [
          "桌面客户端",
          "Tauri（Windows）· SwiftUI（macOS）",
          "支持中英文切换。Windows 客户端失焦自动降频至 15 秒，隐藏到托盘暂停轮询，支持 --hidden 静默启动并复用只读 WAL 连接。",
          "托盘或菜单栏",
        ],
        [
          "osko CLI 与 MCP",
          "Rust",
          "用 osko doctor / diagnose 排查记录；也可让本地 AI Agent 通过 stdio 接入只读 MCP 诊断，无需监听任何网络端口。",
          "按需运行 / stdio",
        ],
      ],
      cliHeading: "在终端或 AI Agent 中查看同一份记录",
      cliLead: "下方是示例输出节选。回放时请换成自己的本地时间。加 --json 便于脚本处理，加 --lang zh 输出中文，或通过 osko mcp 接入本地 Agent。",
      copyLabel: "复制",
      copiedLabel: "已复制",
    },
    install: {
      heading: `下载与安装 Osko ${TAG}`,
      dmgTitle: "macOS 26+ · Apple Silicon",
      dmgBody: "打开镜像，将 Osko.app 拖入「应用程序」，再到 Osko 的「设置」中启用后台采集服务。",
      dmgButton: "下载 macOS 镜像 (.dmg)",
      zipLink: "macOS 压缩包 (.zip)",
      shaLink: "SHA256SUMS.txt",
      gatekeeperTitle: "首次打开 macOS 版",
      gatekeeperBody: "应用采用本地签名，未经 Apple 公证。请先校验下载文件。若系统拦截，可在「系统设置 → 隐私与安全性」选择「仍要打开」，或在终端执行：",
      winTitle: "Windows 10/11 · x64",
      winBody: "安装包已包含采集器和命令行工具。打开 Osko 后，如果采集器离线，请在「设置」中点击「启动服务」。",
      winButton: "下载 Windows 安装包 (.exe)",
      winZipLink: "Windows 便携包 (.zip)",
      portableTitle: "使用 Windows 便携包",
      portableBody: "解压后，用 PowerShell 运行 setup-daemon.ps1，再打开 Osko.exe（也可加 --hidden 静默驻留托盘）。脚本会注册当前用户的登录任务，登录时自动启动采集器。",
      sourceTitle: "从源码编译安装",
      macSource: "macOS · Apple Silicon、Xcode 26+ 和 Rust",
      winSource: "Windows · PowerShell、Rust 和 pnpm",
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
