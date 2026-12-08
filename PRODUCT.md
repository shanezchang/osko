# Osko Architecture

## 设计目标

解决 macOS 活动监视器的两个核心短板：
1. **历史可回溯**：卡顿、升温或内存增长往往发生在打开工具之前；后台静默采集确保随时打开都能回看过去数小时至数十天的完整曲线与进程归因。
2. **原生低开销与硬件深度**：将重采集隔离在 Rust 后台守护进程，桌面端纯只读，同时完整呈现 Apple Silicon（E/P 分簇、多核 GPU、AppleSMC 四区温度与双风扇、APFS SSD、网络接口与电源功耗）。

## 分离架构

| 层级 | 组件 | 职责 | 实测开销 |
|---|---|---|---|
| 采集与存储 | `oskod` (Rust + C FFI, LaunchAgent) | 持续采集 Mach CPU / E·P 分簇每核 / VM 内存与 Swap / IOKit GPU 与电源 / AppleSMC 温度与风扇 / 磁盘网络累计与速率 / 100% 进程覆盖 / 低频 TCP 监听端口；写入三层 SQLite WAL 并通过 Unix Socket 提供实时快照 | ~6–10 MB 物理内存，稳态 0.1%–0.5% CPU |
| 历史数据库 | `~/Library/Application Support/Osko/telemetry.sqlite` | 三层留存：`hot` (5s / 25m)、`minute` (1m / 48h)、`hour` (1h / 30d) + `incidents` (14d) | 约 1–10 MB 磁盘 |
| 桌面端 | `Osko.app` (macOS 原生 SwiftUI `NavigationSplitView`) | 纯只读 SQLite + Unix Socket 客户端 + 安全进程退出/强制结束控制；关闭窗口零常驻开销 | 仅打开窗口时运行 |
| 终端 CLI | `osko` (Rust) | 共享 `osko-core`，终端执行 `status` / `why` / `top` / `leaks` / `dev`（支持 `--json`） | 按需执行 |

## 八大视图

1. **概览**：硬件状态栏、运行摘要条、核心子系统卡片（CPU / 内存 / 功耗与电池 / GPU·磁盘·网络）、近期异常、主要进程、内存增长与监听端口。
2. **时间轴**：`15m / 1h / 6h / 24h / 7d` 同步四轨曲线（CPU / 内存与 Swap / 功耗与温度 / 磁盘与网络）+ 悬停十字准星 + 拖动框选时段归因。
3. **芯片**：E/P 分簇每核实时柱状图、多核 GPU 三管线与显存分配、AppleSMC 四区温度与双风扇转速及历史走势。
4. **内存**：内存构成与 Swap 趋势、`15m / 1h / 6h / 24h` 内存净增长排行。
5. **磁盘与网络**：APFS SSD 型号、容量、SMART、开机与窗口累计读写、活跃磁盘进程；活跃网络接口、IP、VPN 隧道状态、开机与窗口累计流量。
6. **电源与端口**：适配器与 DC 输入、实时功耗、电池健康与循环、近 24h 耗电与峰值、高频唤醒排行、活跃本地服务与监听端口管理。
7. **进程**：按 `.app` Bundle 与父进程链合并的应用组列表 + 右侧详情面板（子进程、角色识别、安全退出 / 强制结束 / 复制摘要）。
8. **后台服务**：`oskod` 运行状态、三层 SQLite 数据概况、LaunchAgent 控制与 CLI 速查。
