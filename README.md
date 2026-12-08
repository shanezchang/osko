# Osko

面向 macOS 26+（Apple Silicon）的持续后台采集、硬件遥测与历史负载诊断工具。

Osko 采用 **Rust 常驻后台服务 (`oskod`) + 三层 SQLite WAL 历史库 + macOS 原生 SwiftUI 客户端 (`Osko.app`) + 终端 CLI (`osko`)** 分离架构：

- **关掉窗口仍持续记录**：后台 LaunchAgent 仅占 **~8–16 MB 内存、<0.5% 稳态 CPU**，自动维护 25 分钟高频（5s）/ 48 小时分钟级 / 30 天小时级历史数据。
- **macOS 26 原生 Liquid Glass 界面 + 菜单栏常驻微指标**：整窗桌面透光、批处理液态玻璃仪表盘、全 8 页悬浮玻璃 HUD 顶栏与原生悬浮 Inspector；顶部菜单栏常驻实时微指标（支持精简 / 全指标 / 温功 / 图标四种模式），点击展开液态玻璃微面板直达任意模块。
- **Apple Silicon 硬件视图**：E/P 分簇每核负载、多核 GPU 三管线（整体占用 / 渲染 / 几何分块）与显存分配、免提权 AppleSMC 四区温度（CPU / GPU / SSD / 电池）与双风扇转速。
- **同步四轨时间轴**：支持 `15m / 1h / 6h / 24h / 7d` 同步曲线（CPU / 内存与 Swap / 功耗与温度 / 磁盘与网络），拖动框选任意区间即刻查看该时段占用排行。
- **磁盘、网络与电源统计**：SSD 容量与 SMART、开机及窗口累计读写与流量、实时整机功耗（W）与 DC 输入、电池健康与循环、高频唤醒排行，以及活跃本地服务与监听端口管理。
- **自动异常记录与内存增长追踪**：后台记录 CPU 高负载、内存压力、Swap 增长、磁盘高负载与高频唤醒，点击即可跳转对应历史区间；自动统计窗口内存净增量。

## 安装

### 方式一：下载安装包（推荐）

前往 [GitHub Releases](https://github.com/shanezchang/osko/releases) 下载最新版 `Osko-v*-arm64.dmg`：
1. 打开 DMG，将 **Osko.app** 拖入 **Applications**。
2. 首次启动可在「后台服务」页面一键启用常驻采集服务（`oskod` LaunchAgent，免 Root、开机自启）。

> 说明：当前版本为本地自签名构建；若首次打开遇到 macOS 拦截，可右键 `Osko.app` →「打开」，或在终端执行 `xattr -dr com.apple.quarantine /Applications/Osko.app`。

### 方式二：从源码一键编译并安装

```bash
git clone https://github.com/shanezchang/osko.git
cd osko

# 一键编译 Release、安装 /Applications/Osko.app、配置后台服务并启动
./scripts/install-app.sh
```

也可以分步执行：

```bash
./scripts/build-app.sh        # 仅编译并组装 .build/app/Osko.app
./scripts/install-daemon.sh   # 仅安装/热升级后台 LaunchAgent 与 ~/.local/bin/osko
```

## 终端 CLI

安装后台服务后，`osko` CLI 位于 `~/Library/Application Support/Osko/bin/osko`（若 `~/.local/bin` 存在会自动软链）：

```bash
osko status                 # 后台服务与当前硬件、CPU、内存与功耗概况
osko why                    # 近 24 小时异常记录、主要进程与内存增长
osko top --by mem           # 实时 Top 15（支持 --by cpu|mem|wakeups）
osko leaks --hours 6        # 近 6 小时内存净增长排行
osko dev                    # 活跃本地服务、监听端口与工作目录
```

所有命令均支持 `--json` 输出。

## 打包与发版

```bash
# 本地生成 dist/Osko-v<version>-arm64.dmg、.zip 与 SHA256SUMS.txt
./scripts/package-release.sh

# 推送版本标签后，GitHub Actions 会自动构建并发布 Release 资产
git tag v1.1.0 && git push origin v1.1.0
```

## 目录结构

```text
daemon/
├── crates/osko-core/        # 三层 SQLite WAL schema、IPC 模型、异常检测
├── crates/oskod/            # Rust + C FFI 常驻采集守护进程（Mach / IOKit / AppleSMC / libproc）
└── crates/osko-cli/         # 原生命令行工具 `osko`
Sources/Osko/
├── Data/                    # 只读 SQLite WAL 读取器、Unix Socket 客户端、LaunchAgent 管理
├── UI/                      # 设计系统与 Fritsch-Carlson 单调样条图表组件
└── Views/                   # NavigationSplitView 八大视图
scripts/
├── build-app.sh             # 编译 Rust + SwiftUI Release 并组装自包含 Osko.app
├── install-app.sh           # 编译、安装至 /Applications 并热升级后台服务
├── package-release.sh       # 打包拖拽式 DMG、ZIP 与 SHA256SUMS.txt
├── install-daemon.sh        # 安装并启动用户级 LaunchAgent
└── uninstall-daemon.sh      # 停止并卸载 LaunchAgent（默认保留历史数据）
.github/workflows/
├── ci.yml                   # main 分支自动 clippy / cargo test / swift test
└── release.yml              # v* 标签自动构建 DMG/ZIP 并发布 GitHub Release
```

## 开发验证与卸载

```bash
# 本地测试
(cd daemon && cargo clippy --all-targets -- -D warnings && cargo nextest run)
swift test

# 卸载后台服务
./scripts/uninstall-daemon.sh              # 停止自启，保留历史数据
./scripts/uninstall-daemon.sh --purge-data # 同时删除 ~/Library/Application Support/Osko
```
