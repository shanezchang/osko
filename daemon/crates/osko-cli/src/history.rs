use super::{Lang, fmt_bytes, fmt_duration, fmt_pct, fmt_time, now_unix_ts};
use anyhow::{Context, Result, ensure};
use osko_core::db::{
    TelemetryDb,
    profiles::Profile,
    recorder::{Episode, ReplayBrief, save_bookmark},
};
use osko_core::paths;
use serde_json::json;

pub(super) fn mark(note: &str, json_mode: bool, lang: Lang) -> Result<()> {
    let path = paths::db_path();
    // Only the daemon creates or upgrades the database.
    ensure!(
        path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0),
        "{}: {}",
        lang.t(
            "No telemetry database; start oskod first",
            "没有遥测数据库，请先启动 oskod"
        ),
        path.display()
    );
    let ts = now_unix_ts();
    let id = save_bookmark(&path, ts, note).context(lang.t(
        "Could not save recent telemetry; check that oskod is sampling",
        "未能保存最近现场，请确认 oskod 正在采集",
    ))?;
    if json_mode {
        println!("{}", json!({"id": id, "ts": ts, "note": note}));
    } else {
        println!(
            "{} #{id} · {} · osko why --at {ts}",
            lang.t("Saved", "已保存现场"),
            fmt_time(ts)
        );
    }
    Ok(())
}

fn format_brief(b: &ReplayBrief, json_mode: bool, lang: Lang) -> Result<String> {
    if json_mode {
        return Ok(serde_json::to_string_pretty(b)?);
    }
    let at = format!(
        "{} {} (Unix {})",
        lang.t("Local", "本地"),
        fmt_time(b.ts),
        b.ts
    );
    let Some(sample) = b.sample_ts else {
        return Ok(format!(
            "{at} · {}",
            lang.t("No recording covers this time.", "该时刻没有采样覆盖。")
        ));
    };
    let source = if b.saved {
        lang.t("saved capture", "已保存现场")
    } else {
        lang.t("history", "历史记录")
    };
    let label = if b.resolution_secs >= 60 {
        lang.t("Bucket start", "聚合桶起点")
    } else {
        lang.t("Sample", "样本")
    };
    let mut lines = vec![
        format!(
            "{at} · {source} · {} {}s · {label} {} (Unix {sample})",
            lang.t("resolution", "分辨率"),
            b.resolution_secs,
            fmt_time(sample)
        ),
        format!(
            "{} {} · {} {} · GPU {} · {} {}",
            lang.t("Host CPU", "整机 CPU"),
            fmt_pct(b.host_cpu_pct),
            lang.t("Memory", "内存"),
            b.memory_bytes.map(fmt_bytes).as_deref().unwrap_or("—"),
            fmt_pct(b.gpu_pct),
            lang.t("Power", "功率"),
            b.power_watts
                .map_or_else(|| "—".into(), |w| format!("{w:.1} W"))
        ),
        format!(
            "{}: {} / {} / {}",
            lang.t(
                "Host CPU before / after / prior 7d baseline",
                "整机 CPU 前 / 后 / 此前 7 天基线"
            ),
            fmt_pct(b.before_cpu),
            fmt_pct(b.after_cpu),
            fmt_pct(b.baseline_cpu)
        ),
    ];
    if let (Some(from), Some(to)) = (b.apps_from_ts, b.apps_to_ts) {
        lines.push(format!(
            "{} · Unix [{from}, {to}] · {}",
            lang.app_cpu(),
            lang.t("observed apps, not proven causes", "同期应用，不代表因果")
        ));
    }
    if b.apps.is_empty() {
        lines.push(lang.t("No apps to show.", "没有可列出的应用。").into());
    }
    for app in &b.apps {
        lines.push(format!(
            "  {} · {} {:.1}% · {} {}",
            app.name,
            lang.t("Avg CPU", "平均 CPU"),
            app.cpu_avg,
            lang.t("Peak memory", "峰值内存"),
            fmt_bytes(app.mem_peak)
        ));
    }
    Ok(lines.join("\n"))
}

