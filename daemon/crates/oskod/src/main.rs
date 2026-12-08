mod collectors;
mod ffi;

use anyhow::{Context, Result};
use collectors::{CollectorEngine, MinuteAccumulator, select_top_groups_for_persistence};
use osko_core::db::{DbStats, TelemetryDb};
use osko_core::incidents::IncidentDetector;
use osko_core::models::{DaemonHealth, IpcRequest, IpcResponse, LiveSnapshot};
use osko_core::paths;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const VERSION: &str = env!("CARGO_PKG_VERSION");

static RUNNING: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
}

fn install_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut once_mode = false;
    let mut custom_dir: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--once" => once_mode = true,
            "--version" | "-V" => {
                println!("oskod {VERSION}");
                return Ok(());
            }
            "--data-dir" => {
                if let Some(next) = args.get(i + 1) {
                    custom_dir = Some(PathBuf::from(next));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let data_dir = custom_dir.unwrap_or_else(paths::data_dir);
    let db_path = data_dir.join("telemetry.sqlite");
    let sock_path = data_dir.join("oskod.sock");

    if once_mode {
        let mut engine = CollectorEngine::new();
        let _ = engine.sample(true);
        std::thread::sleep(Duration::from_millis(800));
        let res = engine.sample(true);
        let summary = serde_json::json!({
            "version": VERSION,
            "host": res.host,
            "coverage": res.coverage,
            "top_groups": res.groups.iter().take(10).collect::<Vec<_>>(),
            "dev_services": res.dev_services.iter().take(10).collect::<Vec<_>>(),
            "self_cpu_pct": res.self_cpu_pct,
            "self_mem_bytes": res.self_mem_bytes,
        });
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }

    install_signal_handlers();
    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("failed to create {}", data_dir.display()))?;

    let mut db = TelemetryDb::open_rw(&db_path)?;

    if sock_path.exists() {
        let _ = std::fs::remove_file(&sock_path);
    }
    let listener = UnixListener::bind(&sock_path)
        .with_context(|| format!("failed to bind unix socket {}", sock_path.display()))?;
    let _ = std::fs::set_permissions(&sock_path, std::fs::Permissions::from_mode(0o600));
    listener
        .set_nonblocking(true)
        .context("failed to set socket nonblocking")?;

    let shared_live: Arc<RwLock<Option<LiveSnapshot>>> = Arc::new(RwLock::new(None));
    let last_client_ts = Arc::new(AtomicI64::new(0));

    let ipc_live = Arc::clone(&shared_live);
    let ipc_client_ts = Arc::clone(&last_client_ts);
    let ipc_thread = std::thread::Builder::new()
        .name("oskod-ipc".into())
        .spawn(move || run_ipc_server(listener, ipc_live, ipc_client_ts))
        .context("failed to spawn IPC thread")?;

    let started_ts = now_unix_ts();
    let self_pid = std::process::id() as i32;
    let db_path_str = db_path.to_string_lossy().into_owned();

    let mut engine = CollectorEngine::new();
    let mut minute_acc = MinuteAccumulator::new();
    let mut detector = IncidentDetector::new();

    // Baseline warmup sample so first published snapshot has valid CPU/IO deltas
    let _ = engine.sample(false);
    std::thread::sleep(Duration::from_millis(600));

    let mut total_samples: u64 = 0;
    let mut last_hot_write_ts: i64 = 0;
    let mut last_stats_ts: i64 = 0;
    let mut last_prune_ts: i64 = started_ts;
    let mut last_rolled_hour: i64 = (started_ts / 3600) * 3600;
    let mut cached_stats: DbStats = db.query_stats();
    let mut recent_incidents = db
        .query_recent_incidents(started_ts - 86_400, 30)
        .unwrap_or_default();
    let mut last_sample_instant = Instant::now();

    while RUNNING.load(Ordering::SeqCst) {
        let tick_start = Instant::now();
        let now_ts = now_unix_ts();
        let client_seen = last_client_ts.load(Ordering::Relaxed);
        let client_active = client_seen > 0 && (now_ts - client_seen) <= 12;
        let target_interval_secs: u64 = if client_active { 2 } else { 5 };

        let dt_secs = last_sample_instant.elapsed().as_secs_f64().max(0.5);
        last_sample_instant = tick_start;

        let res = engine.sample(client_active);
        total_samples += 1;

        // 1. Hot tier persistence (at most once every 5s even if UI polls at 2s)
        if last_hot_write_ts == 0 || (res.host.ts - last_hot_write_ts) >= 5 {
            let top_persist = select_top_groups_for_persistence(&res.groups);
            if let Err(err) = db.write_hot(&res.host, &top_persist) {
                eprintln!("[oskod] write_hot error: {err:#}");
            }
            last_hot_write_ts = res.host.ts;
        }

        // 2. Minute tier rollup
        if let Some((sys_row, app_rows)) = minute_acc.push(&res.host, &res.groups, dt_secs) {
            if let Err(err) = db.write_minute(&sys_row, &app_rows) {
                eprintln!("[oskod] write_minute error: {err:#}");
            }
            cached_stats = db.query_stats();
            last_stats_ts = res.host.ts;
        }

        // 3. Hour tier rollup on hour rollover
        let current_hour = (res.host.ts / 3600) * 3600;
        if current_hour > last_rolled_hour {
            if let Err(err) = db.rollup_hour(last_rolled_hour) {
                eprintln!("[oskod] rollup_hour error: {err:#}");
            }
            last_rolled_hour = current_hour;
        }

        // 4. Incident detection
        let new_incidents = detector.observe(&res.host, &res.groups);
        if !new_incidents.is_empty() {
            for inc in &new_incidents {
                if let Err(err) = db.insert_incident(inc) {
                    eprintln!("[oskod] insert_incident error: {err:#}");
                }
            }
            recent_incidents = db
                .query_recent_incidents(res.host.ts - 86_400, 30)
                .unwrap_or_default();
            cached_stats = db.query_stats();
            last_stats_ts = res.host.ts;
        }

        // 5. Periodic retention prune (every 10 minutes)
        if res.host.ts - last_prune_ts >= 600 {
            if let Err(err) = db.prune(res.host.ts) {
                eprintln!("[oskod] prune error: {err:#}");
            }
            last_prune_ts = res.host.ts;
            cached_stats = db.query_stats();
            last_stats_ts = res.host.ts;
        } else if res.host.ts - last_stats_ts >= 30 {
            cached_stats = db.query_stats();
            last_stats_ts = res.host.ts;
        }

        // 6. Publish latest snapshot to IPC readers
        let health = DaemonHealth {
            pid: self_pid,
            version: VERSION.to_string(),
            started_ts,
            uptime_secs: (res.host.ts - started_ts).max(0) as u64,
            self_cpu_pct: res.self_cpu_pct,
            self_mem_bytes: res.self_mem_bytes,
            sample_interval_secs: target_interval_secs,
            total_samples,
            db_path: db_path_str.clone(),
            db_size_bytes: cached_stats.size_bytes,
            hot_rows: cached_stats.hot_rows,
            minute_rows: cached_stats.minute_rows,
            hour_rows: cached_stats.hour_rows,
            incident_count: cached_stats.incident_count,
        };

        let snapshot = LiveSnapshot {
            hardware: res.hardware,
            host: res.host,
            coverage: res.coverage,
            daemon: health,
            groups: res.groups,
            dev_services: res.dev_services,
            recent_incidents: recent_incidents.clone(),
        };

        if let Ok(mut guard) = shared_live.write() {
            *guard = Some(snapshot);
        }

        // Sleep in small 200ms slices so SIGTERM exits promptly and wakes quickly if client connects
        let deadline = tick_start + Duration::from_secs(target_interval_secs);
        while RUNNING.load(Ordering::SeqCst) && Instant::now() < deadline {
            let now_loop = now_unix_ts();
            let freshly_active = !client_active && (now_loop - last_client_ts.load(Ordering::Relaxed)) <= 5;
            if freshly_active && tick_start.elapsed() >= Duration::from_secs(2) {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(200)));
        }
    }

    // Graceful shutdown: flush active minute bucket & clean socket
    if let Some((sys_row, app_rows)) = minute_acc.flush() {
        let _ = db.write_minute(&sys_row, &app_rows);
    }
    let _ = ipc_thread.join();
    let _ = std::fs::remove_file(&sock_path);
    Ok(())
}

