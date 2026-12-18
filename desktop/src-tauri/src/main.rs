#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod events;

use osko_core::db::diagnostics::Diagnosis;
use osko_core::db::doctor::Doctor;
use osko_core::db::profiles::Profile;
use osko_core::db::recorder::{Episode, Replay};
use osko_core::db::TelemetryDb;
use osko_core::ipc;
use osko_core::models::{
    EnergyLedger, IpcRequest, IpcResponse, LiveSnapshot, MemoryGrowthEntry,
    RangeAppSummary, TimelinePoint, WindowTotals,
};
use osko_core::paths;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

#[derive(Debug, Serialize)]
struct TimelineBundle {
    points: Vec<TimelinePoint>,
    totals: WindowTotals,
    top_apps: Vec<RangeAppSummary>,
    from_ts: i64,
    to_ts: i64,
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ipc_call(req: &IpcRequest) -> Result<IpcResponse, String> {
    let sock = paths::socket_path();
    let mut stream = ipc::connect_socket(&sock).map_err(|e| {
        format!(
            "Unable to connect to oskod ({}): {e}. Start the background daemon first.",
            sock.display()
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut payload = serde_json::to_string(req).map_err(|e| e.to_string())?;
    payload.push('\n');
    stream.write_all(payload.as_bytes()).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    if line.trim().is_empty() {
        return Err("Empty response from oskod".into());
    }
    serde_json::from_str::<IpcResponse>(line.trim()).map_err(|e| e.to_string())
}

async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "Background task failed".to_string())?
}

#[tauri::command]
async fn get_live_snapshot() -> Result<LiveSnapshot, String> {
    run_blocking(|| match ipc_call(&IpcRequest::Live)? {
        IpcResponse::Live { data } => Ok(*data),
        IpcResponse::Error { message } => Err(message),
        other => Err(format!("Unexpected IPC response: {other:?}")),
    })
    .await
}

// SQLite and worker errors may contain local paths or SQL. Do not expose these to the webview.
fn history_error(_: anyhow::Error) -> String {
    "Unable to read local history".into()
}

// Reuse one read-only WAL connection across polling calls instead of reopening
// the database and reparsing schema on every tick.
struct ReadDb(Arc<Mutex<Option<(PathBuf, TelemetryDb)>>>);

impl ReadDb {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }

    async fn query<T, F>(&self, f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&TelemetryDb) -> anyhow::Result<T> + Send + 'static,
    {
        let slot = Arc::clone(&self.0);
        run_blocking(move || {
            let path = paths::db_path();
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            let reopen = guard.as_ref().is_none_or(|(p, _)| *p != path);
            if reopen {
                let db = TelemetryDb::open_ro(&path).map_err(history_error)?;
                *guard = Some((path, db));
            }
            let db = &guard.as_ref().expect("db just initialized").1;
            match f(db) {
                Ok(value) => Ok(value),
                Err(err) => {
                    // Drop the cached handle on failure so the next call reopens cleanly.
                    *guard = None;
                    Err(history_error(err))
                }
            }
        })
        .await
    }
}

#[tauri::command]
fn get_window_state(window: tauri::WebviewWindow) -> (bool, bool) {
    let visible = window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false);
    let focused = window.is_focused().unwrap_or(true);
    (visible, focused)
}

#[tauri::command]
async fn get_timeline(
    db: tauri::State<'_, ReadDb>,
    hours: f64,
    max_points: Option<i64>,
) -> Result<TimelineBundle, String> {
    db.query(move |db| {
        let to_ts = now_unix_ts();
        let span_secs = ((hours.clamp(0.1, 24.0 * 30.0)) * 3600.0) as i64;
        let from_ts = to_ts - span_secs;
        let points = db.query_timeline(from_ts, to_ts, max_points.unwrap_or(240).clamp(30, 600))?;
        let totals = db.query_window_totals(from_ts, to_ts)?;
        let top_apps = db.query_range_top_apps(from_ts, to_ts, 12)?;
        Ok(TimelineBundle {
            points,
            totals,
            top_apps,
            from_ts,
            to_ts,
        })
    })
    .await
}

