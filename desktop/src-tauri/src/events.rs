//! On-demand, local-only correlation with the selected replay second. Nothing is persisted.
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct SystemEvent {
    pub ts: i64,
    pub provider: String,
    pub event_id: u32,
    pub level: String,
    pub summary: String,
}

#[tauri::command]
pub async fn get_system_events(ts: i64) -> Result<Vec<SystemEvent>, String> {
    #[cfg(windows)]
    {
        let (from, to) = window(ts, crate::now_unix_ts())?;
        crate::run_blocking(move || winlog::read(from, ts, to)).await
    }
    #[cfg(not(windows))]
    {
        let _ = ts;
        Err("Windows Event Log is only available on Windows".into())
    }
}

#[cfg(any(windows, test))]
fn window(ts: i64, now: i64) -> Result<(i64, i64), String> {
    const RADIUS: i64 = 5 * 60;
    // Leave room for the exclusive upper bound in the four-digit UTC year format.
    const LAST_SECOND: i64 = 253_402_300_799;
    if !(RADIUS..=now.min(LAST_SECOND - RADIUS - 1)).contains(&ts) {
        return Err("Select a valid replay time in Unix seconds, not in the future".into());
    }
    Ok((ts - RADIUS, ts + RADIUS))
}

#[cfg(any(windows, test))]
fn event(
    channel: &str,
    ts: i64,
    source: &str,
    event_id: u32,
    level: u8,
    app: Option<&str>,
) -> SystemEvent {
    let level = match level {
        1 => "critical",
        2 => "error",
        3 => "warning",
        _ => "info",
    };
    // Classic providers can be arbitrary strings. Never forward unknown names or payloads.
    let mut provider = source;
    let category = match (source, event_id) {
        ("Application Error", 1000) => "Application crash",
        ("Application Hang", 1002) => "Application not responding",
        ("Windows Error Reporting", 1001) => "Windows error report",
        (".NET Runtime", 1026) => "Unhandled .NET exception",
        ("Microsoft-Windows-Kernel-Power", 41) => "Restart without a clean shutdown",
        ("EventLog", 6008) => "Unexpected shutdown",
        ("Microsoft-Windows-WER-SystemErrorReporting" | "BugCheck", 1001) => "System bug check",
        ("Microsoft-Windows-Resource-Exhaustion-Detector", 2004) => "Low virtual memory",
        ("Microsoft-Windows-WHEA-Logger", _) => "Hardware error (WHEA)",
        ("Microsoft-Windows-Kernel-Processor-Power", 37) => "CPU speed limited by firmware",
        ("Microsoft-Windows-Kernel-PnP", 219) => "Device driver failed to load",
        ("Microsoft-Windows-DriverFrameworks-UserMode", _) => "User-mode driver event",
        ("Display", 4101) => "Display driver stopped responding and recovered",
        ("Display" | "nvlddmkm" | "amdkmdag" | "amdwddmg" | "igfx", _) => "Graphics driver event",
        ("disk" | "Disk" | "storahci" | "stornvme" | "Ntfs" | "volmgr", _) => "Storage event",
        ("Service Control Manager", 7031 | 7034) => "Service terminated unexpectedly",
        ("Service Control Manager", _) => "Service error",
        _ => {
            provider = channel;
            match level {
                "critical" => "Critical event",
                "warning" => "Warning",
                _ => "Error",
            }
        }
    };
    // Only the typed AppName on these two events is an executable name. Do not try
    // to recover a filename from a path, a command line, or a generic WER parameter.
    let app = app.filter(|name| {
        matches!(
            (source, event_id),
            ("Application Error", 1000) | ("Application Hang", 1002)
        ) && (5..=64).contains(&name.len())
            && name.to_ascii_lowercase().ends_with(".exe")
            && name.starts_with(char::is_alphanumeric)
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
    });
    SystemEvent {
        ts,
        provider: provider.into(),
        event_id,
        level: level.into(),
        summary: app.map_or_else(|| category.into(), |name| format!("{category}: {name}")),
    }
}