fn run_ipc_server(
    listener: UnixListener,
    shared_live: Arc<RwLock<Option<LiveSnapshot>>>,
    last_client_ts: Arc<AtomicI64>,
) {
    while RUNNING.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _addr)) => {
                handle_client(stream, &shared_live, &last_client_ts);
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn handle_client(
    stream: UnixStream,
    shared_live: &Arc<RwLock<Option<LiveSnapshot>>>,
    last_client_ts: &Arc<AtomicI64>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let Ok(reader_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader_stream);
    let mut writer = stream;

    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }

    let response = match serde_json::from_str::<IpcRequest>(line.trim()) {
        Ok(IpcRequest::Ping) => IpcResponse::Pong {
            pid: std::process::id() as i32,
            version: VERSION.to_string(),
        },
        Ok(IpcRequest::Health) => {
            last_client_ts.store(now_unix_ts(), Ordering::Relaxed);
            match shared_live.read().ok().and_then(|g| g.as_ref().map(|s| s.daemon.clone())) {
                Some(data) => IpcResponse::Health { data },
                None => IpcResponse::Error {
                    message: "daemon warming up".into(),
                },
            }
        }
        Ok(IpcRequest::Live) => {
            last_client_ts.store(now_unix_ts(), Ordering::Relaxed);
            match shared_live.read().ok().and_then(|g| g.clone()) {
                Some(snap) => IpcResponse::Live {
                    data: Box::new(snap),
                },
                None => IpcResponse::Error {
                    message: "daemon warming up".into(),
                },
            }
        }
        Ok(IpcRequest::Cmdlines { pids }) => {
            let mut map = HashMap::new();
            for pid in pids.into_iter().take(64) {
                if let Some(cmd) = ffi::proc_cmdline(pid) {
                    map.insert(pid, cmd);
                }
            }
            IpcResponse::Cmdlines { map }
        }
        Err(err) => IpcResponse::Error {
            message: format!("invalid request: {err}"),
        },
    };

    if let Ok(mut payload) = serde_json::to_string(&response) {
        payload.push('\n');
        let _ = writer.write_all(payload.as_bytes());
        let _ = writer.flush();
    }
}