#[derive(Debug, Serialize)]
struct WindowSummary {
    apps: Vec<RangeAppSummary>,
    totals: WindowTotals,
    from_ts: i64,
    to_ts: i64,
}

fn validate_window(from_ts: i64, to_ts: i64) -> Result<(), String> {
    osko_core::db::diagnostics::validate_range(from_ts, to_ts).map_err(|e| e.to_string())
}

#[tauri::command]
async fn diagnose(
    db: tauri::State<'_, ReadDb>,
    from_ts: i64,
    to_ts: i64,
) -> Result<Diagnosis, String> {
    validate_window(from_ts, to_ts)?;
    db.query(move |db| db.diagnose(from_ts, to_ts)).await
}

#[tauri::command]
async fn doctor() -> Result<Doctor, String> {
    run_blocking(|| Ok(osko_core::db::doctor::doctor())).await
}

#[tauri::command]
async fn get_window_summary(
    db: tauri::State<'_, ReadDb>,
    from_ts: i64,
    to_ts: i64,
    limit: Option<i64>,
) -> Result<WindowSummary, String> {
    validate_window(from_ts, to_ts)?;
    db.query(move |db| {
        let totals = db.query_window_totals(from_ts, to_ts)?;
        // The brush spans [from_ts, to_ts). Totals need the ending boundary,
        // whereas the app tables use inclusive BETWEEN on bucket starts.
        let apps = db.query_range_top_apps(from_ts, to_ts - 1, limit.unwrap_or(15).clamp(1, 50))?;
        Ok(WindowSummary { apps, totals, from_ts, to_ts })
    })
    .await
}

#[tauri::command]
async fn get_memory_growth(
    db: tauri::State<'_, ReadDb>,
    hours: f64,
    limit: Option<usize>,
) -> Result<Vec<MemoryGrowthEntry>, String> {
    db.query(move |db| {
        let to_ts = now_unix_ts();
        let from_ts = to_ts - ((hours.clamp(0.1, 24.0 * 30.0)) * 3600.0) as i64;
        db.query_memory_growth(from_ts, to_ts, limit.unwrap_or(20).clamp(1, 50))
    })
    .await
}

#[tauri::command]
async fn get_energy_ledger(
    db: tauri::State<'_, ReadDb>,
    days: Option<usize>,
) -> Result<EnergyLedger, String> {
    db.query(move |db| db.query_energy_ledger(days.unwrap_or(30).clamp(1, 3650), now_unix_ts()))
        .await
}

#[tauri::command]
async fn get_profiles(db: tauri::State<'_, ReadDb>, days: i64) -> Result<Vec<Profile>, String> {
    db.query(move |db| {
        let now = now_unix_ts();
        db.query_profiles(now - days.clamp(1, 365) * 86400, now)
    })
    .await
}

#[tauri::command]
async fn get_episodes(db: tauri::State<'_, ReadDb>, days: i64) -> Result<Vec<Episode>, String> {
    db.query(move |db| {
        let now = now_unix_ts();
        db.query_episodes(now - days.clamp(1, 365) * 86400, now)
    })
    .await
}

#[tauri::command]
async fn replay_at(db: tauri::State<'_, ReadDb>, ts: i64) -> Result<Replay, String> {
    if !(0..=now_unix_ts()).contains(&ts) {
        return Err("Choose a time in the past".into());
    }
    db.query(move |db| db.replay_at(ts)).await
}

#[tauri::command]
async fn mark_recent(note: String) -> Result<i64, String> {
    run_blocking(move || {
        let now = now_unix_ts();
        osko_core::db::recorder::save_bookmark(&paths::db_path(), now, &note)
            .map_err(history_error)?;
        Ok(now)
    })
    .await
}

#[tauri::command]
async fn get_cmdlines(pids: Vec<i32>) -> Result<HashMap<i32, String>, String> {
    run_blocking(move || match ipc_call(&IpcRequest::Cmdlines { pids })? {
        IpcResponse::Cmdlines { map } => Ok(map),
        IpcResponse::Error { message } => Err(message),
        other => Err(format!("Unexpected IPC response: {other:?}")),
    })
    .await
}

