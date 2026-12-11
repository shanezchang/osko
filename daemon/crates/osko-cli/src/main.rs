use anyhow::{Context, Result, bail};
use osko_core::db::TelemetryDb;
use osko_core::ipc;
use osko_core::models::{IncidentRecord, IpcRequest, IpcResponse, LiveSnapshot};
use osko_core::paths;
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_HOURS: i64 = 24 * 365;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    En,
    Zh,
}

impl Lang {
    fn from_str(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "en" | "en-us" | "english" => Some(Lang::En),
            "zh" | "zh-cn" | "zh-hans" | "cn" => Some(Lang::Zh),
            _ => None,
        }
    }

    fn from_env() -> Self {
        std::env::var("OSKO_LANG")
            .ok()
            .and_then(|v| Self::from_str(v.trim()))
            .unwrap_or(Lang::En)
    }

    fn t<'a>(self, en: &'a str, zh: &'a str) -> &'a str {
        match self {
            Lang::En => en,
            Lang::Zh => zh,
        }
    }

    fn fan_name(self, raw: &str) -> &str {
        match (self, raw) {
            (Lang::En, "左风扇") => "Left Fan",
            (Lang::En, "右风扇") => "Right Fan",
            (Lang::En, "系统风扇") => "System Fan",
            (Lang::Zh, "Left Fan") => "左风扇",
            (Lang::Zh, "Right Fan") => "右风扇",
            (Lang::Zh, "System Fan") => "系统风扇",
            _ => raw,
        }
    }

    fn incident_title(self, inc: &IncidentRecord) -> String {
        if self == Lang::En {
            return inc.title.clone();
        }
        let peak = if inc.peak_value.is_finite() {
            inc.peak_value
        } else {
            0.0
        };
        match inc.kind.as_str() {
            "cpu_spike" => format!("CPU 飙升 {:.0}%", peak),
            "memory_pressure" => format!("内存压力过高 ({:.0}% 已用)", peak),
            "swap_surge" => format!("Swap 激增至 {:.1} GiB", peak),
            "disk_storm" => format!("高强度磁盘 I/O {:.0} MB/s", peak),
            "thermal_throttle" => "触发温控降频".into(),
            "wakeup_storm" => format!("高频唤醒 {:.0}/s", peak),
            _ => inc.title.clone(),
        }
    }

    fn incident_summary(self, inc: &IncidentRecord) -> String {
        if self == Lang::En {
            return inc.summary.clone();
        }
        let dur = (inc.end_ts - inc.start_ts).max(5);
        let details: Option<serde_json::Value> = serde_json::from_str(&inc.details_json).ok();
        match inc.kind.as_str() {
            "cpu_spike" => {
                let top = details
                    .as_ref()
                    .and_then(|d| d.get("top"))
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .take(2)
                            .filter_map(|item| {
                                let pair = item.as_array()?;
                                Some(format!(
                                    "{} {:.0}%",
                                    pair.first()?.as_str()?,
                                    pair.get(1)?.as_f64()?
                                ))
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                if top.is_empty() {
                    format!("持续 {dur}s")
                } else {
                    format!("持续 {dur}s · {top}")
                }
            }
            "memory_pressure" => {
                let top = details
                    .as_ref()
                    .and_then(|d| d.get("top_gb"))
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .take(2)
                            .filter_map(|item| {
                                let pair = item.as_array()?;
                                Some(format!(
                                    "{} {:.1}G",
                                    pair.first()?.as_str()?,
                                    pair.get(1)?.as_f64()?
                                ))
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                if top.is_empty() {
                    inc.summary.clone()
                } else {
                    format!("主要占用: {top}")
                }
            }
            "swap_surge" => {
                let delta_mb = details
                    .as_ref()
                    .and_then(|d| d.get("delta_mb"))
                    .and_then(|v| v.as_f64())
                    .filter(|v| v.is_finite() && *v > 0.0);
                let app = inc.primary_app_name.as_deref().unwrap_or("未知应用");
                if let Some(mb) = delta_mb {
                    let window_str = details
                        .as_ref()
                        .and_then(|d| d.get("elapsed_secs"))
                        .and_then(|v| v.as_i64())
                        .map(|s| {
                            if s >= 60 {
                                format!("{} 分钟", (s + 30) / 60)
                            } else {
                                format!("{s} 秒")
                            }
                        })
                        .unwrap_or_else(|| "5 分钟".into());
                    format!("{window_str}内 +{mb:.0} MiB · 主要应用: {app}")
                } else {
                    format!("主要应用: {app}")
                }
            }
            "disk_storm" => format!(
                "持续 {dur}s · 主要来源: {}",
                inc.primary_app_name.as_deref().unwrap_or("系统 I/O")
            ),
            "thermal_throttle" => format!(
                "持续 {dur}s · 主要负载: {}",
                inc.primary_app_name.as_deref().unwrap_or("高负载任务")
            ),
            "wakeup_storm" => format!(
                "{} 频繁唤醒 CPU",
                inc.primary_app_name.as_deref().unwrap_or("未知应用")
            ),
            _ => inc.summary.clone(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum TopSort {
    Cpu,
    Memory,
    Wakeups,
}

#[derive(Debug, PartialEq)]
enum CliAction {
    Help,
    Status,
    Why { hours: i64 },
    Top { by: TopSort, limit: usize },
    Leaks { hours: i64, limit: usize },
    Dev,
    Energy { days: usize, tariff: f64 },
}

#[derive(Debug, PartialEq)]
struct ParsedCli {
    action: CliAction,
    json: bool,
    lang: Lang,
}

fn take_opt_value<'a>(
    args: &'a [String],
    idx: &mut usize,
    inline: Option<&'a str>,
    flag: &str,
) -> std::result::Result<&'a str, String> {
    if let Some(val) = inline {
        if val.is_empty() {
            return Err(format!("missing value for {flag}"));
        }
        return Ok(val);
    }
    let Some(next) = args.get(*idx + 1) else {
        return Err(format!("missing value for {flag}"));
    };
    if next.starts_with('-') {
        return Err(format!("missing value for {flag} (got '{next}')"));
    }
    *idx += 1;
    Ok(next.as_str())
}

fn parse_cli_args(args: &[String], default_lang: Lang) -> std::result::Result<ParsedCli, String> {
    let mut json = false;
    let mut lang = default_lang;
    let mut help = false;
    let mut command: Option<String> = None;
    let mut hours: Option<i64> = None;
    let mut limit: Option<i64> = None;
    let mut by: Option<TopSort> = None;
    let mut days: Option<usize> = None;
    let mut tariff: Option<f64> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let (flag, inline_val) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with('-') => (k, Some(v)),
            _ => (arg, None),
        };

        match flag {
            "-h" | "--help" => {
                help = true;
            }
            "--json" => {
                if inline_val.is_some() {
                    return Err("--json does not take a value".into());
                }
                json = true;
            }
            "--lang" => {
                let val = take_opt_value(args, &mut i, inline_val, "--lang")?;
                lang = Lang::from_str(val)
                    .ok_or_else(|| format!("invalid --lang '{val}' (expected en or zh)"))?;
            }
            "--hours" => {
                let val = take_opt_value(args, &mut i, inline_val, "--hours")?;
                let parsed = val
                    .parse::<i64>()
                    .map_err(|_| format!("invalid --hours '{val}' (expected positive integer)"))?;
                if parsed < 1 {
                    return Err(format!("invalid --hours '{val}' (must be >= 1)"));
                }
                hours = Some(parsed.clamp(1, MAX_HOURS));
            }
            "--limit" => {
                let val = take_opt_value(args, &mut i, inline_val, "--limit")?;
                let parsed = val
                    .parse::<i64>()
                    .map_err(|_| format!("invalid --limit '{val}' (expected positive integer)"))?;
                if parsed < 1 {
                    return Err(format!("invalid --limit '{val}' (must be >= 1)"));
                }
                limit = Some(parsed);
            }
            "--by" => {
                let val = take_opt_value(args, &mut i, inline_val, "--by")?;
                by = Some(match val.to_ascii_lowercase().as_str() {
                    "cpu" => TopSort::Cpu,
                    "mem" | "memory" => TopSort::Memory,
                    "wakeups" | "energy" => TopSort::Wakeups,
                    _ => {
                        return Err(format!(
                            "invalid --by '{val}' (expected cpu, mem, or wakeups)"
                        ));
                    }
                });
            }
            "--days" => {
                let val = take_opt_value(args, &mut i, inline_val, "--days")?;
                let parsed = val
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --days '{val}' (expected positive integer)"))?;
                if parsed < 1 {
                    return Err(format!("invalid --days '{val}' (must be >= 1)"));
                }
                days = Some(parsed.clamp(1, 3650));
            }
            "--tariff" => {
                let val = take_opt_value(args, &mut i, inline_val, "--tariff")?;
                let parsed = val
                    .parse::<f64>()
                    .map_err(|_| format!("invalid --tariff '{val}' (expected number)"))?;
                if !parsed.is_finite() || parsed < 0.0 {
                    return Err(format!("invalid --tariff '{val}' (must be >= 0)"));
                }
                tariff = Some(parsed);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown flag: {other}"));
            }
            positional => {
                if command.is_none() {
                    command = Some(positional.to_string());
                } else {
                    return Err(format!("unexpected positional argument: {positional}"));
                }
            }
        }
        i += 1;
    }

    if help || command.as_deref() == Some("help") {
        return Ok(ParsedCli {
            action: CliAction::Help,
            json,
            lang,
        });
    }

    let cmd = command.as_deref().unwrap_or("status");
    let action = match cmd {
        "status" => {
            if hours.is_some() || limit.is_some() || by.is_some() {
                return Err("status does not accept --hours, --limit, or --by".into());
            }
            CliAction::Status
        }
        "why" => {
            if limit.is_some() || by.is_some() {
                return Err("why does not accept --limit or --by".into());
            }
            CliAction::Why {
                hours: hours.unwrap_or(24).clamp(1, MAX_HOURS),
            }
        }
        "top" => {
            if hours.is_some() {
                return Err("top does not accept --hours".into());
            }
            CliAction::Top {
                by: by.unwrap_or(TopSort::Cpu),
                limit: limit.unwrap_or(15).clamp(1, 100) as usize,
            }
        }
        "leaks" => {
            if by.is_some() {
                return Err("leaks does not accept --by".into());
            }
            CliAction::Leaks {
                hours: hours.unwrap_or(6).clamp(1, MAX_HOURS),
                limit: limit.unwrap_or(15).clamp(1, 50) as usize,
            }
        }
        "dev" => {
            if hours.is_some() || limit.is_some() || by.is_some() {
                return Err("dev does not accept --hours, --limit, or --by".into());
            }
            CliAction::Dev
        }
        "energy" => {
            if hours.is_some() || limit.is_some() || by.is_some() {
                return Err("energy accepts --days and --tariff".into());
            }
            CliAction::Energy {
                days: days.unwrap_or(30),
                tariff: tariff.unwrap_or(0.55),
            }
        }
        other => return Err(format!("unknown command: {other}")),
    };

    Ok(ParsedCli { action, json, lang })
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ipc_call(req: &IpcRequest, lang: Lang) -> Result<IpcResponse> {
    let sock = paths::socket_path();
    let mut stream = ipc::connect_socket(&sock).with_context(|| match lang {
        Lang::En => format!(
            "Failed to connect to background daemon ({}); start oskod first",
            sock.display()
        ),
        Lang::Zh => format!(
            "无法连接到后台采集服务 ({})，请先启动 oskod",
            sock.display()
        ),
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

fn fetch_live(lang: Lang) -> Result<LiveSnapshot> {
    match ipc_call(&IpcRequest::Live, lang)? {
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
    let default_lang = Lang::from_env();
    let parsed = match parse_cli_args(&args, default_lang) {
        Ok(p) => p,
        Err(msg) => {
            eprintln!("error: {msg}");
            print_help(default_lang);
            std::process::exit(2);
        }
    };

    match parsed.action {
        CliAction::Status => cmd_status(parsed.json, parsed.lang),
        CliAction::Why { hours } => cmd_why(hours, parsed.json, parsed.lang),
        CliAction::Top { by, limit } => cmd_top(by, limit, parsed.json, parsed.lang),
        CliAction::Leaks { hours, limit } => cmd_leaks(hours, limit, parsed.json, parsed.lang),
        CliAction::Dev => cmd_dev(parsed.json, parsed.lang),
        CliAction::Energy { days, tariff } => cmd_energy(days, tariff, parsed.json, parsed.lang),
        CliAction::Help => {
            print_help(parsed.lang);
            Ok(())
        }
    }
}

fn print_help(lang: Lang) {
    match lang {
        Lang::En => println!(
            "Osko — Apple Silicon hardware vitals & historical load diagnostics\n\n\
             Usage:\n  \
               osko status [--json] [--lang en|zh]                 Daemon health & live hardware vitals\n  \
               osko why [--hours 24] [--json] [--lang en|zh]       Recent incidents, top apps & memory growth\n  \
               osko top [--by cpu|mem|wakeups] [--limit 15] [--json]\n  \
               osko leaks [--hours 6] [--limit 15] [--json]        Rank sustained net memory growth\n  \
               osko dev [--json] [--lang en|zh]                    Active local dev services & listening ports\n  \
               osko energy [--days 30] [--tariff 0.55] [--json]    Permanent daily/monthly energy & cost ledger"
        ),
        Lang::Zh => println!(
            "Osko — macOS 系统硬件与历史负载诊断\n\n\
             用法:\n  \
               osko status [--json] [--lang en|zh]                 查看后台服务与当前硬件、负载概况\n  \
               osko why [--hours 24] [--json] [--lang en|zh]       查看近期异常、主要进程与内存增长\n  \
               osko top [--by cpu|mem|wakeups] [--limit 15] [--json]\n  \
               osko leaks [--hours 6] [--limit 15] [--json]        查看内存净增长排行\n  \
               osko dev [--json] [--lang en|zh]                    查看活跃本地服务与监听端口\n  \
               osko energy [--days 30] [--tariff 0.55] [--json]    查看永久累计日/月耗电与电费账单"
        ),
    }
}

fn cmd_status(json_mode: bool, lang: Lang) -> Result<()> {
    let snap = fetch_live(lang)?;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }
    let hw = &snap.hardware;
    let h = &snap.host;
    let d = &snap.daemon;
    let cpu_desc_en = if hw.cpu_cores_efficiency > 0 {
        format!(
            "{}-core CPU {}E+{}P",
            hw.cpu_cores_total, hw.cpu_cores_efficiency, hw.cpu_cores_performance
        )
    } else {
        format!("{}-thread CPU", hw.cpu_cores_total)
    };
    let cpu_desc_zh = if hw.cpu_cores_efficiency > 0 {
        format!(
            "{}核 CPU {}E+{}P",
            hw.cpu_cores_total, hw.cpu_cores_efficiency, hw.cpu_cores_performance
        )
    } else {
        format!("{}线程 CPU", hw.cpu_cores_total)
    };
    let gpu_hdr_en = if hw.gpu_cores > 0 {
        format!("{}-core GPU", hw.gpu_cores)
    } else if let Some(ref gname) = hw.gpu_name {
        gname.clone()
    } else {
        "Integrated GPU".into()
    };
    let gpu_hdr_zh = if hw.gpu_cores > 0 {
        format!("{}核 GPU", hw.gpu_cores)
    } else if let Some(ref gname) = hw.gpu_name {
        gname.clone()
    } else {
        "集成显卡".into()
    };

    match lang {
        Lang::En => {
            println!(
                "{} ({} · {} · {} · {} · {})",
                hw.chip_name,
                hw.model_id,
                cpu_desc_en,
                gpu_hdr_en,
                fmt_bytes(hw.mem_physical_bytes),
                hw.os_version
            );
            println!(
                "oskod v{} (PID {}, uptime {}, self CPU {:.1}%, mem {})",
                d.version,
                d.pid,
                fmt_duration(d.uptime_secs),
                d.self_cpu_pct,
                fmt_bytes(d.self_mem_bytes)
            );
            println!(
                "Database: {} ({}) · hot {} / min {} / hour {} / incidents {}",
                d.db_path,
                fmt_bytes(d.db_size_bytes),
                d.hot_rows,
                d.minute_rows,
                d.hour_rows,
                d.incident_count
            );
        }
        Lang::Zh => {
            println!(
                "{} ({} · {} · {} · {} · {})",
                hw.chip_name,
                hw.model_id,
                cpu_desc_zh,
                gpu_hdr_zh,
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
        }
    }
    println!("──────────────────────────────────────────────────────────────────────");

    let cpu_temp = h
        .cpu_temp_c
        .map(|t| format!("{t:.1}°C"))
        .unwrap_or_else(|| "—".into());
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
            .map(|f| format!("{} {:.0} RPM", lang.fan_name(&f.name), f.rpm))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let power_str = match (h.power_watts, h.cpu_power_watts, h.gpu_power_watts) {
        (Some(total), Some(cpu_w), Some(gpu_w)) => {
            format!("{total:.1} W [CPU {cpu_w:.1}W + GPU {gpu_w:.1}W]")
        }
        (Some(total), Some(cpu_w), None) => format!("{total:.1} W [CPU {cpu_w:.1}W]"),
        (Some(total), None, Some(gpu_w)) => format!("{total:.1} W [GPU {gpu_w:.1}W]"),
        (Some(total), None, None) => format!("{total:.1} W"),
        (None, _, _) => "—".into(),
    };
    let energy_suffix_en = h
        .cpu_energy_wh
        .map(|wh| format!("  CPU Since Boot: {wh:.1} Wh ({:.3} kWh)", wh / 1000.0))
        .unwrap_or_default();
    let energy_suffix_zh = h
        .cpu_energy_wh
        .map(|wh| format!("  开机 CPU 累计: {wh:.1} Wh ({:.3} 度)", wh / 1000.0))
        .unwrap_or_default();
    let gpu_label = hw
        .gpu_name
        .as_deref()
        .map(|n| format!("{n} · "))
        .unwrap_or_default();
    let ssd_temp = h
        .ssd_temp_c
        .map(|t| format!("{t:.1}°C"))
        .unwrap_or_else(|| "—".into());

    match lang {
        Lang::En => {
            println!(
                "CPU:    {:5.1}% (User {:.1}% · Sys {:.1}%)  Load {:.2} / {:.2} / {:.2}  Temp {cpu_temp}",
                h.cpu_total, h.cpu_user, h.cpu_system, h.load_1m, h.load_5m, h.load_15m
            );
            println!(
                "Memory: {} / {} (App {} · Wired {} · Comp {})  Swap {}",
                fmt_bytes(h.mem_used),
                fmt_bytes(h.mem_physical),
                fmt_bytes(h.mem_app),
                fmt_bytes(h.mem_wired),
                fmt_bytes(h.mem_compressed),
                fmt_bytes(h.swap_used)
            );
            println!("GPU:    {gpu_label}{gpu_str} (Temp {gpu_temp})  Fans: {fans_str}");
            let adapter_str = if h.external_power == Some(false) {
                "Battery".into()
            } else if let Some(w) = hw.adapter_watts {
                format!("{w}W Adapter")
            } else if h.battery_pct.is_none() {
                "AC Power".into()
            } else {
                "Battery".into()
            };
            let batt_str = h
                .battery_pct
                .map(|b| {
                    format!(
                        "{b:.0}% (Health {:.1}% · {} cycles)",
                        h.battery_health_pct.unwrap_or(0.0),
                        h.battery_cycles.unwrap_or(0)
                    )
                })
                .unwrap_or_else(|| "—".into());
            println!("Power:  {power_str} ({adapter_str})  Battery: {batt_str}{energy_suffix_en}");
            println!(
                "Disk:   {} / {} ({} free · SSD {ssd_temp})  Live R {} W {}",
                fmt_bytes(h.disk_used_bytes),
                fmt_bytes(h.disk_total_bytes),
                fmt_bytes(h.disk_avail_bytes),
                fmt_rate(h.disk_read_bps),
                fmt_rate(h.disk_write_bps)
            );
            println!(
                "Net:    {} ({})  Live ↓{} ↑{}  Since Boot ↓{} ↑{}",
                h.net_interface.as_deref().unwrap_or("—"),
                h.net_ipv4.as_deref().unwrap_or("—"),
                fmt_rate(h.net_in_bps),
                fmt_rate(h.net_out_bps),
                fmt_bytes(h.net_in_total_bytes),
                fmt_bytes(h.net_out_total_bytes)
            );
            println!(
                "Procs:  {} tracked ({} native · {} ps fallback · {:.1} ms)",
                snap.coverage.total_processes,
                snap.coverage.native_count,
                snap.coverage.ps_fallback_count,
                snap.coverage.sample_ms
            );
        }
        Lang::Zh => {
            println!(
                "CPU:   {:5.1}% (用户 {:.1}% · 系统 {:.1}%)  Load {:.2} / {:.2} / {:.2}  温度 {cpu_temp}",
                h.cpu_total, h.cpu_user, h.cpu_system, h.load_1m, h.load_5m, h.load_15m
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
            println!("GPU:   {gpu_label}{gpu_str} (温度 {gpu_temp})  风扇: {fans_str}");
            let adapter_str = if h.external_power == Some(false) {
                "电池".into()
            } else if let Some(w) = hw.adapter_watts {
                format!("{w}W 适配器")
            } else if h.battery_pct.is_none() {
                "外接电源".into()
            } else {
                "电池".into()
            };
            let batt_str = h
                .battery_pct
                .map(|b| {
                    format!(
                        "{b:.0}% (健康 {:.1}% · {} 次循环)",
                        h.battery_health_pct.unwrap_or(0.0),
                        h.battery_cycles.unwrap_or(0)
                    )
                })
                .unwrap_or_else(|| "—".into());
            println!("电源:  {power_str} ({adapter_str})  电池: {batt_str}{energy_suffix_zh}");
            println!(
                "硬盘:  {} / {} (剩余 {} · SSD {ssd_temp})  实时 ↓{} ↑{}",
                fmt_bytes(h.disk_used_bytes),
                fmt_bytes(h.disk_total_bytes),
                fmt_bytes(h.disk_avail_bytes),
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
        }
    }
    Ok(())
}

fn cmd_why(hours: i64, json_mode: bool, lang: Lang) -> Result<()> {
    let now = now_unix_ts();
    let from = now.saturating_sub(hours.saturating_mul(3600));
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    let incidents = db.query_recent_incidents(from, 15)?;
    let growth = db.query_memory_growth(now - 3600, now, 5)?;
    let live = fetch_live(lang).ok();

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

    match lang {
        Lang::En => println!("=== Diagnostics (Last {hours}h) ==="),
        Lang::Zh => println!("=== 近 {hours} 小时诊断结论 ==="),
    }
    if incidents.is_empty() {
        println!(
            "{}",
            lang.t(
                "• No sustained CPU spikes, memory pressure, or thermal anomalies detected.",
                "• 近期未检测到持续性 CPU 飙升、内存压力或温控异常。"
            )
        );
    } else {
        match lang {
            Lang::En => println!("• Detected {} incident(s):", incidents.len()),
            Lang::Zh => println!("• 检测到 {} 条异常事件：", incidents.len()),
        }
        for inc in &incidents {
            let ago = fmt_duration((now - inc.end_ts).max(0) as u64);
            let title = lang.incident_title(inc);
            let summary = lang.incident_summary(inc);
            match lang {
                Lang::En => println!(
                    "  [{:<8}] {:<24} {} ({} ago)",
                    inc.severity.to_uppercase(),
                    title,
                    summary,
                    ago
                ),
                Lang::Zh => println!(
                    "  [{:<8}] {:<24} {} (约 {} 前)",
                    inc.severity.to_uppercase(),
                    title,
                    summary,
                    ago
                ),
            }
        }
    }

    if let Some(snap) = live {
        println!(
            "\n{}",
            lang.t(
                "=== Top 5 Live Consumers (30s Avg) ===",
                "=== 当前 30s 平均高占用 Top 5 ==="
            )
        );
        for g in snap.groups.iter().take(5) {
            match lang {
                Lang::En => println!(
                    "  {:<24} CPU {:6.1}%  Mem {:>10}  Wakeups {:6.0}/s",
                    g.name,
                    g.cpu_30s,
                    fmt_bytes(g.mem_bytes),
                    g.wakeups_per_sec
                ),
                Lang::Zh => println!(
                    "  {:<24} CPU {:6.1}%  内存 {:>10}  唤醒 {:6.0}/s",
                    g.name,
                    g.cpu_30s,
                    fmt_bytes(g.mem_bytes),
                    g.wakeups_per_sec
                ),
            }
        }
    }

    let growing: Vec<_> = growth
        .iter()
        .filter(|g| g.delta_bytes > 50 * 1_048_576)
        .collect();
    if !growing.is_empty() {
        println!(
            "\n{}",
            lang.t(
                "=== Notable 1h Memory Growth (>50 MiB) ===",
                "=== 近 1 小时内存净增长明显 (>50 MiB) ==="
            )
        );
        for g in growing {
            match lang {
                Lang::En => println!(
                    "  {:<24} {} -> {} ({}, {:.0}% monotonic)",
                    g.name,
                    fmt_bytes(g.start_bytes),
                    fmt_bytes(g.end_bytes),
                    fmt_delta_bytes(g.delta_bytes),
                    g.growth_ratio * 100.0
                ),
                Lang::Zh => println!(
                    "  {:<24} {} -> {} ({}, 单调率 {:.0}%)",
                    g.name,
                    fmt_bytes(g.start_bytes),
                    fmt_bytes(g.end_bytes),
                    fmt_delta_bytes(g.delta_bytes),
                    g.growth_ratio * 100.0
                ),
            }
        }
    }
    Ok(())
}

fn cmd_top(by: TopSort, limit: usize, json_mode: bool, lang: Lang) -> Result<()> {
    let mut snap = fetch_live(lang)?;
    match by {
        TopSort::Memory => snap.groups.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes)),
        TopSort::Wakeups => snap
            .groups
            .sort_by(|a, b| b.wakeups_per_sec.total_cmp(&a.wakeups_per_sec)),
        TopSort::Cpu => snap
            .groups
            .sort_by(|a, b| b.cpu_30s.total_cmp(&a.cpu_30s)),
    }
    snap.groups.truncate(limit);

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&snap.groups)?);
        return Ok(());
    }

    println!(
        "{:<26} {:>9} {:>11} {:>10} {:>6}  {}",
        lang.t("App", "应用"),
        "CPU(30s)",
        lang.t("Memory", "内存"),
        lang.t("Wake/s", "唤醒/s"),
        lang.t("Procs", "进程"),
        lang.t("Ports", "端口")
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

fn cmd_leaks(hours: i64, limit: usize, json_mode: bool, lang: Lang) -> Result<()> {
    let now = now_unix_ts();
    let from = now.saturating_sub(hours.saturating_mul(3600));
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    let rows = db.query_memory_growth(from, now, limit)?;

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }

    if rows.is_empty() {
        match lang {
            Lang::En => println!(
                "Not enough samples over the last {hours}h yet; wait a few minutes for oskod to accumulate history."
            ),
            Lang::Zh => println!(
                "暂无足够的近 {hours} 小时历史样本，请等待后台采集累计几分钟后再查看。"
            ),
        }
        return Ok(());
    }

    println!(
        "{:<26} {:>11} {:>11} {:>12} {:>10}",
        lang.t("App", "应用"),
        lang.t("Start", "起始内存"),
        lang.t("Current", "当前内存"),
        lang.t("Net Delta", "净变化"),
        lang.t("Monotonic", "单调率")
    );
    println!("{}", "─".repeat(76));
    for r in &rows {
        println!(
            "{:<26} {:>11} {:>11} {:>12} {:>9.0}%",
            truncate_str(&r.name, 26),
            fmt_bytes(r.start_bytes),
            fmt_bytes(r.end_bytes),
            fmt_delta_bytes(r.delta_bytes),
            r.growth_ratio * 100.0
        );
    }
    Ok(())
}

fn cmd_dev(json_mode: bool, lang: Lang) -> Result<()> {
    let snap = fetch_live(lang)?;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&snap.dev_services)?);
        return Ok(());
    }

    if snap.dev_services.is_empty() {
        println!(
            "{}",
            lang.t(
                "No active local dev services or listening ports detected.",
                "当前未检测到活跃的本地开发服务或监听端口。"
            )
        );
        return Ok(());
    }

    println!(
        "{:<8} {:<16} {:<8} {:>10} {:>14}  {}",
        "PID",
        lang.t("Process", "进程"),
        lang.t("Type", "类型"),
        lang.t("Memory", "内存"),
        lang.t("Ports", "监听端口"),
        lang.t("Working Directory", "工作目录")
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

/// Estimates wall-plug energy (kWh) from measured core (CPU+GPU) Wh and active duration:
/// assumes ~30W board/RAM/SSD/fan overhead and ~87% PSU efficiency.
fn est_wall_kwh(core_wh: f64, active_secs: u64) -> f64 {
    let board_wh = 30.0 * (active_secs as f64 / 3600.0);
    ((core_wh + board_wh) / 0.87) / 1000.0
}

fn cmd_energy(days: usize, tariff: f64, json_mode: bool, lang: Lang) -> Result<()> {
    let now = now_unix_ts();
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    let ledger = db.query_energy_ledger(days, now)?;

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&ledger)?);
        return Ok(());
    }

    let today_wall = est_wall_kwh(ledger.today_wh, ledger.today_active_secs);
    let month_wall = est_wall_kwh(ledger.month_wh, ledger.month_active_secs);
    let year_wall = est_wall_kwh(ledger.year_wh, ledger.year_active_secs);
    let total_wall = est_wall_kwh(ledger.all_time_wh, ledger.all_time_active_secs);

    match lang {
        Lang::En => {
            println!("Permanent Energy Ledger (never expires · tariff ¥{tariff:.2}/kWh)");
            println!("{}", "─".repeat(78));
            println!(
                "Today:    {:7.1} Wh core · est. wall {:.3} kWh (¥{:.2}) · active {}",
                ledger.today_wh,
                today_wall,
                today_wall * tariff,
                fmt_duration(ledger.today_active_secs)
            );
            println!(
                "Month:    {:7.1} Wh core · est. wall {:.3} kWh (¥{:.2}) · active {}",
                ledger.month_wh,
                month_wall,
                month_wall * tariff,
                fmt_duration(ledger.month_active_secs)
            );
            println!(
                "Year:     {:7.1} Wh core · est. wall {:.3} kWh (¥{:.2}) · active {}",
                ledger.year_wh,
                year_wall,
                year_wall * tariff,
                fmt_duration(ledger.year_active_secs)
            );
            println!(
                "All-Time: {:7.1} Wh core · est. wall {:.3} kWh (¥{:.2}) · peak {}",
                ledger.all_time_wh,
                total_wall,
                total_wall * tariff,
                ledger
                    .peak_power_watts
                    .map(|w| format!("{w:.1} W"))
                    .unwrap_or_else(|| "—".into())
            );
        }
        Lang::Zh => {
            println!("永久能耗与电费账单（永不过期 · 电价 ¥{tariff:.2}/度）");
            println!("{}", "─".repeat(78));
            println!(
                "今日累计: {:7.1} Wh 核心 · 估算墙插 {:.3} 度 (¥{:.2}) · 记录时长 {}",
                ledger.today_wh,
                today_wall,
                today_wall * tariff,
                fmt_duration(ledger.today_active_secs)
            );
            println!(
                "本月累计: {:7.1} Wh 核心 · 估算墙插 {:.3} 度 (¥{:.2}) · 记录时长 {}",
                ledger.month_wh,
                month_wall,
                month_wall * tariff,
                fmt_duration(ledger.month_active_secs)
            );
            println!(
                "今年累计: {:7.1} Wh 核心 · 估算墙插 {:.3} 度 (¥{:.2}) · 记录时长 {}",
                ledger.year_wh,
                year_wall,
                year_wall * tariff,
                fmt_duration(ledger.year_active_secs)
            );
            println!(
                "历史总计: {:7.1} Wh 核心 · 估算墙插 {:.3} 度 (¥{:.2}) · 历史峰值 {}",
                ledger.all_time_wh,
                total_wall,
                total_wall * tariff,
                ledger
                    .peak_power_watts
                    .map(|w| format!("{w:.1} W"))
                    .unwrap_or_else(|| "—".into())
            );
        }
    }

    if !ledger.daily.is_empty() {
        println!();
        println!(
            "{:<12} {:>10} {:>10} {:>10} {:>9} {:>10}",
            lang.t("Date", "日期"),
            lang.t("Active", "时长"),
            lang.t("Core Wh", "核心Wh"),
            lang.t("Wall kWh", "墙插度"),
            lang.t("Cost", "估算电费"),
            lang.t("Peak W", "峰值瓦数")
        );
        println!("{}", "─".repeat(68));
        for d in ledger.daily.iter().rev() {
            let wall = est_wall_kwh(d.energy_wh, d.active_secs);
            let peak = d
                .power_peak_w
                .map(|w| format!("{w:.1} W"))
                .unwrap_or_else(|| "—".into());
            println!(
                "{:<12} {:>10} {:>10.1} {:>10.3} {:>8.2}¥ {:>10}",
                d.day,
                fmt_duration(d.active_secs),
                d.energy_wh,
                wall,
                wall * tariff,
                peak
            );
        }
    }

    Ok(())
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn cli_parser_supports_help_leading_flags_and_rejects_invalid() {
        let h = parse_cli_args(&s(&["--help"]), Lang::En).unwrap();
        assert_eq!(h.action, CliAction::Help);

        let h2 = parse_cli_args(&s(&["top", "-h"]), Lang::En).unwrap();
        assert_eq!(h2.action, CliAction::Help);

        let leading = parse_cli_args(&s(&["--json", "--lang=zh", "top", "--by=mem", "--limit", "20"]), Lang::En).unwrap();
        assert!(leading.json);
        assert_eq!(leading.lang, Lang::Zh);
        assert_eq!(leading.action, CliAction::Top { by: TopSort::Memory, limit: 20 });

        let huge = parse_cli_args(&s(&["why", "--hours", "999999999"]), Lang::En).unwrap();
        assert_eq!(huge.action, CliAction::Why { hours: MAX_HOURS });

        assert!(parse_cli_args(&s(&["top", "--by", "--json"]), Lang::En).is_err());
        assert!(parse_cli_args(&s(&["top", "--by", "bogus"]), Lang::En).is_err());
        assert!(parse_cli_args(&s(&["status", "--unknown"]), Lang::En).is_err());
    }

    #[test]
    fn truncate_str_preserves_exact_width_and_handles_edge_cases() {
        assert_eq!(truncate_str("Exact16CharNames", 16), "Exact16CharNames");
        assert_eq!(truncate_str("Exact16CharNames!", 16), "Exact16CharName…");
        assert_eq!(truncate_str("A", 1), "A");
        assert_eq!(truncate_str("AB", 1), "…");
        assert_eq!(truncate_str("ABC", 0), "");
    }
}
