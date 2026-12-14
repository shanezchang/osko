use super::{Lang, fmt_duration, fmt_pct, fmt_time, history, now_unix_ts};
use anyhow::Result;
use osko_core::db::TelemetryDb;
use osko_core::models::{DailyEnergyRow, MonthlyEnergyRow};
use osko_core::{format_local_time, parse_local_time, paths};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, PartialEq)]
pub(super) enum ReportPeriod {
    Days(usize),
    Calendar { from: i64, end: i64 },
}

impl ReportPeriod {
    pub(super) fn calendar(flag: &str, value: &str) -> Result<Self, String> {
        let monthly = flag == "--month";
        let format = if monthly { "YYYY-MM" } else { "YYYY" };
        let invalid = || format!("invalid {flag} '{value}' (expected {format})");
        if value.len() != format.len()
            || !value.is_ascii()
            || !value[..4].bytes().all(|c| c.is_ascii_digit())
        {
            return Err(invalid());
        }
        let year = value[..4].parse::<u32>().map_err(|_| invalid())?;
        let month = if monthly {
            if !value[4..].starts_with('-') || !value[5..].bytes().all(|c| c.is_ascii_digit()) {
                return Err(invalid());
            }
            value[5..].parse::<u32>().map_err(|_| invalid())?
        } else {
            1
        };
        if !(1..=12).contains(&month) {
            return Err(invalid());
        }
        let (next_year, next_month) = if !monthly || month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
        let first =
            |y, m| parse_local_time(&format!("{y:04}-{m:02}-01T00:00")).map_err(|_| invalid());
        Ok(Self::Calendar {
            from: first(year, month)?,
            end: first(next_year, next_month)?,
        })
    }

    /// Half-open interval of local calendar dates, clipped to elapsed time.
    fn window(&self, now: i64) -> Result<(i64, i64)> {
        let until = now + 1;
        match *self {
            Self::Calendar { from, end } => Ok((from, end.min(until).max(from))),
            Self::Days(days) => {
                // Anchor at noon to find the first calendar date across DST, then resolve
                // that day's local midnight rather than assuming every day lasts 24h.
                let today = format_local_time(now)?;
                let noon = parse_local_time(&format!("{}T12:00", &today[..10]))?;
                let first = format_local_time(noon - (days as i64 - 1) * 86_400)?;
                Ok((parse_local_time(&format!("{}T00:00", &first[..10]))?, until))
            }
        }
    }
}

/// Do not call telemetry coverage "active": input state and power can each be absent.
#[derive(Debug, Serialize)]
struct Breakdown {
    recorded_days: u32,
    recorded_secs: u64,
    measured_secs: u64,
    measured_wh: Option<f64>,
    estimated_secs: u64,
    estimated_wh: Option<f64>,
    energy_wh: Option<f64>,
    cpu_wh: Option<f64>,
    gpu_wh: Option<f64>,
    idle_secs: Option<u64>,
    idle_wh: Option<f64>,
    active_secs: Option<u64>,
    active_wh: Option<f64>,
    unknown_input_secs: u64,
    power_peak_w: Option<f64>,
    peak_ts: Option<i64>,
    estimated_wall_kwh: Option<f64>,
}

impl Breakdown {
    fn from_days<'a>(days: impl IntoIterator<Item = &'a DailyEnergyRow>) -> Self {
        let mut total = MonthlyEnergyRow::default();
        for d in days {
            total.add_day(d);
        }
        let power_secs = total.measured_secs + total.estimated_secs;
        let known_input = total.idle_secs + total.busy_secs;
        let energy_wh = (power_secs > 0).then_some(total.energy_wh);
        // The Windows counters cover CPU/GPU, not a wall meter. Never add board
        // overhead to unsampled time or to macOS system power.
        let estimated_wall_kwh = if cfg!(windows) {
            energy_wh.map(|wh| (wh + 30.0 * power_secs as f64 / 3600.0) / 0.87 / 1000.0)
        } else {
            None
        };
        Self {
            recorded_days: total.days,
            recorded_secs: total.active_secs,
            measured_secs: total.measured_secs,
            measured_wh: (total.measured_secs > 0)
                .then_some((total.energy_wh - total.estimated_wh).max(0.0)),
            estimated_secs: total.estimated_secs,
            estimated_wh: (total.estimated_secs > 0).then_some(total.estimated_wh),
            energy_wh,
            cpu_wh: total.cpu_wh,
            gpu_wh: total.gpu_wh,
            idle_secs: (known_input > 0).then_some(total.idle_secs),
            idle_wh: total.idle_wh,
            active_secs: (known_input > 0).then_some(total.busy_secs),
            active_wh: total.active_wh,
            unknown_input_secs: total.active_secs.saturating_sub(known_input),
            power_peak_w: total.power_peak_w,
            peak_ts: total.peak_ts,
            estimated_wall_kwh,
        }
    }

    fn billable_kwh(&self) -> Option<f64> {
        self.estimated_wall_kwh
            .or_else(|| self.energy_wh.map(|wh| wh / 1000.0))
    }

    fn print(&self, label: &str, tariff: Option<f64>, details: bool, lang: Lang) {
        let cost = match (tariff, self.billable_kwh()) {
            (Some(price), Some(kwh)) => {
                let basis = if cfg!(windows) {
                    lang.t("est. wall", "估算墙插")
                } else {
                    lang.t("system", "系统")
                };
                format!(
                    " · {basis} {kwh:.3} kWh · {} ¥{:.2}",
                    lang.t("est. cost", "估算电费"),
                    price * kwh
                )
            }
            _ => String::new(),
        };
        let peak = match (self.power_peak_w, self.peak_ts) {
            (Some(w), Some(ts)) => {
                format!(" · {} {w:.1} W @ {}", lang.t("peak", "峰值"), fmt_time(ts))
            }
            _ => String::new(),
        };
        println!(
            "{label:<12} {} {} · {} {} ({}) · {} {} ({}){cost}{peak}",
            lang.t("recorded", "记录"),
            fmt_duration(self.recorded_secs),
            lang.t("measured", "实测"),
            fmt_wh(self.measured_wh),
            fmt_duration(self.measured_secs),
            lang.t("legacy estimate", "历史估算"),
            fmt_wh(self.estimated_wh),
            fmt_duration(self.estimated_secs)
        );
        if details {
            println!(
                "    CPU {} · GPU {} · {} {} / {} · {} {} / {} · {} {}",
                fmt_wh(self.cpu_wh),
                fmt_wh(self.gpu_wh),
                lang.t("Idle", "空闲"),
                fmt_secs(self.idle_secs),
                fmt_wh(self.idle_wh),
                lang.t("Active", "活跃"),
                fmt_secs(self.active_secs),
                fmt_wh(self.active_wh),
                lang.t("Unknown input", "输入状态未知"),
                fmt_duration(self.unknown_input_secs)
            );
        }
    }
}