#[cfg(target_os = "windows")]
const PROTECTED_SYSTEM_EXES: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "winlogon.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "explorer.exe",
    "oskod.exe",
    "oskoapp.exe",
];

#[cfg(target_os = "windows")]
fn terminate_process_verified_windows(pid: i32, expected_started_us: u64) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        QueryFullProcessImageNameW, TerminateProcess,
    };

    if let Ok(IpcResponse::Pong { pid: daemon_pid, .. }) = ipc_call(&IpcRequest::Ping)
        && pid == daemon_pid
    {
        return Err("Refusing to terminate active oskod daemon from process list".into());
    }

    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
            0,
            pid as u32,
        )
    };
    if handle.is_null() {
        return Err(format!(
            "Failed to open PID {pid}: {}",
            std::io::Error::last_os_error()
        ));
    }

    struct HandleGuard(*mut std::ffi::c_void);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    let _guard = HandleGuard(handle);

    // 1. Verify process image path is not a protected Windows system or Osko process.
    let mut path_buf = [0u16; 1024];
    let mut path_len = path_buf.len() as u32;
    let name_ok = unsafe {
        QueryFullProcessImageNameW(handle, 0, path_buf.as_mut_ptr(), &mut path_len) != 0
    };
    if name_ok && path_len > 0 {
        let full_path = String::from_utf16_lossy(&path_buf[..path_len as usize]);
        let lower = full_path.to_ascii_lowercase();
        let file_name = lower.rsplit('\\').next().unwrap_or(&lower);
        if lower.starts_with(r"c:\windows\system32\")
            || lower.starts_with(r"c:\windows\syswow64\")
            || PROTECTED_SYSTEM_EXES.contains(&file_name)
        {
            return Err(format!("Refusing to terminate protected process: {file_name}"));
        }
    }

    // 2. Verify process creation timestamp against snapshot to prevent PID-reuse mis-kills.
    if expected_started_us > 0 {
        let mut create_ft: FILETIME = unsafe { std::mem::zeroed() };
        let mut exit_ft: FILETIME = unsafe { std::mem::zeroed() };
        let mut kernel_ft: FILETIME = unsafe { std::mem::zeroed() };
        let mut user_ft: FILETIME = unsafe { std::mem::zeroed() };
        let times_ok = unsafe {
            GetProcessTimes(
                handle,
                &mut create_ft,
                &mut exit_ft,
                &mut kernel_ft,
                &mut user_ft,
            ) != 0
        };
        if !times_ok {
            return Err(format!("Unable to verify start time for PID {pid}"));
        }
        let ticks = ((create_ft.dwHighDateTime as u64) << 32) | (create_ft.dwLowDateTime as u64);
        // Windows FILETIME epoch (1601-01-01) to Unix epoch (1970-01-01) offset in 100ns ticks.
        const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
        let actual_started_us = ticks.saturating_sub(EPOCH_DIFF_100NS) / 10;
        let diff_us = actual_started_us.abs_diff(expected_started_us);
        // Allow up to 2.5s slack for second-granularity rounding from sysinfo.
        if diff_us > 2_500_000 {
            return Err(format!(
                "PID {pid} identity changed (process exited or PID reused); aborting"
            ));
        }
    }

    // 3. Terminate through the exact verified handle (no TOCTOU race).
    let term_ok = unsafe { TerminateProcess(handle, 1) != 0 };
    if !term_ok {
        return Err(format!(
            "TerminateProcess failed for PID {pid}: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[tauri::command]
async fn terminate_process(pid: i32, started_us: Option<u64>, force: bool) -> Result<(), String> {
    run_blocking(move || {
        if pid <= 4 || pid == std::process::id() as i32 {
            return Err("Refusing to terminate protected or self PID".into());
        }
        #[cfg(target_os = "windows")]
        {
            let _ = force;
            terminate_process_verified_windows(pid, started_us.unwrap_or(0))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = started_us;
            let sig = if force { "-KILL" } else { "-TERM" };
            let out = Command::new("kill")
                .args([sig, &pid.to_string()])
                .output()
                .map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            Ok(())
        }
    })
    .await
}

#[tauri::command]
async fn start_daemon() -> Result<String, String> {
    run_blocking(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut candidates = Vec::new();
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                candidates.push(dir.join("bin").join("oskod.exe"));
                candidates.push(dir.join("oskod.exe"));
            }
            // Never launch a different, installed collector against an isolated preview database.
            if paths::data_dir() == paths::install_root_dir() {
                candidates.push(paths::install_root_dir().join("bin").join("oskod.exe"));
            }

            let Some(bin) = candidates.into_iter().find(|p| p.is_file()) else {
                return Err("Collector not found. Restart the preview launcher or install the matching daemon.".into());
            };
            Command::new(&bin)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok(format!("Started oskod ({})", bin.display()))
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err("Use LaunchAgent settings on macOS".into())
        }
    })
    .await
}

#[tauri::command]
async fn stop_daemon() -> Result<String, String> {
    run_blocking(|| {
        match ipc_call(&IpcRequest::Shutdown) {
            Ok(IpcResponse::Pong { pid, .. }) => {
                // Wait briefly for graceful flush & socket removal
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(150));
                    if ipc_call(&IpcRequest::Ping).is_err() {
                        return Ok(format!("Gracefully stopped oskod (#{pid})"));
                    }
                }
                Err(format!("oskod (#{pid}) did not exit within timeout"))
            }
            Ok(IpcResponse::Error { message }) => Err(message),
            Ok(other) => Err(format!("Unexpected shutdown response: {other:?}")),
            Err(e) => Err(format!("Unable to reach oskod for graceful stop: {e}")),
        }
    })
    .await
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.emit("osko-visibility", true);
        let _ = win.emit("osko-focus", true);
        let _ = win.set_focus();
    }
}

