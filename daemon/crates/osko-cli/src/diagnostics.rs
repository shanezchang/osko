use super::{Lang, fmt_bytes, fmt_duration, fmt_pct, fmt_time};
use anyhow::Result;
pub(super) use osko_core::db::diagnostics::validate_range;
use osko_core::db::{TelemetryDb, diagnostics::Diagnosis, doctor::doctor};
use osko_core::paths;

pub(super) fn timestamp(value: &str) -> Result<i64> {
    if value.len() == 10 && value.contains('-') {
        osko_core::parse_local_time(&format!("{value}T00:00"))
    } else {
        osko_core::parse_local_time(value)
    }
}

pub(super) fn check(json: bool, lang: Lang) -> Result<()> {
    let d = doctor();
    if json {
        println!("{}", serde_json::to_string_pretty(&d)?);
        return Ok(());
    }
    let yes_no = |v| {
        if v {
            lang.t("yes", "是")
        } else {
            lang.t("no", "否")
        }
    };
    let count = |v: Option<u64>| v.map_or_else(|| "—".to_owned(), |v| v.to_string());
    println!("Osko · {} · {}", d.status, fmt_time(d.checked_ts));
    println!(
        "{}: {} · {}",
        lang.t("Collector online", "采集器在线"),
        yes_no(d.daemon_online),
        d.daemon_version.as_deref().unwrap_or("—")
    );
    println!(
        "{}: {} · {}: {} · {}: {}",
        lang.t("Database readable", "数据库可读"),
        yes_no(d.db_readable),
        lang.t("Last write", "最近落库"),
        d.last_write_ts.map_or_else(|| "—".into(), fmt_time),
        lang.t("Write failures", "写入失败次数"),
        count(d.write_failures)
    );
    println!(
        "{}: {} / 1440 · {}: {}",
        lang.t("Recorded minutes in 24h", "近 24 小时有记录的分钟"),
        count(d.minutes_24h.map(u64::from)),
        lang.t("Samples since startup", "启动后采样数"),
        count(d.total_samples)
    );
    for issue in d.issues {
        let explanation = match issue {
            "daemon_offline" => lang.t("No response from the collector", "采集器没有响应"),
            "probe_unavailable" => lang.t(
                "Passive health probe unavailable",
                "采集器不支持被动自检或还在预热",
            ),
            "version_mismatch" => lang.t(
                "Collector and client versions differ",
                "采集器与客户端版本不同",
            ),
            "database_missing" => lang.t("No history store", "未找到历史库"),
            "database_unreadable" => lang.t("Cannot read history", "无法读取历史库"),
            "empty_history" => lang.t("No recent samples in the hot tier", "高频层暂无记录"),
            "clock_skew" => lang.t("Latest sample is in the future", "最新采样时间晚于系统时间"),
            "stale_writes" => lang.t("Last write over 15 seconds ago", "已超过 15 秒未落库"),
            "write_failures" => lang.t(
                "Writes have failed since startup",
                "本次启动后出现过写入失败",
            ),
            "minute_rollup_stale" => lang.t("Minute rollups are behind", "分钟汇总滞后"),
            _ => issue,
        };
        println!("- {issue}: {explanation}");
    }
    Ok(())
}

pub(super) fn diagnose(from: i64, to: i64, json: bool, lang: Lang) -> Result<()> {
    validate_range(from, to)?;
    let d = TelemetryDb::open_ro(&paths::db_path())?.diagnose(from, to)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&d)?);
    } else {
        println!("{}", render(&d, lang));
    }
    Ok(())
}

fn render(d: &Diagnosis, lang: Lang) -> String {
    let tier = |v| match v {
        Some("hot") => lang.t("sample", "高频样本"),
        Some("minute") => lang.t("minute", "分钟"),
        Some("hour") => lang.t("hour", "小时"),
        _ => "—",
    };
    let wh = |v: Option<f64>| v.map_or_else(|| "—".into(), |v| format!("{v:.3} Wh"));
    let mut out = vec![
        format!(
            "## Osko · {} [{}, {})",
            lang.t("Local time", "本地时间"),
            fmt_time(d.from_ts),
            fmt_time(d.to_ts)
        ),
        format!(
            "- {}: {} / {} / {}",
            lang.t("Observed / legacy / unknown", "观测 / 旧版估算 / 未知"),
            fmt_duration(d.covered_secs),
            fmt_duration(d.estimated_secs),
            fmt_duration(d.unknown_secs)
        ),
        format!(
            "- {}: {} · {}: {} · {}: {}",
            lang.t("Tiers", "数据层"),
            if d.tiers.is_empty() {
                "—".into()
            } else {
                d.tiers
                    .iter()
                    .map(|s| tier(Some(s.as_str())))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            lang.t("Located gaps", "可定位缺口"),
            d.gap_count,
            lang.t("Incident records", "异常原始记录"),
            d.incident_count
        ),
        format!(
            "- {}: {} / {} ({})",
            lang.t("Host CPU mean / peak", "整机 CPU 均值 / 峰值"),
            fmt_pct(d.host_cpu_avg_pct),
            fmt_pct(d.host_cpu_peak_pct),
            tier(d.host_cpu_peak_tier)
        ),
        format!(
            "- {}: {} / {} / {}",
            lang.t(
                "CPU before / after / prior 7d",
                "CPU 前一段 / 后一段 / 此前 7 天"
            ),
            fmt_pct(d.before_cpu_pct),
            fmt_pct(d.after_cpu_pct),
            fmt_pct(d.baseline_cpu_pct)
        ),
        format!(
            "- {}: {} ({})",
            lang.t(
                "Highest memory reading (bucket mean when aggregated)",
                "内存最高读数（聚合层为分桶均值）"
            ),
            d.memory_peak_bytes.map_or_else(|| "—".into(), fmt_bytes),
            tier(d.memory_peak_tier)
        ),
        format!(
            "- {}: {} · {}: {} · {}: {}",
            lang.t("Energy", "电量"),
            wh(d.energy_wh),
            lang.t("Legacy portion", "其中旧版估算"),
            wh(d.estimated_wh),
            lang.t("Power measured", "功耗实测时长"),
            fmt_duration(d.measured_secs)
        ),
    ];
    if let Some(w) = d.power_peak_w {
        out.push(format!(
            "- {}: {w:.1} W · {} ({})",
            lang.t("Peak power", "功率峰值"),
            d.power_peak_ts.map_or_else(|| "—".into(), fmt_time),
            tier(d.power_peak_tier)
        ));
    }
    if d.unknown_secs > 0 {
        out.push(
            lang.t(
                "- Uncovered or unresolved time is not idle time.",
                "- 未覆盖或无法精确定位的时段不等于空闲。",
            )
            .into(),
        );
    }
    for gap in d.gaps.iter().take(5) {
        out.push(format!(
            "- {}: [{}, {})",
            lang.t("Gap", "缺口"),
            fmt_time(gap.from_ts),
            fmt_time(gap.to_ts)
        ));
    }
    if !d.apps.is_empty() {
        out.push(
            lang.t(
                "\n### Concurrent apps · 100% per core, not proof of cause",
                "\n### 同期应用 · 单核 100%，不能据此判定原因",
            )
            .into(),
        );
        for app in &d.apps {
            out.push(format!(
                "- `{}` · CPU {:.1}% · {} {}",
                app.name,
                app.cpu_avg,
                lang.t("peak memory", "内存峰值"),
                fmt_bytes(app.mem_peak)
            ));
        }
    }
    out.join("\n")
}
