#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use osko_core::db::TelemetryDb;
use osko_core::ipc;
use osko_core::models::{
    EnergyLedger, IncidentRecord, IpcRequest, IpcResponse, LiveSnapshot, MemoryGrowthEntry,
    RangeAppSummary, TimelinePoint, WindowTotals,
};
use osko_core::paths;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};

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

#[tauri::command]
fn get_live_snapshot() -> Result<LiveSnapshot, String> {
    match ipc_call(&IpcRequest::Live)? {
        IpcResponse::Live { data } => Ok(*data),
        IpcResponse::Error { message } => Err(message),
        other => Err(format!("Unexpected IPC response: {other:?}")),
    }
}

#[tauri::command]
fn get_timeline(hours: f64, max_points: Option<i64>) -> Result<TimelineBundle, String> {
    let db_path = paths::db_path();
    let db = TelemetryDb::open_ro(&db_path).map_err(|e| format!("DB open failed: {e}"))?;
    let to_ts = now_unix_ts();
    let span_secs = ((hours.clamp(0.1, 24.0 * 30.0)) * 3600.0) as i64;
    let from_ts = to_ts - span_secs;
    let points = db
        .query_timeline(from_ts, to_ts, max_points.unwrap_or(240).clamp(30, 600))
        .map_err(|e| e.to_string())?;
    let totals = db
        .query_window_totals(from_ts, to_ts)
        .map_err(|e| e.to_string())?;
    let top_apps = db
        .query_range_top_apps(from_ts, to_ts, 12)
        .map_err(|e| e.to_string())?;
    Ok(TimelineBundle {
        points,
        totals,
        top_apps,
        from_ts,
        to_ts,
    })
}

#[tauri::command]
fn get_window_apps(from_ts: i64, to_ts: i64, limit: Option<i64>) -> Result<Vec<RangeAppSummary>, String> {
    let db = TelemetryDb::open_ro(&paths::db_path()).map_err(|e| e.to_string())?;
    db.query_range_top_apps(from_ts, to_ts, limit.unwrap_or(15).clamp(1, 50))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_memory_growth(hours: f64, limit: Option<usize>) -> Result<Vec<MemoryGrowthEntry>, String> {
    let db = TelemetryDb::open_ro(&paths::db_path()).map_err(|e| e.to_string())?;
    let to_ts = now_unix_ts();
    let from_ts = to_ts - ((hours.clamp(0.1, 24.0 * 30.0)) * 3600.0) as i64;
    db.query_memory_growth(from_ts, to_ts, limit.unwrap_or(20).clamp(1, 50))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_incidents(hours: f64, limit: Option<i64>) -> Result<Vec<IncidentRecord>, String> {
    let db = TelemetryDb::open_ro(&paths::db_path()).map_err(|e| e.to_string())?;
    let since_ts = now_unix_ts() - ((hours.clamp(1.0, 24.0 * 30.0)) * 3600.0) as i64;
    db.query_recent_incidents(since_ts, limit.unwrap_or(40).clamp(1, 200))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_energy_ledger(days: Option<usize>) -> Result<EnergyLedger, String> {
    let db = TelemetryDb::open_ro(&paths::db_path()).map_err(|e| e.to_string())?;
    db.query_energy_ledger(days.unwrap_or(30).clamp(1, 3650), now_unix_ts())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_cmdlines(pids: Vec<i32>) -> Result<HashMap<i32, String>, String> {
    match ipc_call(&IpcRequest::Cmdlines { pids })? {
        IpcResponse::Cmdlines { map } => Ok(map),
        IpcResponse::Error { message } => Err(message),
        other => Err(format!("Unexpected IPC response: {other:?}")),
    }
}

#[tauri::command]
fn terminate_process(pid: i32, force: bool) -> Result<(), String> {
    if pid <= 4 || pid == std::process::id() as i32 {
        return Err("Refusing to terminate protected or self PID".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = Command::new("taskkill.exe");
        cmd.creation_flags(CREATE_NO_WINDOW);
        if force {
            cmd.arg("/F");
        }
        cmd.args(["/PID", &pid.to_string()]);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("taskkill exited with {}", out.status)
            } else {
                err
            });
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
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
}

#[tauri::command]
fn start_daemon() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let bin = paths::data_dir().join("bin").join("oskod.exe");
        if !bin.is_file() {
            return Err(format!(
                "oskod.exe not found at {}. Run scripts/windows/install-daemon.ps1 first.",
                bin.display()
            ));
        }
        Command::new(&bin)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok("Started oskod".into())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Use LaunchAgent settings on macOS".into())
    }
}

#[tauri::command]
fn stop_daemon() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/F", "/IM", "oskod.exe"])
            .output();
        Ok("Stopped oskod".into())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Use LaunchAgent settings on macOS".into())
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let show_i = MenuItem::with_id(app, "show", "Open Osko", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Osko", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let mut builder = TrayIconBuilder::with_id("osko-tray")
                .menu(&menu)
                .tooltip("Osko — Hardware & Power Telemetry")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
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
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_live_snapshot,
            get_timeline,
            get_window_apps,
            get_memory_growth,
            get_incidents,
            get_energy_ledger,
            get_cmdlines,
            terminate_process,
            start_daemon,
            stop_daemon,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Osko desktop application");
}