fn main() {
    let start_hidden = std::env::args().any(|a| a == "--hidden" || a == "--minimized");
    tauri::Builder::default()
        .manage(ReadDb::new())
        .setup(move |app| {
            let is_preview = std::env::var_os("OSKO_PREVIEW").is_some();
            if let Some(window) = app.get_webview_window("main") {
                if is_preview {
                    window.set_title(concat!("Osko ", env!("CARGO_PKG_VERSION"), " · Preview"))?;
                } else if start_hidden {
                    let _ = window.hide();
                    let _ = window.emit("osko-visibility", false);
                }
            }
            let show_i = MenuItem::with_id(app, "show", "Open Osko", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Osko", true, None::<&str>)?;
            let mark_i = MenuItem::with_id(app, "mark", "Record last 5 min / 记录刚才", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &mark_i, &quit_i])?;

            let mut builder = TrayIconBuilder::with_id("osko-tray")
                .menu(&menu)
                .tooltip("Osko — Hardware & Power Telemetry")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "mark" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let result = mark_recent(String::new()).await;
                            show_main_window(&handle);
                            let _ = handle.emit("osko-bookmark", result);
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
            let _ = builder.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if std::env::var_os("OSKO_PREVIEW").is_some() {
                    window.app_handle().exit(0);
                } else if window.hide().is_ok() {
                    let _ = window.emit("osko-visibility", false);
                    api.prevent_close();
                }
            } else if let WindowEvent::Resized(_) = event {
                let visible = window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false);
                let _ = window.emit("osko-visibility", visible);
            } else if let WindowEvent::Focused(focused) = event {
                let _ = window.emit("osko-focus", *focused);
            }
        })
        .invoke_handler(tauri::generate_handler![
            events::get_system_events,
            get_window_state,
            get_profiles,
            get_episodes,
            replay_at,
            mark_recent,
            get_live_snapshot,
            get_timeline,
            get_window_summary,
            diagnose,
            doctor,
            get_memory_growth,
            get_energy_ledger,
            get_cmdlines,
            terminate_process,
            start_daemon,
            stop_daemon,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Osko desktop application");
}