#[cfg(windows)]
mod winlog {
    use super::{SystemEvent, event};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_NO_MORE_ITEMS, ERROR_TIMEOUT, FILETIME, GetLastError,
    };
    use windows_sys::Win32::System::EventLog::*;
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;
    use windows_sys::core::w;

    const LIMIT: usize = 50;
    const UNIX_EPOCH: u64 = 11_644_473_600;
    const TICKS_PER_SEC: u64 = 10_000_000;
    const SYSTEM_EXTRA: &str = "Provider[@Name='Microsoft-Windows-WHEA-Logger'] or (Level=3 and (\
        Provider[@Name='Microsoft-Windows-Resource-Exhaustion-Detector'] or \
        Provider[@Name='Microsoft-Windows-Kernel-Processor-Power'] or \
        Provider[@Name='Microsoft-Windows-Kernel-PnP'] or \
        Provider[@Name='Microsoft-Windows-DriverFrameworks-UserMode'] or \
        Provider[@Name='Display'] or Provider[@Name='nvlddmkm'] or Provider[@Name='amdkmdag'] or \
        Provider[@Name='amdwddmg'] or Provider[@Name='igfx'] or Provider[@Name='disk'] or \
        Provider[@Name='storahci'] or Provider[@Name='stornvme']))";
    const APP_EXTRA: &str = "(Provider[@Name='Windows Error Reporting'] and EventID=1001)";

    fn error(code: u32) -> String {
        match code {
            ERROR_ACCESS_DENIED => "Access denied to local Windows Event Log".into(),
            ERROR_TIMEOUT => "Windows Event Log query timed out".into(),
            _ => format!("Windows Event Log unavailable (Win32 error {code})"),
        }
    }

    struct Handle(EVT_HANDLE);
    impl Handle {
        fn new(raw: EVT_HANDLE) -> Result<Self, String> {
            if raw == 0 {
                Err(error(unsafe { GetLastError() }))
            } else {
                Ok(Self(raw))
            }
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { EvtClose(self.0) };
        }
    }

    fn utc(ts: i64) -> Result<String, String> {
        let ticks = (ts as u64 + UNIX_EPOCH) * TICKS_PER_SEC;
        let time = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let mut t = unsafe { std::mem::zeroed() };
        if unsafe { FileTimeToSystemTime(&time, &mut t) } == 0 {
            return Err(error(unsafe { GetLastError() }));
        }
        Ok(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        ))
    }

    // EvtRender writes an array of aligned variants followed by their string data.
    // Project only these five fields, never Message, XML, user data or process paths.
    const FIELDS: [*const u16; 5] = [
        w!("Event/System/Provider/@Name"),
        w!("Event/System/EventID"),
        w!("Event/System/Level"),
        w!("Event/System/TimeCreated/@SystemTime"),
        w!("Event/EventData/Data[@Name='AppName']"),
    ];

    fn render(context: &Handle, record: &Handle, channel: &str) -> Result<SystemEvent, String> {
        let mut buf = [unsafe { std::mem::zeroed::<EVT_VARIANT>() }; 512];
        let mut used = 0;
        let mut count = 0;
        let ok = unsafe {
            EvtRender(
                context.0,
                record.0,
                EvtRenderEventValues,
                size_of_val(&buf) as u32,
                buf.as_mut_ptr().cast(),
                &mut used,
                &mut count,
            )
        };
        if ok == 0 {
            return Err(error(unsafe { GetLastError() }));
        }
        if count as usize != FIELDS.len()
            || buf[1].Type != EvtVarTypeUInt16 as u32
            || buf[2].Type != EvtVarTypeByte as u32
            || buf[3].Type != EvtVarTypeFileTime as u32
        {
            return Err("Unexpected Windows Event Log record format".into());
        }
        let text = |index: usize| -> Option<String> {
            if buf[index].Type != EvtVarTypeString as u32 {
                return None;
            }
            // SAFETY: scalar StringVal is NUL-terminated and valid for the life of buf.
            unsafe {
                let p = buf[index].Anonymous.StringVal;
                if p.is_null() {
                    return None;
                }
                let len = (0..=96).find(|&i| *p.add(i) == 0)?;
                String::from_utf16(std::slice::from_raw_parts(p, len)).ok()
            }
        };
        // SAFETY: the three scalar union tags were checked above.
        let (id, level, ticks) = unsafe {
            (
                buf[1].Anonymous.UInt16Val,
                buf[2].Anonymous.ByteVal,
                buf[3].Anonymous.FileTimeVal,
            )
        };
        let ts = (ticks / TICKS_PER_SEC) as i64 - UNIX_EPOCH as i64;
        Ok(event(
            channel,
            ts,
            &text(0).unwrap_or_default(),
            id.into(),
            level,
            text(4).as_deref(),
        ))
    }

    pub(super) fn read(from: i64, ts: i64, to: i64) -> Result<Vec<SystemEvent>, String> {
        let deadline = Instant::now() + Duration::from_secs(4);
        let context = Handle::new(unsafe {
            EvtCreateRenderContext(FIELDS.len() as u32, FIELDS.as_ptr(), EvtRenderContextValues)
        })?;
        let (start, center, end) = (utc(from)?, utc(ts)?, utc(to + 1)?);
        let mut events = Vec::new();
        // Read outward from the selected second on each channel so a burst at one
        // edge of the window cannot crowd out closer events. Keep queries on this thread.
        for (channel, path, extra) in [
            ("System", w!("System"), SYSTEM_EXTRA),
            ("Application", w!("Application"), APP_EXTRA),
        ] {
            for (lo, hi, direction) in [
                (&start, &center, EvtQueryReverseDirection),
                (&center, &end, EvtQueryForwardDirection),
            ] {
                let xpath: Vec<u16> = format!(
                    "*[System[TimeCreated[@SystemTime >= '{lo}' and @SystemTime < '{hi}'] \
                     and (Level=1 or Level=2 or {extra})]]\0"
                )
                .encode_utf16()
                .collect();
                let query = Handle::new(unsafe {
                    EvtQuery(0, path, xpath.as_ptr(), EvtQueryChannelPath | direction)
                })?;
                for _ in 0..LIMIT {
                    let remaining = deadline
                        .saturating_duration_since(Instant::now())
                        .as_millis() as u32;
                    if remaining == 0 {
                        return Err(error(ERROR_TIMEOUT));
                    }
                    let mut raw = 0;
                    let mut count = 0;
                    if unsafe { EvtNext(query.0, 1, &mut raw, remaining, 0, &mut count) } == 0 {
                        let code = unsafe { GetLastError() };
                        if code == ERROR_NO_MORE_ITEMS {
                            break;
                        }
                        return Err(error(code));
                    }
                    let record = Handle::new(raw)?;
                    let row = render(&context, &record, channel)?;
                    if (from..=to).contains(&row.ts) {
                        events.push(row);
                    }
                }
            }
        }
        events.sort_by_key(|e| e.ts.abs_diff(ts));
        events.truncate(LIMIT);
        events.sort_by_key(|e| e.ts);
        Ok(events)
    }

    #[test]
    fn time_filter_is_utc() {
        assert_eq!(utc(1_700_000_000).unwrap(), "2023-11-14T22:13:20.000Z");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_unix_seconds_and_inclusive_five_minute_window() {
        let now = 1_700_000_000;
        assert_eq!(window(now, now).unwrap(), (now - 300, now + 300));
        for ts in [i64::MIN, -1, 0, now + 1, now * 1_000, i64::MAX] {
            assert!(window(ts, now).is_err());
        }
        assert!(window(i64::MAX, i64::MAX).is_err());
    }

    #[test]
    fn maps_by_provider_and_id_not_just_id() {
        let crash = event(
            "Application",
            10,
            "Application Error",
            1000,
            2,
            Some("Code.exe"),
        );
        assert_eq!(crash.summary, "Application crash: Code.exe");
        assert_eq!(crash.level, "error");
        let hang = event(
            "Application",
            11,
            "Application Hang",
            1002,
            2,
            Some("工具.EXE"),
        );
        assert_eq!(hang.summary, "Application not responding: 工具.EXE");
        let power = event("System", 12, "Microsoft-Windows-Kernel-Power", 41, 1, None);
        assert_eq!(power.level, "critical");
        assert!(power.summary.contains("shutdown"));
        let hardware = event("System", 13, "Microsoft-Windows-WHEA-Logger", 17, 3, None);
        assert_eq!(hardware.level, "warning");
        assert_eq!(hardware.summary, "Hardware error (WHEA)");
        let other = event("Application", 14, "other", 1000, 2, Some("Code.exe"));
        assert_eq!(other.summary, "Error");
    }

    #[test]
    fn never_echoes_arbitrary_provider_or_payload() {
        for private in [
            r"C:\Users\alice\tool.exe",
            "alice@example.exe",
            "tool.exe --token=abc",
            "a\nb.exe",
        ] {
            let crash = event(
                "Application",
                0,
                "Application Error",
                1000,
                2,
                Some(private),
            );
            assert_eq!(crash.summary, "Application crash");
            let unknown = event("System", 0, private, 41, 2, Some(private));
            assert_eq!(unknown.provider, "System");
            assert_eq!(unknown.summary, "Error");
        }
    }
}
