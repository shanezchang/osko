use anyhow::{Context, Result, bail};
use osko_core::db::TelemetryDb;
use osko_core::ipc;
use osko_core::models::{
    AppGroup, HostTelemetry, IncidentRecord, IpcRequest, IpcResponse, LiveSnapshot,
};
use osko_core::paths;
use report::ReportPeriod;
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod diagnostics;
mod history;
mod mcp;
mod report;

const MAX_HOURS: i64 = 24 * 365;
const VERSION: &str = env!("CARGO_PKG_VERSION");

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

    fn app_cpu(self) -> &'static str {
        self.t("App CPU: 100% = one core", "应用 CPU：单核 100%")
    }

    fn incident_title(self, kind: &str, scope: Option<&str>, peak: f64, title: &str) -> String {
        if !peak.is_finite() {
            return title.into();
        }
        match kind {
            "cpu_spike" => {
                let label = match scope {
                    Some("host") => self.t("Host CPU", "整机 CPU"),
                    Some("app") => self.app_cpu(),
                    _ => self.t("CPU (unknown scope)", "CPU（口径未知）"),
                };
                format!("{label} · {} {peak:.0}%", self.t("peak", "峰值"))
            }
            "memory_pressure" => format!(
                "{} {peak:.0}%",
                self.t("Memory pressure · used", "内存压力 · 已用")
            ),
            "swap_surge" if cfg!(windows) && scope.is_none() => format!(
                "{} {peak:.1} GiB", self.t("Legacy commit over RAM", "旧版超出 RAM 的提交量")
            ),
            "swap_surge" => {
                let name = if cfg!(windows) {
                    self.t("Pagefile", "分页文件")
                } else {
                    "Swap"
                };
                format!("{name} {} {peak:.1} GiB", self.t("surge to", "激增至"))
            }
            "disk_storm" if cfg!(windows) && scope.is_none() => format!(
                "{} {peak:.0} MiB/s", self.t("Legacy logical I/O", "旧版进程逻辑 I/O")
            ),
            "disk_storm" => format!(
                "{} {peak:.0} MiB/s",
                self.t("Physical disk I/O", "物理磁盘 I/O")
            ),
            "thermal_throttle" => self.t("Thermal pressure", "温度压力升高").into(),
            "wakeup_storm" => format!("{} {peak:.0}/s", self.t("High wakeups", "高频唤醒")),
            "bookmark" => self.t("Bookmark", "手动标记").into(),
            _ => title.into(),
        }
    }

    fn incident_summary(self, inc: &IncidentRecord, details: &serde_json::Value) -> String {
        let dur = fmt_duration(inc.end_ts.saturating_sub(inc.start_ts).max(0) as u64);
        match inc.kind.as_str() {
            "cpu_spike" | "memory_pressure" => {
                let cpu = inc.kind == "cpu_spike";
                let key = if cpu { "top" } else { "top_gb" };
                let top = details[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(2)
                    .filter_map(|pair| {
                        let name = pair[0].as_str()?;
                        let val = pair[1].as_f64()?;
                        Some(if cpu {
                            format!("{name} {val:.0}%")
                        } else {
                            format!("{name} {val:.1} GiB")
                        })
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                if top.is_empty() {
                    return dur;
                }
                let label = if cpu {
                    self.app_cpu()
                } else {
                    self.t("Concurrent usage", "同期占用")
                };
                format!("{dur} · {label} · {top}")
            }
            "swap_surge" => match details["delta_mb"].as_f64() {
                Some(mb) => format!("{dur} · +{mb:.0} MiB"),
                None => dur,
            },
            "disk_storm" => dur,
            "thermal_throttle" | "wakeup_storm" => match inc.primary_app_name.as_deref() {
                Some(app) => format!("{dur} · {app}"),
                None => dur,
            },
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
    Version,
    Status,
    Doctor,
    Mcp,
    Diagnose { from: i64, to: i64 },
    Why {
        hours: i64,
    },
    Replay {
        ts: i64,
        brief: bool,
    },
    Mark {
        note: String,
    },
    Incidents {
        hours: i64,
    },
    App {
        name: Option<String>,
        days: usize,
    },
    Report {
        period: ReportPeriod,
    },
    Top {
        by: TopSort,
        limit: usize,
    },
    Leaks {
        hours: i64,
        limit: usize,
    },
    Dev,
    Energy {
        days: usize,
        tariff: f64,
        breakdown: bool,
    },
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
    let mut version = false;
    let mut command: Option<&str> = None;
    let mut name = None;
    let mut at = None;
    let mut from = None;
    let mut to = None;
    let mut brief = false;
    let mut note = None;
    let mut calendar = None;
    let mut breakdown = false;
    let mut options = Vec::new();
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

        if flag.starts_with("--") && !matches!(flag, "--help" | "--version" | "--json" | "--lang") {
            if options.contains(&flag) {
                return Err(format!("duplicate option: {flag}"));
            }
            options.push(flag);
        }
        if inline_val.is_some()
            && matches!(
                flag,
                "-h" | "--help" | "-V" | "--version" | "--json" | "--breakdown" | "--brief"
            )
        {
            return Err(format!("{flag} does not take a value"));
        }
        match flag {
            "-h" | "--help" => help = true,
            "-V" | "--version" => version = true,
            "--json" => json = true,
            "--breakdown" => breakdown = true,
            "--brief" => brief = true,
            "--at" | "--from" | "--to" => {
                let val = take_opt_value(args, &mut i, inline_val, flag)?;
                let ts = diagnostics::timestamp(val).map_err(|e| format!("invalid {flag}: {e}"))?;
                match flag {
                    "--at" => at = Some(ts),
                    "--from" => from = Some(ts),
                    _ => to = Some(ts),
                }
            }
            "--note" => {
                let val = take_opt_value(args, &mut i, inline_val, flag)?.trim();
                if val.is_empty() || val.chars().count() > 200 {
                    return Err("--note must contain 1 to 200 characters".into());
                }
                note = Some(val.to_string());
            }
            "--month" | "--year" => {
                let val = take_opt_value(args, &mut i, inline_val, flag)?;
                if calendar.is_some() {
                    return Err("--month and --year are mutually exclusive".into());
                }
                calendar = Some(ReportPeriod::calendar(flag, val)?);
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
            positional if command.is_none() => command = Some(positional),
            positional
                if command == Some("app") && name.is_none() && !positional.trim().is_empty() =>
            {
                name = Some(positional.trim().to_string());
            }
            other => return Err(format!("unexpected positional argument: {other}")),
        }
        i += 1;
    }

    if help || command == Some("help") {
        return Ok(ParsedCli {
            action: CliAction::Help,
            json,
            lang,
        });
    }
    if version {
        if command.is_some() || !options.is_empty() {
            return Err("--version cannot be combined with a command or its options".into());
        }
        return Ok(ParsedCli {
            action: CliAction::Version,
            json,
            lang,
        });
    }

    let cmd = command.unwrap_or("status");
    // Validate after parsing so command flags can come before the command, too.
    let allowed: &[&str] = match cmd {
        "status" | "dev" | "doctor" | "mcp" => &[],
        "diagnose" => &["--from", "--to"],
        "why" => &["--hours", "--at", "--brief"],
        "mark" => &["--note"],
        "incidents" => &["--hours"],
        "app" => &["--days"],
        "report" => &["--days", "--month", "--year"],
        "top" => &["--by", "--limit"],
        "leaks" => &["--hours", "--limit"],
        "energy" => &["--days", "--tariff", "--breakdown"],
        other => return Err(format!("unknown command: {other}")),
    };
    if let Some(flag) = options.iter().find(|flag| !allowed.contains(flag)) {
        return Err(format!("{cmd} does not accept {flag}"));
    }
    if hours.is_some() && at.is_some() {
        return Err("--hours and --at are mutually exclusive".into());
    }
    if days.is_some() && calendar.is_some() {
        return Err("--days cannot be combined with --month or --year".into());
    }
    let action = match cmd {
        "status" => CliAction::Status,
        "doctor" => CliAction::Doctor,
        "mcp" => {
            if json || args.iter().any(|v| v == "--lang" || v.starts_with("--lang=")) {
                return Err("mcp takes no flags; stdin and stdout are JSON-RPC only".into());
            }
            CliAction::Mcp
        }
        "diagnose" => {
            let (Some(from), Some(to)) = (from, to) else {
                return Err("diagnose requires --from and --to".into());
            };
            diagnostics::validate_range(from, to).map_err(|e| e.to_string())?;
            CliAction::Diagnose { from, to }
        }
        "why" => match at {
            Some(ts) => CliAction::Replay { ts, brief },
            None if brief => return Err("--brief requires --at".into()),
            None => CliAction::Why {
                hours: hours.unwrap_or(24),
            },
        },
        "mark" => CliAction::Mark {
            note: note.unwrap_or_default(),
        },
        "incidents" => CliAction::Incidents {
            hours: hours.unwrap_or(24),
        },
        "app" => CliAction::App {
            name,
            days: days.unwrap_or(7),
        },
        "report" => CliAction::Report {
            period: calendar.unwrap_or(ReportPeriod::Days(days.unwrap_or(7))),
        },
        "top" => CliAction::Top {
            by: by.unwrap_or(TopSort::Cpu),
            limit: limit.unwrap_or(15).min(100) as usize,
        },
        "leaks" => CliAction::Leaks {
            hours: hours.unwrap_or(6),
            limit: limit.unwrap_or(15).min(50) as usize,
        },
        "dev" => CliAction::Dev,
        "energy" => CliAction::Energy {
            days: days.unwrap_or(30),
            tariff: tariff.unwrap_or(0.55),
            breakdown,
        },
        _ => unreachable!("command checked above"),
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
        format!("{:.1} MiB/s", bps / MIB)
    } else if bps >= KIB {
        format!("{:.0} KiB/s", bps / KIB)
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

    let ParsedCli { action, json, lang } = parsed;
    match action {
        CliAction::Status => cmd_status(json, lang),
        CliAction::Doctor => diagnostics::check(json, lang),
        CliAction::Diagnose { from, to } => diagnostics::diagnose(from, to, json, lang),
        CliAction::Mcp => mcp::serve(),
        CliAction::Why { hours } => cmd_why(hours, json, lang),
        CliAction::Replay { ts, brief } => history::replay(ts, brief, json, lang),
        CliAction::Mark { note } => history::mark(&note, json, lang),
        CliAction::Incidents { hours } => history::incidents(hours, json, lang),
        CliAction::App { name, days } => history::app(name.as_deref(), days, json, lang),
        CliAction::Report { period } => report::report(period, json, lang),
        CliAction::Top { by, limit } => cmd_top(by, limit, json, lang),
        CliAction::Leaks { hours, limit } => cmd_leaks(hours, limit, json, lang),
        CliAction::Dev => cmd_dev(json, lang),
        CliAction::Energy {
            days,
            tariff,
            breakdown,
        } => report::energy(days, tariff, breakdown, json, lang),
        CliAction::Version => {
            let os = std::env::consts::OS;
            let arch = std::env::consts::ARCH;
            if json {
                println!(
                    "{}",
                    serde_json::json!({"version": VERSION, "os": os, "arch": arch})
                );
            } else {
                let platform = match os {
                    "windows" => "Windows",
                    "macos" => "macOS",
                    other => other,
                };
                println!("osko {VERSION} ({platform} {arch})");
            }
            Ok(())
        }
        CliAction::Help => {
            print_help(lang);
            Ok(())
        }
    }
}

fn print_help(lang: Lang) {
    match lang {
        Lang::En => println!(
            "Osko {VERSION} — Windows & macOS hardware vitals and historical diagnostics\n\n\
             Usage: osko <command> [--json] [--lang en|zh]\n  \
               osko status                                 Daemon health and live hardware vitals\n  \
               osko doctor [--json]                        Passive recorder and history checks\n  \
               osko diagnose --from <time> --to <time>     [start, end), <=30 days, local time or Unix seconds; --json for agents\n  \
               osko mcp                                    Read-only MCP server over stdio; no network listener\n  \
               osko why [--hours 24]                       Recent incidents, top apps and memory growth\n  \
               osko why --at <YYYY-MM-DD[THH:MM[:SS]]|Unix>  Local time (default midnight) or Unix seconds\n  \
               osko why --at <time> --brief [--json]       Text brief; --json returns only osko.replay.v1\n    \
                 Up to 5 apps: [time-30s, time] for hot samples, entire containing minute/hour otherwise.\n    \
                 CPU: host = whole machine; app cpu_avg = 100% per core. JSON times are Unix seconds.\n  \
               osko mark [--note <text>]                   Save recent samples (up to 200 characters)\n  \
               osko incidents [--hours 24]                 Grouped incidents and bookmarks\n  \
               osko app [name] [--days 7]                  App and project profiles\n  \
               osko report [--days 7 | --month YYYY-MM | --year YYYY]  Local calendar report\n  \
               osko top [--by cpu|mem|wakeups] [--limit 15]\n  \
               osko leaks [--hours 6] [--limit 15]         Rank sustained net memory growth\n  \
               osko dev                                    Local services and listening ports\n  \
               osko energy [--days 30] [--tariff 0.55] [--breakdown]  Energy, idle/active and estimated cost\n  \
               osko --version | --help"
        ),
        Lang::Zh => println!(
            "Osko {VERSION} — Windows 与 macOS 硬件监测和历史负载诊断\n\n\
             用法: osko <命令> [--json] [--lang en|zh]\n  \
               osko status                                 查看后台服务与当前硬件、负载概况\n  \
               osko doctor [--json]                        被动检查采集器与历史库，不提高采样频率\n  \
               osko diagnose --from <时间> --to <时间>     整段诊断，左闭右开，最长30天；支持本地时间、Unix秒和 --json\n  \
               osko mcp                                    本地只读 MCP，通过标准输入输出通信，不监听网络\n  \
               osko why [--hours 24]                       查看近期异常、主要进程与内存增长\n  \
               osko why --at <YYYY-MM-DD[THH:MM[:SS]]|Unix>  按本地时间（默认零点）或 Unix 秒回放\n  \
               osko why --at <时间> --brief [--json]       默认文本摘要；加 --json 只输出 osko.replay.v1\n    \
                 最多 5 个应用：热层取目标时刻及此前 30 秒，分钟/小时层取包含该时刻的整桶。\n    \
                 CPU 按整机计，应用 cpu_avg 按单核 100% 计。JSON 时间戳均为 Unix 秒。\n  \
               osko mark [--note <备注>]                   保存最近现场（备注最多 200 字符）\n  \
               osko incidents [--hours 24]                 查看聚合异常与手动标记\n  \
               osko app [名称] [--days 7]                  查看应用与项目画像\n  \
               osko report [--days 7 | --month YYYY-MM | --year YYYY]  按本地日历出报告\n  \
               osko top [--by cpu|mem|wakeups] [--limit 15]\n  \
               osko leaks [--hours 6] [--limit 15]         查看内存净增长排行\n  \
               osko dev                                    查看活跃本地服务与监听端口\n  \
               osko energy [--days 30] [--tariff 0.55] [--breakdown]  查看能耗、空闲/活跃拆分与估算电费\n  \
               osko --version | --help"
        ),
    }
}

fn fmt_time(ts: i64) -> String {
    osko_core::format_local_time(ts).unwrap_or_else(|_| ts.to_string())
}

fn fmt_pct(pct: Option<f64>) -> String {
    pct.map_or_else(|| "—".into(), |p| format!("{p:.1}%"))
}

fn fmt_wakeups(g: &AppGroup) -> String {
    if g.processes.iter().any(|p| p.wakeups_per_sec.is_some()) {
        format!("{:.0}/s", g.wakeups_per_sec)
    } else {
        "—".into()
    }
}

fn fmt_io(read: Option<f64>, write: Option<f64>, lang: Lang) -> String {
    let unknown = lang.t("unknown", "未知");
    if read.is_none() && write.is_none() {
        return unknown.into();
    }
    format!(
        "{} {} {} {}",
        lang.t("R", "读"),
        read.map(fmt_rate).as_deref().unwrap_or(unknown),
        lang.t("W", "写"),
        write.map(fmt_rate).as_deref().unwrap_or(unknown)
    )
}

fn print_memory(h: &HostTelemetry, lang: Lang) {
    let used = fmt_bytes(h.mem_used);
    let physical = fmt_bytes(h.mem_physical);
    let memory = lang.t("Memory", "内存");
    if cfg!(windows) || h.commit_bytes.is_some() {
        let unknown = lang.t("unknown", "未知");
        let pagefile = if h.pagefile_available == Some(true) {
            format!("{} / {}", fmt_bytes(h.swap_used), fmt_bytes(h.swap_total))
        } else {
            unknown.into()
        };
        println!(
            "{memory}: {used} / {physical}  {}: {pagefile}  {}: {} / {}  {}: {}",
            lang.t("Pagefile", "分页文件"),
            lang.t("Commit", "提交量"),
            h.commit_bytes.map(fmt_bytes).as_deref().unwrap_or(unknown),
            h.commit_limit_bytes
                .map(fmt_bytes)
                .as_deref()
                .unwrap_or(unknown),
            lang.t("Pages in/s", "调入页/秒"),
            h.pages_in_per_sec
                .map(|p| format!("{p:.1}"))
                .as_deref()
                .unwrap_or(unknown)
        );
    } else {
        println!(
            "{memory}: {used} / {physical} (App {} · {} {} · {} {})  Swap {}",
            fmt_bytes(h.mem_app),
            lang.t("Wired", "联动"),
            fmt_bytes(h.mem_wired),
            lang.t("Compressed", "压缩"),
            fmt_bytes(h.mem_compressed),
            if h.pagefile_available == Some(true) {
                fmt_bytes(h.swap_used)
            } else {
                lang.t("unknown", "未知").into()
            }
        );
    }
}

fn print_storage(h: &HostTelemetry, ssd_temp: &str, lang: Lang) {
    let physical = h.physical_disk_available == Some(true);
    println!(
        "{}: {} / {} ({} {} · SSD {ssd_temp})  {}: {}",
        lang.t("Disk", "硬盘"),
        fmt_bytes(h.disk_used_bytes),
        fmt_bytes(h.disk_total_bytes),
        lang.t("free", "剩余"),
        fmt_bytes(h.disk_avail_bytes),
        lang.t("Physical I/O", "物理 I/O"),
        fmt_io(
            physical.then_some(h.disk_read_bps),
            physical.then_some(h.disk_write_bps),
            lang
        )
    );
    println!(
        "{}: {}  {}: {}",
        lang.t("Process logical I/O", "进程逻辑 I/O"),
        fmt_io(h.logical_read_bps, h.logical_write_bps, lang),
        lang.t("Since last input", "距上次输入"),
        h.idle_secs
            .map(fmt_duration)
            .as_deref()
            .unwrap_or(lang.t("unknown", "未知"))
    );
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
                "oskod v{} (PID {}, uptime {}, self CPU {:.1}% [100% = one core], mem {})",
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
                "oskod v{} (PID {}, 运行 {}, 自身 CPU {:.1}% [单核 100%], 内存 {})",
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

    let load = if cfg!(windows) {
        String::new()
    } else {
        format!(
            "  Load {:.2} / {:.2} / {:.2}",
            h.load_1m, h.load_5m, h.load_15m
        )
    };
    println!(
        "{}: {:5.1}% ({} {:.1}% · {} {:.1}%){load}  {} {cpu_temp}",
        lang.t("Host CPU", "整机 CPU"),
        h.cpu_total,
        lang.t("User", "用户"),
        h.cpu_user,
        lang.t("Sys", "系统"),
        h.cpu_system,
        lang.t("Temp", "温度")
    );
    print_memory(h, lang);
    match lang {
        Lang::En => {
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
            print_storage(h, &ssd_temp, lang);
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
            print_storage(h, &ssd_temp, lang);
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
            let details: serde_json::Value =
                serde_json::from_str(&inc.details_json).unwrap_or_default();
            let title = lang.incident_title(
                &inc.kind,
                details["scope"].as_str(),
                inc.peak_value,
                &inc.title,
            );
            let summary = lang.incident_summary(inc, &details);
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
        println!("{}", lang.app_cpu());
        for g in snap.groups.iter().take(5) {
            println!(
                "  {:<24} CPU {:6.1}%  {} {:>10}  {} {:>8}",
                g.name,
                g.cpu_30s,
                lang.t("Mem", "内存"),
                fmt_bytes(g.mem_bytes),
                lang.t("Wakeups", "唤醒"),
                fmt_wakeups(g)
            );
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

    println!("{}", lang.app_cpu());
    println!(
        "{:<26} {:>9} {:>11} {:>10} {:>6}  {:<28} {}",
        lang.t("App", "应用"),
        "CPU(30s)",
        lang.t("Memory", "内存"),
        lang.t("Wakeups", "唤醒"),
        lang.t("Procs", "进程"),
        lang.t("Process logical I/O", "进程逻辑 I/O"),
        lang.t("Ports", "端口")
    );
    println!("{}", "─".repeat(106));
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
        let read = g
            .processes
            .iter()
            .any(|p| p.disk_read_bps.is_some())
            .then_some(g.disk_read_bps);
        let write = g
            .processes
            .iter()
            .any(|p| p.disk_write_bps.is_some())
            .then_some(g.disk_write_bps);
        println!(
            "{:<26} {:>8.1}% {:>11} {:>10} {:>6}  {:<28} {}",
            truncate_str(&g.name, 26),
            g.cpu_30s,
            fmt_bytes(g.mem_bytes),
            fmt_wakeups(g),
            g.process_count,
            fmt_io(read, write, lang),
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
    fn diagnostics_require_unambiguous_read_only_inputs() {
        let parse = |v: &[&str]| parse_cli_args(&s(v), Lang::En).map(|p| p.action);
        assert_eq!(parse(&["doctor", "--json"]).unwrap(), CliAction::Doctor);
        assert_eq!(parse(&["mcp"]).unwrap(), CliAction::Mcp);
        assert_eq!(parse(&["--to=160", "diagnose", "--from", "100"]).unwrap(), CliAction::Diagnose { from: 100, to: 160 });
        for args in [
            &["diagnose"][..], &["diagnose", "--from=100"],
            &["diagnose", "--to=200", "--from=100", "--from=150"],
            &["diagnose", "--from=200", "--to=200"],
            &["diagnose", "--from=0", "--to=2592001"],
            &["diagnose", "--from=253402300798", "--to=253402300799"],
            &["doctor", "--note=abc"], &["mcp", "--json"], &["mcp", "--lang=zh"],
        ] {
            assert!(parse(args).is_err(), "accepted {args:?}");
        }
    }

    #[test]
    fn parse_replay_mark_and_incidents() {
        let parse = |args: &[&str]| parse_cli_args(&s(args), Lang::En).unwrap().action;
        for stamp in ["2024-02-29T12:34", "2024-02-29T12:34:56", "1709200000"] {
            let ts = osko_core::parse_local_time(stamp).unwrap();
            assert_eq!(
                parse(&["why", "--at", stamp]),
                CliAction::Replay { ts, brief: false }
            );
        }
        assert_eq!(
            parse(&["--at=1709200000", "why"]),
            CliAction::Replay {
                ts: 1709200000,
                brief: false
            }
        );
        assert_eq!(
            parse(&["mark"]),
            CliAction::Mark {
                note: String::new()
            }
        );
        assert_eq!(
            parse(&["mark", "--note", "编译 卡顿"]),
            CliAction::Mark {
                note: "编译 卡顿".into()
            }
        );
        assert_eq!(
            parse(&["incidents", "--hours=72"]),
            CliAction::Incidents { hours: 72 }
        );
    }

    #[test]
    fn parse_brief_accepts_local_dates_and_unix_seconds_only_for_replay() {
        let local = |time| osko_core::parse_local_time(time).unwrap();
        for (stamp, ts) in [
            ("2024-02-29", local("2024-02-29T00:00")),
            ("2024-02-29T12:34", local("2024-02-29T12:34")),
            ("1709200000", 1709200000),
            ("0", 0),
        ] {
            let parsed =
                parse_cli_args(&s(&["why", "--at", stamp, "--brief", "--json"]), Lang::En).unwrap();
            assert!(parsed.json);
            assert_eq!(parsed.action, CliAction::Replay { ts, brief: true });
        }
        let text = parse_cli_args(&s(&["--brief", "why", "--at=123"]), Lang::Zh).unwrap();
        assert!(!text.json);
        assert_eq!(
            text.action,
            CliAction::Replay {
                ts: 123,
                brief: true
            }
        );
        let err = parse_cli_args(&s(&["why", "--brief", "--json"]), Lang::En).unwrap_err();
        assert!(err.contains("--at"));
    }

    #[test]
    fn parse_reports_profiles_energy_and_version() {
        let parse = |args: &[&str]| parse_cli_args(&s(args), Lang::En).unwrap().action;
        assert_eq!(parse(&["-V"]), CliAction::Version);
        assert_eq!(parse(&["--version", "--json"]), CliAction::Version);
        assert_eq!(
            parse(&["app"]),
            CliAction::App {
                name: None,
                days: 7
            }
        );
        assert_eq!(
            parse(&["--days=14", "app", "Visual Studio"]),
            CliAction::App {
                name: Some("Visual Studio".into()),
                days: 14,
            }
        );
        assert_eq!(
            parse(&["report", "--days", "31"]),
            CliAction::Report {
                period: ReportPeriod::Days(31)
            }
        );
        assert_eq!(
            parse(&["report", "--year=2025"]),
            CliAction::Report {
                period: ReportPeriod::Calendar {
                    from: osko_core::parse_local_time("2025-01-01T00:00").unwrap(),
                    end: osko_core::parse_local_time("2026-01-01T00:00").unwrap(),
                },
            }
        );
        let parsed = parse_cli_args(
            &s(&["--lang=zh", "report", "--month", "2024-12", "--json"]),
            Lang::En,
        )
        .unwrap();
        assert_eq!(parsed.lang, Lang::Zh);
        assert!(parsed.json);
        assert_eq!(
            parsed.action,
            CliAction::Report {
                period: ReportPeriod::Calendar {
                    from: osko_core::parse_local_time("2024-12-01T00:00").unwrap(),
                    end: osko_core::parse_local_time("2025-01-01T00:00").unwrap(),
                },
            }
        );
        assert_eq!(
            parse(&["energy", "--tariff=0", "--days", "14", "--breakdown"]),
            CliAction::Energy {
                days: 14,
                tariff: 0.0,
                breakdown: true
            }
        );
    }

    #[test]
    fn reject_ambiguous_periods_and_misplaced_options() {
        let bad: &[&[&str]] = &[
            &["why", "--at", "2025-02-29T10:00"],
            &["why", "--at", "--json"],
            &["why", "--at=123", "--hours=2"],
            &["why", "--brief", "--hours=2"],
            &["why", "--at=123", "--brief=true"],
            &["why", "--at=123", "--brief", "--brief"],
            &["why", "--at=2025-02-29", "--brief"],
            &["why", "--at=2024-02-29T12:34:00Z", "--brief"],
            &["status", "--brief"],
            &["mark", "--note="],
            &["mark", "--version"],
            &["mark", "--note", "--json"],
            &["incidents", "--at=123"],
            &["app", "a", "b"],
            &["app", "--days=0"],
            &["app", "--month=2026-01"],
            &["status", "--days=1"],
            &["report", "--days=1", "--year=2026"],
            &["report", "--month=2026-01", "--year=2026"],
            &["report", "--month=2026-13"],
            &["report", "--month=2026-00"],
            &["report", "--month=2026-1"],
            &["report", "--year=2026-01"],
            &["report", "--year=二6"],
            &["report", "--year=202x"],
            &["report", "--breakdown"],
            &["report", "--days=1", "--days=2"],
            &["energy", "--breakdown=true"],
            &["energy", "--note=why"],
            &["top", "--tariff=1"],
        ];
        for args in bad {
            assert!(parse_cli_args(&s(args), Lang::En).is_err(), "{args:?}");
        }
        let long_note = "字".repeat(201);
        assert!(parse_cli_args(&s(&["mark", "--note", &long_note]), Lang::En).is_err());
    }

    #[test]
    fn metrics_distinguish_unknown_zero_and_cpu_scope() {
        assert_eq!(fmt_io(None, None, Lang::Zh), "未知");
        assert_ne!(fmt_io(Some(0.0), Some(0.0), Lang::Zh), "未知");
        let title = |scope| Lang::Zh.incident_title("cpu_spike", scope, 80.0, "CPU");
        assert!(title(Some("app")).contains("单核"));
        assert!(title(Some("host")).contains("整机"));
        assert!(title(None).contains("未知"));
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