pub(super) fn replay(ts: i64, brief: bool, json_mode: bool, lang: Lang) -> Result<()> {
    let data = TelemetryDb::open_ro(&paths::db_path())?.replay_at(ts)?;
    if brief {
        println!("{}", format_brief(&data.brief, json_mode, lang)?);
        return Ok(());
    }
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&data)?);
        return Ok(());
    }
    let at = fmt_time(data.ts);
    if data.points.is_empty() || data.resolution_secs == 0 {
        println!(
            "{at} · {}",
            lang.t("No recording covers this time.", "该时刻没有采样覆盖。")
        );
        return Ok(());
    }
    let source = if data.saved {
        lang.t("saved capture", "已保存现场")
    } else {
        lang.t("history", "历史记录")
    };
    println!(
        "{at} · {source} · {} {}s · {} {}",
        lang.t("resolution", "分辨率"),
        data.resolution_secs,
        data.points.len(),
        lang.t("samples", "个样本")
    );
    // The next hot sample can be closer, but it describes a time after the cursor.
    if let Some(point) = data.points.iter().rev().find(|p| p.ts <= data.ts) {
        println!(
            "{} {} · {} {:.1}% · {} {} · GPU {}",
            lang.t("Sample", "样本"),
            fmt_time(point.ts),
            lang.t("Host CPU", "整机 CPU"),
            point.cpu_total,
            lang.t("Memory", "内存"),
            fmt_bytes(point.mem_used),
            fmt_pct(point.gpu_pct)
        );
    }
    println!(
        "{}: {} / {} / {}",
        lang.t(
            "Host CPU before / after / prior 7d baseline",
            "整机 CPU 前 / 后 / 此前 7 天基线"
        ),
        fmt_pct(data.before_cpu),
        fmt_pct(data.after_cpu),
        fmt_pct(data.baseline_cpu)
    );
    if data.apps.is_empty() {
        println!(
            "{}",
            lang.t(
                "No app samples near the cursor.",
                "该时刻附近没有应用样本。"
            )
        );
    } else {
        println!(
            "{} · {}",
            lang.app_cpu(),
            lang.t("observed apps, not proven causes", "同期应用，不代表因果")
        );
        for a in data.apps {
            println!(
                "  {} · CPU {:.1}% / {:.1}% · {} {} / {} · {} {}",
                a.name,
                a.cpu_avg,
                a.cpu_peak,
                lang.t("Memory avg/peak", "内存均值/峰值"),
                fmt_bytes(a.mem_avg),
                fmt_bytes(a.mem_peak),
                lang.t("Process logical I/O", "进程逻辑 I/O"),
                fmt_bytes(a.disk_bytes)
            );
        }
    }
    Ok(())
}

pub(super) fn incidents(hours: i64, json_mode: bool, lang: Lang) -> Result<()> {
    let now = now_unix_ts();
    let rows = TelemetryDb::open_ro(&paths::db_path())?.query_episodes(now - hours * 3600, now)?;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else if rows.is_empty() {
        println!(
            "{hours}h · {}",
            lang.t(
                "No recorded incidents or bookmarks.",
                "没有已记录的异常或标记。"
            )
        );
    } else {
        print_episodes(&rows, lang);
    }
    Ok(())
}

pub(super) fn print_episodes(rows: &[Episode], lang: Lang) {
    for e in rows {
        let title = lang.incident_title(&e.kind, e.scope.as_deref(), e.peak_value, &e.title);
        let detail = match e.kind.as_str() {
            "memory_pressure" | "swap_surge" | "disk_storm" => "",
            "cpu_spike" | "thermal_throttle" | "wakeup_storm" => {
                e.primary_app_name.as_deref().unwrap_or_default()
            }
            _ => &e.summary,
        };
        let detail = detail.replace(char::is_control, " ");
        let span = if e.kind == "bookmark" {
            String::new()
        } else {
            let duration = fmt_duration(e.end_ts.saturating_sub(e.start_ts).max(0) as u64);
            format!(" ×{} · {duration}", e.count)
        };
        println!(
            "  {} [{}] {title}{span} {detail} · osko why --at {}",
            fmt_time(e.start_ts),
            e.severity,
            e.start_ts
        );
    }
}