fn fmt_wh(wh: Option<f64>) -> String {
    wh.map_or_else(|| "—".into(), |v| format!("{v:.2} Wh"))
}

fn fmt_secs(secs: Option<u64>) -> String {
    secs.map_or_else(|| "—".into(), fmt_duration)
}

pub(super) fn energy(
    days: usize,
    tariff: f64,
    breakdown: bool,
    json_mode: bool,
    lang: Lang,
) -> Result<()> {
    let now = now_unix_ts();
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    // Preserve the existing ledger JSON. The extra summary covers only its displayed daily rows.
    if json_mode {
        let ledger = db.query_energy_ledger(days, now)?;
        let mut out = serde_json::to_value(&ledger)?;
        if breakdown {
            let summary = Breakdown::from_days(&ledger.daily);
            out["breakdown"] = json!(summary);
            out["breakdown"]["tariff"] = json!(tariff);
            out["breakdown"]["estimated_cost"] =
                json!(summary.billable_kwh().map(|kwh| kwh * tariff));
        }
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    let ledger = db.query_energy_ledger(usize::MAX, now)?;
    let today = format_local_time(now)?;
    println!(
        "{} · ¥{tariff:.2}/kWh",
        lang.t("Permanent energy ledger", "永久能耗账单")
    );
    if cfg!(windows) {
        println!(
            "{}",
            lang.t(
                "CPU/GPU counters; wall estimate: +30 W, 87% efficiency, covered intervals only.",
                "CPU/GPU 计量；仅对有功率数据的时段估算墙插，额外 30 W、效率 87%。"
            )
        );
    } else {
        println!(
            "{}",
            lang.t(
                "System energy; estimated cost for covered intervals only.",
                "系统能耗；仅对有功率数据的时段估算电费。"
            )
        );
    }
    for (label, prefix) in [
        (lang.t("Today", "今日"), &today[..10]),
        (lang.t("Month", "本月"), &today[..7]),
        (lang.t("Year", "今年"), &today[..4]),
        (lang.t("All-time", "历史总计"), ""),
    ] {
        let summary =
            Breakdown::from_days(ledger.daily.iter().filter(|d| d.day.starts_with(prefix)));
        summary.print(label, Some(tariff), breakdown, lang);
    }
    for d in ledger.daily.iter().rev().take(days) {
        Breakdown::from_days([d]).print(&d.day, Some(tariff), breakdown, lang);
    }
    Ok(())
}

pub(super) fn report(period: ReportPeriod, json_mode: bool, lang: Lang) -> Result<()> {
    let now = now_unix_ts();
    let (from, end) = period.window(now)?;
    let db = TelemetryDb::open_ro(&paths::db_path())?;
    // The ledger's limit counts rows, not calendar days. Select by local day timestamps
    // so gaps cannot pull unrelated days into short reports or truncate old years.
    let ledger = db.query_energy_ledger(usize::MAX, now)?;
    let energy = Breakdown::from_days(
        ledger
            .daily
            .iter()
            .filter(|d| (from..end).contains(&d.day_ts)),
    );
    let window_secs = (end - from) as u64;
    let pct = |secs: u64| {
        (window_secs > 0).then(|| 100.0 * secs.min(window_secs) as f64 / window_secs as f64)
    };
    let coverage = pct(energy.recorded_secs);
    let power_coverage = pct(energy.measured_secs);
    let incomplete = window_secs == 0
        || energy.recorded_secs < window_secs
        || energy.measured_secs < window_secs;
    let episodes = db.query_episodes(from, end - 1)?;
    let profiles = db.query_profiles(from, end.min(now))?;
    let bookmarks = episodes.iter().filter(|e| e.kind == "bookmark").count();
    let incidents = episodes.len() - bookmarks;
    if json_mode {
        let out = json!({
            "from_ts": from, "end_ts_exclusive": end, "window_secs": window_secs,
            "coverage_pct": coverage, "power_coverage_pct": power_coverage, "incomplete_coverage": incomplete,
            "energy": energy, "incident_count": incidents, "bookmark_count": bookmarks,
            "episodes": episodes, "profiles": profiles,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    println!(
        "{} · {} — {}",
        lang.t("Local report", "本地时间报告"),
        fmt_time(from),
        fmt_time((end - 1).max(from))
    );
    println!(
        "{}: {} / {} ({}) · {} {} · {} {}",
        lang.t("Telemetry coverage", "采集覆盖"),
        fmt_duration(energy.recorded_secs),
        fmt_duration(window_secs),
        fmt_pct(coverage),
        energy.recorded_days,
        lang.t("recorded days", "个有记录的日期"),
        lang.t("Measured power coverage", "功率实测覆盖"),
        fmt_pct(power_coverage)
    );
    if incomplete {
        println!(
            "{}",
            lang.t(
                "Incomplete coverage: recorded intervals only; no extrapolation.",
                "覆盖不足：仅汇总已有记录，不推算未采样时段。"
            )
        );
    }
    if energy.recorded_secs > 0 {
        energy.print(lang.t("Energy", "能耗"), None, true, lang);
    }
    println!(
        "{}: {incidents} · {}: {bookmarks}",
        lang.t("Recorded episodes", "已记录异常组"),
        lang.t("Bookmarks", "手动标记")
    );
    history::print_episodes(&episodes[..episodes.len().min(5)], lang);
    if profiles.is_empty() {
        println!(
            "{}",
            lang.t("No app or project coverage.", "没有应用或项目画像覆盖。")
        );
    } else {
        println!(
            "{} · {}",
            lang.t("Longest observed apps/projects", "观测时长最长的应用/项目"),
            lang.app_cpu()
        );
        history::print_profiles(&profiles[..profiles.len().min(5)], lang);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_uses_calendar_dates_not_last_recorded_days() {
        let now = parse_local_time("2024-03-01T17:25:33").unwrap();
        let first = parse_local_time("2024-02-29T00:00").unwrap();
        let march = parse_local_time("2024-03-01T00:00").unwrap();
        assert_eq!(ReportPeriod::Days(2).window(now).unwrap(), (first, now + 1));
        let month = ReportPeriod::calendar("--month", "2024-02").unwrap();
        assert_eq!(
            month.window(now).unwrap(),
            (parse_local_time("2024-02-01T00:00").unwrap(), march)
        );
        let future = ReportPeriod::calendar("--year", "2025").unwrap();
        let (from, end) = future.window(now).unwrap();
        assert_eq!(from, end);
    }

    #[test]
    fn absent_sensors_do_not_imply_free_energy_or_active_input() {
        let no_power = DailyEnergyRow {
            active_secs: 600,
            ..Default::default()
        };
        let unknown = Breakdown::from_days([&no_power]);
        assert_eq!(unknown.billable_kwh(), None);
        assert_eq!(unknown.active_secs, None);
        assert_eq!(unknown.idle_secs, None);
        assert_eq!(unknown.unknown_input_secs, 600);
        let old = DailyEnergyRow {
            active_secs: 600,
            energy_wh: 8.0,
            estimated_wh: 8.0,
            estimated_secs: 300,
            ..Default::default()
        };
        let legacy = Breakdown::from_days([&old]);
        assert_eq!(legacy.measured_wh, None);
        assert_eq!(legacy.estimated_wh, Some(8.0));
        assert_eq!(legacy.cpu_wh, None);
        let new = DailyEnergyRow {
            active_secs: 800,
            measured_secs: 300,
            energy_wh: 6.0,
            idle_secs: 50,
            busy_secs: 100,
            idle_wh: Some(0.0),
            cpu_wh: Some(5.0),
            ..Default::default()
        };
        let mixed = Breakdown::from_days([&old, &new]);
        assert_eq!(mixed.recorded_secs, 1400);
        assert_eq!(mixed.unknown_input_secs, 1250);
        assert_eq!(mixed.active_secs, Some(100));
        assert_eq!(mixed.idle_secs, Some(50));
        assert_eq!(mixed.idle_wh, Some(0.0));
        assert_eq!(mixed.active_wh, None);
        assert_eq!(mixed.measured_wh, Some(6.0));
        assert_eq!(mixed.estimated_wh, Some(8.0));
        let expected = if cfg!(windows) {
            (14.0 + 5.0) / 0.87 / 1000.0
        } else {
            0.014
        };
        assert!((mixed.billable_kwh().unwrap() - expected).abs() < 1e-10);
    }
}
