use anyhow::{Context, Result, bail};
use osko_core::db::TelemetryDb;
use osko_core::models::{IpcRequest, IpcResponse, LiveSnapshot};
use osko_core::paths;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ipc_call(req: &IpcRequest) -> Result<IpcResponse> {
    let sock = paths::socket_path();
    let mut stream = UnixStream::connect(&sock).with_context(|| {
        format!(
            "无法连接到后台采集服务 ({})，请先启动 oskod",
            sock.display()
        )
    })?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;

    let mut payload = serde_json::to_string(req)?;
    payload.push('\n');
    stream.write_all(payload.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if line.trim().is_empty() {
        bail!("empty response from oskod");
    }
    let resp: IpcResponse = serde_json::from_str(line.trim())?;
    Ok(resp)
}

fn fetch_live() -> Result<LiveSnapshot> {
    match ipc_call(&IpcRequest::Live)? {
        IpcResponse::Live { data } => Ok(*data),
        IpcResponse::Error { message } => bail!("oskod error: {message}"),
        other => bail!("unexpected response: {other:?}"),
    }
}

fn fmt_bytes(b: u64) -> String {
    const TIB: f64 = 1_099_511_627_776.0;
    const GIB: f64 = 1_073_741_824.0;
    const MIB: f64 = 1_048_576.0;
    if b as f64 >= TIB {
        format!("{:.2} TiB", b as f64 / TIB)
    } else if b as f64 >= GIB {
        format!("{:.2} GiB", b as f64 / GIB)
    } else if b as f64 >= MIB {
        format!("{:.1} MiB", b as f64 / MIB)
    } else {
        format!("{} KiB", b / 1024)
    }
}

fn fmt_delta_bytes(delta: i64) -> String {
    let sign = if delta >= 0 { "+" } else { "-" };
    format!("{sign}{}", fmt_bytes(delta.unsigned_abs()))
}

fn fmt_rate(bps: f64) -> String {
    const MIB: f64 = 1_048_576.0;
    const KIB: f64 = 1024.0;
    if bps >= MIB {
        format!("{:.1} MB/s", bps / MIB)
    } else if bps >= KIB {
        format!("{:.0} KB/s", bps / KIB)
    } else {
        format!("{:.0} B/s", bps)
    }
}

fn fmt_duration(secs: u64) -> String {
    if secs >= 86_400 {
        format!("{}d {}h", secs / 86_400, (secs % 86_400) / 3600)
    } else if secs >= 3600 {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m {}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json_mode = args.iter().any(|a| a == "--json");
    let cmd = args
        .first()
        .map(String::as_str)
        .filter(|s| !s.starts_with('-'))
        .unwrap_or("status");

    match cmd {
        "status" => cmd_status(json_mode),
        "why" => {
            let hours = parse_flag_i64(&args, "--hours").unwrap_or(24).max(1);
            cmd_why(hours, json_mode)
        }
        "top" => {
            let by = parse_flag_str(&args, "--by").unwrap_or("cpu");
            let limit = parse_flag_i64(&args, "--limit").unwrap_or(15).clamp(1, 100) as usize;
            cmd_top(by, limit, json_mode)
        }
        "leaks" => {
            let hours = parse_flag_i64(&args, "--hours").unwrap_or(6).max(1);
            let limit = parse_flag_i64(&args, "--limit").unwrap_or(15).clamp(1, 50) as usize;
            cmd_leaks(hours, limit, json_mode)
        }
        "dev" => cmd_dev(json_mode),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => {
            eprintln!("Unknown command: {other}");
            print_help();
            std::process::exit(2);
        }
    }
}

fn parse_flag_str<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let pos = args.iter().position(|a| a == flag)?;
    args.get(pos + 1).map(String::as_str)
}

fn parse_flag_i64(args: &[String], flag: &str) -> Option<i64> {
    parse_flag_str(args, flag)?.parse::<i64>().ok()
}

fn print_help() {
    println!(
        "Osko — macOS 系统硬件与历史负载诊断\n\n\
         用法:\n  \
           osko status [--json]                     查看后台服务与当前硬件、负载概况\n  \
           osko why [--hours 24] [--json]           查看近期异常、主要进程与内存增长\n  \
           osko top [--by cpu|mem|wakeups] [--limit 15] [--json]\n  \
           osko leaks [--hours 6] [--limit 15] [--json]  查看内存净增长排行\n  \
           osko dev [--json]                        查看活跃本地服务与监听端口"
    );
}

fn cmd_status(json_mode: bool) -> Result<()> {
    let snap = fetch_live()?;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }
    let hw = &snap.hardware;
    let h = &snap.host;
    let d = &snap.daemon;
    println!(
        "{} ({} · {}核 CPU {}E+{}P · {}核 GPU · {} · {})",
        hw.chip_name,
        hw.model_id,
        hw.cpu_cores_total,
        hw.cpu_cores_efficiency,
        hw.cpu_cores_performance,
        hw.gpu_cores,
        fmt_bytes(hw.mem_physical_bytes),
        hw.os_version
    );
    println!(
        "oskod v{} (PID {}, 运行 {}, 自身 CPU {:.1}%, 内存 {})",
        d.version,
        d.pid,
        fmt_duration(d.uptime_secs),
        d.self_cpu_pct,
        fmt_bytes(d.self_mem_bytes)
    );
    println!(
        "数据库: {} ({}) · hot {} / min {} / hour {} / incidents {}",
        d.db_path,
        fmt_bytes(d.db_size_bytes),
        d.hot_rows,
        d.minute_rows,
        d.hour_rows,
        d.incident_count
    );
    println!("──────────────────────────────────────────────────────────────────────");
    println!(
        "CPU:   {:5.1}% (用户 {:.1}% · 系统 {:.1}%)  Load {:.2} / {:.2} / {:.2}  温度 {}",
        h.cpu_total,
        h.cpu_user,
        h.cpu_system,
        h.load_1m,
        h.load_5m,
        h.load_15m,
        h.cpu_temp_c
            .map(|t| format!("{t:.1}°C"))
            .unwrap_or_else(|| "—".into())
    );
    println!(
        "内存:  {} / {} (App {} · 联动 {} · 压缩 {})  Swap {}",
        fmt_bytes(h.mem_used),
        fmt_bytes(h.mem_physical),
        fmt_bytes(h.mem_app),
        fmt_bytes(h.mem_wired),
        fmt_bytes(h.mem_compressed),
        fmt_bytes(h.swap_used)
    );
    let gpu_str = h
        .gpu_pct
        .map(|g| format!("{g:.0}%"))
        .unwrap_or_else(|| "—".into());
    let gpu_temp = h
        .gpu_temp_c
        .map(|t| format!("{t:.1}°C"))
        .unwrap_or_else(|| "—".into());
    let fans_str = if h.fans.is_empty() {
        "—".into()
    } else {
        h.fans
            .iter()
            .map(|f| format!("{} {:.0} RPM", f.name, f.rpm))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    println!("GPU:   {gpu_str} (温度 {gpu_temp})  风扇: {fans_str}");
    let power_str = h
        .power_watts
        .map(|w| format!("{w:.1} W"))
        .unwrap_or_else(|| "—".into());
    let adapter_str = hw
        .adapter_watts
        .map(|w| format!("{w}W 适配器"))
        .unwrap_or_else(|| "电池".into());
    let batt_str = h
        .battery_pct
        .map(|b| format!("{b:.0}% (健康 {:.1}% · {} 次循环)", h.battery_health_pct.unwrap_or(0.0), h.battery_cycles.unwrap_or(0)))
        .unwrap_or_else(|| "—".into());
    println!("电源:  {power_str} ({adapter_str})  电池: {batt_str}");
    println!(
        "硬盘:  {} / {} (剩余 {} · SSD {})  实时 ↓{} ↑{}",
        fmt_bytes(h.disk_used_bytes),
        fmt_bytes(h.disk_total_bytes),
        fmt_bytes(h.disk_avail_bytes),
        h.ssd_temp_c.map(|t| format!("{t:.1}°C")).unwrap_or_else(|| "—".into()),
        fmt_rate(h.disk_read_bps),
        fmt_rate(h.disk_write_bps)
    );
    println!(
        "网络:  {} ({})  实时 ↓{} ↑{}  开机累计 ↓{} ↑{}",
        h.net_interface.as_deref().unwrap_or("—"),
        h.net_ipv4.as_deref().unwrap_or("—"),
        fmt_rate(h.net_in_bps),
        fmt_rate(h.net_out_bps),
        fmt_bytes(h.net_in_total_bytes),
        fmt_bytes(h.net_out_total_bytes)
    );
    println!(
        "覆盖:  {} 进程 (原生 {} · ps 补充 {} · 采集 {:.1} ms)",
        snap.coverage.total_processes,
        snap.coverage.native_count,
        snap.coverage.ps_fallback_count,
        snap.coverage.sample_ms
    );
    Ok(())
}

fn cmd_why(hours: i64, json_mode: bool) -> Result<()> {
    let now = now_unix_ts();
    let from = now - hours * 3600;
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    let incidents = db.query_recent_incidents(from, 15)?;
    let growth = db.query_memory_growth(now - 3600, now, 5)?;
    let live = fetch_live().ok();

    if json_mode {
        let out = serde_json::json!({
            "window_hours": hours,
            "incidents": incidents,
            "memory_growth_1h": growth,
            "live_top_cpu": live.as_ref().map(|s| s.groups.iter().take(5).collect::<Vec<_>>()),
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    println!("=== 近 {hours} 小时诊断结论 ===");
    if incidents.is_empty() {
        println!("• 近期未检测到持续性 CPU 飙升、内存压力或温控异常。");
    } else {
        println!("• 检测到 {} 条异常事件：", incidents.len());
        for inc in &incidents {
            let ago = fmt_duration((now - inc.end_ts).max(0) as u64);
            println!(
                "  [{:<8}] {:<24} {} (约 {} 前)",
                inc.severity.to_uppercase(),
                inc.title,
                inc.summary,
                ago
            );
        }
    }

    if let Some(snap) = live {
        println!("\n=== 当前 30s 平均高占用 Top 5 ===");
        for g in snap.groups.iter().take(5) {
            println!(
                "  {:<24} CPU {:6.1}%  内存 {:>10}  唤醒 {:6.0}/s",
                g.name,
                g.cpu_30s,
                fmt_bytes(g.mem_bytes),
                g.wakeups_per_sec
            );
        }
    }

    let growing: Vec<_> = growth.iter().filter(|g| g.delta_bytes > 50 * 1_048_576).collect();
    if !growing.is_empty() {
        println!("\n=== 近 1 小时内存净增长明显 (>50 MiB) ===");
        for g in growing {
            println!(
                "  {:<24} {} -> {} ({}, 单调率 {:.0}%)",
                g.name,
                fmt_bytes(g.start_bytes),
                fmt_bytes(g.end_bytes),
                fmt_delta_bytes(g.delta_bytes),
                g.growth_ratio * 100.0
            );
        }
    }
    Ok(())
}

fn cmd_top(by: &str, limit: usize, json_mode: bool) -> Result<()> {
    let mut snap = fetch_live()?;
    match by {
        "mem" | "memory" => snap.groups.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes)),
        "wakeups" | "energy" => snap
            .groups
            .sort_by(|a, b| b.wakeups_per_sec.total_cmp(&a.wakeups_per_sec)),
        _ => snap
            .groups
            .sort_by(|a, b| b.cpu_30s.total_cmp(&a.cpu_30s)),
    }
    snap.groups.truncate(limit);

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&snap.groups)?);
        return Ok(());
    }

    println!(
        "{:<26} {:>9} {:>11} {:>10} {:>6}  端口",
        "应用", "CPU(30s)", "内存", "唤醒/s", "进程"
    );
    println!("{}", "─".repeat(78));
    for g in &snap.groups {
        let ports = if g.listening_ports.is_empty() {
            String::new()
        } else {
            g.listening_ports
                .iter()
                .take(4)
                .map(|p| format!(":{p}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        println!(
            "{:<26} {:>8.1}% {:>11} {:>9.0}/s {:>6}  {}",
            truncate_str(&g.name, 26),
            g.cpu_30s,
            fmt_bytes(g.mem_bytes),
            g.wakeups_per_sec,
            g.process_count,
            ports
        );
    }
    Ok(())
}

fn cmd_leaks(hours: i64, limit: usize, json_mode: bool) -> Result<()> {
    let now = now_unix_ts();
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    let rows = db.query_memory_growth(now - hours * 3600, now, limit)?;

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }

    if rows.is_empty() {
        println!("暂无足够的近 {hours} 小时历史样本，请等待后台采集累计几分钟后再查看。");
        return Ok(());
    }

    println!(
        "{:<26} {:>11} {:>11} {:>12} {:>8}",
        "应用", "起始内存", "当前内存", "净变化", "单调率"
    );
    println!("{}", "─".repeat(74));
    for r in &rows {
        println!(
            "{:<26} {:>11} {:>11} {:>12} {:>7.0}%",
            truncate_str(&r.name, 26),
            fmt_bytes(r.start_bytes),
            fmt_bytes(r.end_bytes),
            fmt_delta_bytes(r.delta_bytes),
            r.growth_ratio * 100.0
        );
    }
    Ok(())
}

fn cmd_dev(json_mode: bool) -> Result<()> {
    let snap = fetch_live()?;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&snap.dev_services)?);
        return Ok(());
    }

    if snap.dev_services.is_empty() {
        println!("当前未检测到活跃的本地开发服务或监听端口。");
        return Ok(());
    }

    println!(
        "{:<8} {:<16} {:<8} {:>10} {:>14}  工作目录",
        "PID", "进程", "类型", "内存", "监听端口"
    );
    println!("{}", "─".repeat(92));
    for d in &snap.dev_services {
        let ports = if d.ports.is_empty() {
            "—".to_string()
        } else {
            d.ports
                .iter()
                .take(3)
                .map(|p| format!(":{p}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        let cwd = d.cwd.as_deref().unwrap_or("—");
        println!(
            "{:<8} {:<16} {:<8} {:>10} {:>14}  {}",
            d.pid,
            truncate_str(&d.name, 16),
            d.runtime,
            fmt_bytes(d.mem_bytes),
            ports,
            cwd
        );
    }
    Ok(())
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars.saturating_sub(1) {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    if out.is_empty() { s.to_string() } else { out }
}