pub(super) fn app(name: Option<&str>, days: usize, json_mode: bool, lang: Lang) -> Result<()> {
    let now = now_unix_ts();
    let mut rows =
        TelemetryDb::open_ro(&paths::db_path())?.query_profiles(now - days as i64 * 86_400, now)?;
    if let Some(name) = name {
        let pattern = name.to_lowercase();
        rows.retain(|p| {
            p.name.to_lowercase().contains(&pattern) || p.key.to_lowercase().contains(&pattern)
        });
    }
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else if rows.is_empty() {
        println!(
            "{days}d · {}",
            lang.t(
                "No matching app or project samples.",
                "没有匹配的应用或项目样本。"
            )
        );
    } else {
        println!(
            "{} · {days}d · {}",
            lang.app_cpu(),
            lang.t(
                "observed time, not foreground use",
                "观测时长，非前台使用时长"
            )
        );
        print_profiles(&rows, lang);
    }
    Ok(())
}

pub(super) fn print_profiles(rows: &[Profile], lang: Lang) {
    for p in rows {
        let kind = if p.kind == "project" {
            lang.t("Project", "项目")
        } else {
            lang.t("App", "应用")
        };
        println!(
            "  [{kind}] {} · {} {} · {} {} · {} {}",
            p.name,
            lang.t("observed", "观测"),
            fmt_duration(p.observed_secs),
            lang.t("starts", "启动"),
            p.starts,
            lang.t("last seen", "最后观测"),
            fmt_time(p.last_ts)
        );
        println!(
            "    {}: CPU {:.1}% / {:.1}% · {} {} / {} · {} {}",
            lang.t("Avg/peak", "均值/峰值"),
            p.cpu_avg,
            p.cpu_peak,
            lang.t("Memory", "内存"),
            fmt_bytes(p.mem_avg),
            fmt_bytes(p.mem_peak),
            lang.t("Process logical I/O", "进程逻辑 I/O"),
            fmt_bytes(p.io_bytes)
        );
        if p.version.is_some() || p.version_changes > 0 {
            println!(
                "    {} {} · {} {}",
                lang.t("Version", "版本"),
                p.version.as_deref().unwrap_or("—"),
                lang.t("changes", "版本变化"),
                p.version_changes
            );
        }
        if p.previous_cpu_avg.is_some()
            || p.previous_mem_avg.is_some()
            || p.previous_version.is_some()
        {
            println!(
                "    {}: CPU {} · {} {} · {} {}",
                lang.t("Previous equal window, avg", "上一等长时段均值"),
                fmt_pct(p.previous_cpu_avg),
                lang.t("Memory", "内存"),
                p.previous_mem_avg.map(fmt_bytes).as_deref().unwrap_or("—"),
                lang.t("Version", "版本"),
                p.previous_version.as_deref().unwrap_or("—")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osko_core::db::recorder::{Replay, ReplayBriefApp};

    #[test]
    fn brief_json_matches_nested_object_and_text_labels_scope_and_missing_data() -> Result<()> {
        let brief = ReplayBrief {
            ts: 125,
            sample_ts: Some(120),
            resolution_secs: 60,
            host_cpu_pct: Some(0.0),
            memory_bytes: Some(0),
            power_watts: Some(0.0),
            apps_from_ts: Some(120),
            apps_to_ts: Some(179),
            apps: vec![ReplayBriefApp {
                name: "Editor".into(),
                cpu_avg: 125.5,
                mem_peak: 1024,
            }],
            ..Default::default()
        };
        let replay = Replay {
            ts: brief.ts,
            brief,
            ..Default::default()
        };
        let full = serde_json::to_value(&replay)?;
        for lang in [Lang::En, Lang::Zh] {
            let raw = format_brief(&replay.brief, true, lang)?;
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&raw)?,
                full["brief"]
            );
            let text = format_brief(&replay.brief, false, lang)?;
            assert!(text.contains(lang.t("Host CPU 0.0%", "整机 CPU 0.0%")));
            assert!(text.contains("GPU —") && text.contains("0.0 W"));
            assert!(text.contains("Unix [120, 179]") && text.contains(lang.app_cpu()));
            assert!(text.contains("Editor") && text.contains("125.5%"));
        }
        let empty = format_brief(&ReplayBrief::default(), false, Lang::Zh)?;
        assert!(empty.contains("没有采样覆盖") && !empty.contains("0.0%"));
        Ok(())
    }
}
