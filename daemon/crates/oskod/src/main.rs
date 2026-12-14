#[cfg(target_os = "macos")]
mod collectors;
#[cfg(target_os = "macos")]
mod ffi;
mod rollup;
#[cfg(target_os = "windows")]
mod win_collectors;

#[cfg(target_os = "macos")]
use collectors as platform;
#[cfg(target_os = "windows")]
use win_collectors as platform;

use anyhow::{Context, Result, bail};
use osko_core::db::profiles::ProfileTracker;
use osko_core::db::{DbStats, TelemetryDb};
use osko_core::incidents::IncidentDetector;
use osko_core::ipc::{LocalListener, LocalStream, bind_private_socket};
use osko_core::models::{DaemonHealth, IpcRequest, IpcResponse, LiveSnapshot};
use osko_core::paths;
use platform::CollectorEngine;
use rollup::{MinuteAccumulator, select_top_groups_for_persistence};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_IPC_REQ_BYTES: usize = 16 * 1024;
const MAX_IPC_CLIENTS: usize = 8;

static RUNNING: AtomicBool = AtomicBool::new(true);

// Publish one immutable Live reply per tick. Readers only hold the lock long
// enough to clone its Arc, never while serializing or waiting for a client.
type SharedLive = Arc<RwLock<Option<Arc<IpcResponse>>>>;

#[cfg(unix)]
extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
}

fn install_signal_handlers() {
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGINT, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handle_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }

    #[cfg(not(unix))]
    {
        let _ = ctrlc::set_handler(|| {
            RUNNING.store(false, Ordering::SeqCst);
        });
    }
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ensure_private_dir(dir: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(dir)
        && meta.file_type().is_symlink()
    {
        bail!("refusing to use symlinked data dir {}", dir.display());
    }
    std::fs::create_dir_all(dir)
        .with_context(|| format!("failed to create {}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("failed to set 0700 permissions on {}", dir.display()))?;
    }
    Ok(())
}

fn acquire_instance_lock(lock_path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .with_context(|| format!("failed to open lock file {}", lock_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(lock_path, std::fs::Permissions::from_mode(0o600));
        let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if ret != 0 {
            let err = std::io::Error::last_os_error();
            bail!(
                "another oskod instance already holds {} ({err})",
                lock_path.display()
            );
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
        };
        use windows_sys::Win32::System::IO::OVERLAPPED;

        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            LockFileEx(
                file.as_raw_handle() as _,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                1,
                0,
                &mut overlapped,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            bail!(
                "another oskod instance already holds {} ({err})",
                lock_path.display()
            );
        }
    }

    Ok(file)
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
            "--help" | "-h" => {
                println!("oskod {VERSION}\nUsage: oskod [--once] [--data-dir <PATH>] [--version]");
                return Ok(());
            }
            "--data-dir" => {
                let Some(next) = args.get(i + 1) else {
                    bail!("--data-dir requires a path argument");
                };
                if next.starts_with('-') {
                    bail!("--data-dir requires a path argument, got '{next}'");
                }
                custom_dir = Some(PathBuf::from(next));
                i += 1;
            }
            other => {
                if let Some(val) = other.strip_prefix("--data-dir=") {
                    if val.trim().is_empty() {
                        bail!("--data-dir= requires a non-empty path");
                    }
                    custom_dir = Some(PathBuf::from(val));
                } else {
                    bail!("unknown option: {other}");
                }
            }
        }
        i += 1;
    }

    let data_dir = custom_dir.unwrap_or_else(paths::data_dir);
    let db_path = data_dir.join("telemetry.sqlite");
    let sock_path = data_dir.join("oskod.sock");
    let lock_path = data_dir.join("oskod.lock");

    if once_mode {
        let mut engine = CollectorEngine::new();
        let _ = engine.sample(true);
        std::thread::sleep(Duration::from_millis(800));
        let res = engine.sample(true);
        let summary = serde_json::json!({
            "version": VERSION,
            "hardware": res.hardware,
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
    ensure_private_dir(&data_dir)?;
    let _instance_lock = acquire_instance_lock(&lock_path)?;

    let mut db = TelemetryDb::open_rw(&db_path)?;
    let listener = bind_private_socket(&sock_path)?;
    listener
        .set_nonblocking(true)
        .context("failed to set socket nonblocking")?;

    let daemon_epoch = Instant::now();
    let shared_live: SharedLive = Arc::new(RwLock::new(None));
    let last_client_ms = Arc::new(AtomicU64::new(0));

    let ipc_live = Arc::clone(&shared_live);
    let ipc_client_ms = Arc::clone(&last_client_ms);
    let ipc_thread = std::thread::Builder::new()
        .name("oskod-ipc".into())
        .spawn(move || run_ipc_server(listener, ipc_live, ipc_client_ms, daemon_epoch))
        .context("failed to spawn IPC thread")?;

    let started_ts = now_unix_ts();
    let self_pid = std::process::id() as i32;
    let db_path_str = db_path.to_string_lossy().into_owned();

    let initial_hour = (started_ts / 3600) * 3600;
    if let Err(err) = db.rollup_pending_hours(initial_hour) {
        eprintln!("[oskod] startup rollup_pending_hours error: {err:#}");
    }

    let mut engine = CollectorEngine::new();
    let mut minute_acc = MinuteAccumulator::new();
    let mut detector = IncidentDetector::new();
    let mut profiles = ProfileTracker::default();
    let mut last_persisted_ts = None;
    let mut write_failures = 0u64;

    // Baseline warmup sample so first published snapshot has valid CPU/IO deltas
    let _ = engine.sample(false);
    std::thread::sleep(Duration::from_millis(600));

    let mut total_samples: u64 = 0;
    let mut last_hot_write: Option<Instant> = None;
    let mut last_stats_refresh = Instant::now();
    let mut last_prune = Instant::now();
    let mut last_rolled_hour: i64 = initial_hour;
    let mut cached_stats: DbStats = db.query_stats();
    let mut updated_incidents = Some(
        db.query_recent_incidents(started_ts - 86_400, 30)
            .unwrap_or_default(),
    );
    let mut recent = db.recent_coverage(started_ts).ok();
    let mut last_sample_instant = Instant::now();

    while RUNNING.load(Ordering::SeqCst) {
        let tick_start = Instant::now();
        let now_mono_ms = daemon_epoch.elapsed().as_millis() as u64;
        let client_seen_ms = last_client_ms.load(Ordering::Relaxed);
        let client_active =
            client_seen_ms > 0 && now_mono_ms.saturating_sub(client_seen_ms) <= 12_000;
        let target_interval_secs: u64 = if client_active { 2 } else { 5 };

        let elapsed = tick_start.duration_since(last_sample_instant).as_secs_f64();
        last_sample_instant = tick_start;
        // First sample and long pauses do not describe the unobserved interval.
        let dt_secs = if total_samples == 0 || elapsed > 10.0 { 0.0 } else { elapsed };
        let res = engine.sample(client_active);
        total_samples += 1;

        let due_apps = last_hot_write.is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
        let top_groups = select_top_groups_for_persistence(&res.groups);
        let hot_groups = if due_apps { top_groups.as_slice() } else { &[] };
        match db.write_hot_with_interval(&res.host, hot_groups, dt_secs) {
            Ok(()) => {
                last_persisted_ts = Some(res.host.ts);
                if due_apps {
                    last_hot_write = Some(tick_start);
                }
            }
            Err(err) => {
                write_failures += 1;
                eprintln!("[oskod] write_hot error: {err:#}");
            }
        }
        if let Err(err) = profiles.observe(&mut db, res.host.ts, dt_secs, &res.groups, &res.dev_services) {
            write_failures += 1;
            eprintln!("[oskod] profile write error: {err:#}");
        }

        if let Some((sys_row, app_rows)) = minute_acc.push(&res.host, &top_groups, dt_secs) {
            if let Err(err) = db.write_minute(&sys_row, &app_rows) {
                write_failures += 1;
                eprintln!("[oskod] write_minute error: {err:#}");
            }
            recent = db.recent_coverage(res.host.ts).ok();
            if let Err(err) = db.finish_captures(res.host.ts) {
                write_failures += 1;
                eprintln!("[oskod] close capture error: {err:#}");
            }
            cached_stats = db.query_stats();
            last_stats_refresh = tick_start;
        }

        let current_hour = (res.host.ts / 3600) * 3600;
        if current_hour > last_rolled_hour {
            match db.rollup_pending_hours(current_hour) {
                Ok(_) => last_rolled_hour = current_hour,
                Err(err) => {
                    write_failures += 1;
                    eprintln!("[oskod] rollup_pending_hours error: {err:#}");
                }
            }
        }

        let new_incidents = detector.observe(&res.host, &res.groups);
        if !new_incidents.is_empty() {
            for inc in &new_incidents {
                if let Err(err) = record_incident(&mut db, inc) {
                    write_failures += 1;
                    eprintln!("[oskod] incident write error: {err:#}");
                }
            }
            updated_incidents = Some(
                db.query_recent_incidents(res.host.ts - 86_400, 30)
                    .unwrap_or_default(),
            );
            cached_stats = db.query_stats();
            last_stats_refresh = tick_start;
        }

        if last_prune.elapsed() >= Duration::from_secs(600) {
            if let Err(err) = db.finish_captures(res.host.ts).and_then(|()| db.prune(res.host.ts)) {
                write_failures += 1;
                eprintln!("[oskod] prune error: {err:#}");
            }
            last_prune = tick_start;
            cached_stats = db.query_stats();
            last_stats_refresh = tick_start;
        } else if last_stats_refresh.elapsed() >= Duration::from_secs(30) {
            cached_stats = db.query_stats();
            last_stats_refresh = tick_start;
        }

        let health = DaemonHealth {
            pid: self_pid,
            version: VERSION.to_string(),
            started_ts,
            uptime_secs: daemon_epoch.elapsed().as_secs(),
            self_cpu_pct: res.self_cpu_pct,
            self_mem_bytes: res.self_mem_bytes,
            sample_interval_secs: target_interval_secs,
            total_samples,
            last_persisted_ts,
            write_failures,
            recent,
            db_path: db_path_str.clone(),
            db_size_bytes: cached_stats.size_bytes,
            hot_rows: cached_stats.hot_rows,
            minute_rows: cached_stats.minute_rows,
            hour_rows: cached_stats.hour_rows,
            incident_count: cached_stats.incident_count,
        };

        let mut snapshot = Box::new(LiveSnapshot {
            hardware: res.hardware,
            host: res.host,
            coverage: res.coverage,
            daemon: health,
            groups: res.groups,
            dev_services: res.dev_services,
            recent_incidents: Vec::new(),
        });

        if let Ok(mut guard) = shared_live.write() {
            // Move unchanged incidents on idle ticks. Only a reader still
            // streaming the previous snapshot needs its own copy.
            if let Some(fresh) = updated_incidents.take() {
                snapshot.recent_incidents = fresh;
            } else if let Some(IpcResponse::Live { data }) = guard.as_mut().and_then(Arc::get_mut) {
                snapshot.recent_incidents = std::mem::take(&mut data.recent_incidents);
            } else if let Some(IpcResponse::Live { data }) = guard.as_deref() {
                snapshot.recent_incidents = data.recent_incidents.clone();
            }
            let previous = guard.replace(Arc::new(IpcResponse::Live { data: snapshot }));
            drop(guard);
            drop(previous);
        }

        let deadline = tick_start + Duration::from_secs(target_interval_secs);
        while RUNNING.load(Ordering::SeqCst) && Instant::now() < deadline {
            let loop_ms = daemon_epoch.elapsed().as_millis() as u64;
            let seen_ms = last_client_ms.load(Ordering::Relaxed);
            let freshly_active =
                !client_active && seen_ms > 0 && loop_ms.saturating_sub(seen_ms) <= 5_000;
            if freshly_active && tick_start.elapsed() >= Duration::from_secs(2) {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(200)));
        }
    }

    if let Some((sys_row, app_rows)) = minute_acc.flush()
        && let Err(err) = db.write_minute(&sys_row, &app_rows)
    {
        eprintln!("[oskod] final minute write error: {err:#}");
    }
    if let Err(err) = profiles.flush(&mut db) {
        eprintln!("[oskod] final profile write error: {err:#}");
    }
    for inc in detector.flush_active() {
        if let Err(err) = record_incident(&mut db, &inc) {
            eprintln!("[oskod] final incident write error: {err:#}");
        }
    }
    let _ = ipc_thread.join();
    let _ = std::fs::remove_file(&sock_path);
    Ok(())
}

fn record_incident(db: &mut TelemetryDb, inc: &osko_core::models::IncidentRecord) -> Result<()> {
    let id = db.insert_incident(inc)?;
    if inc.severity == "critical" {
        let mut recorded = inc.clone();
        recorded.id = id;
        db.preserve_incident(&recorded)?;
    }
    Ok(())
}

struct ActiveClientGuard(Arc<AtomicUsize>);

impl Drop for ActiveClientGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn run_ipc_server(
    listener: LocalListener,
    shared_live: SharedLive,
    last_client_ms: Arc<AtomicU64>,
    daemon_epoch: Instant,
) {
    let active_clients = Arc::new(AtomicUsize::new(0));
    while RUNNING.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _addr)) => {
                let prev = active_clients.fetch_add(1, Ordering::AcqRel);
                if prev >= MAX_IPC_CLIENTS {
                    active_clients.fetch_sub(1, Ordering::AcqRel);
                    let mut busy_stream = stream;
                    let _ = busy_stream.set_write_timeout(Some(Duration::from_millis(200)));
                    let _ = busy_stream.write_all(
                        b"{\"status\":\"error\",\"message\":\"too many concurrent IPC clients\"}\n",
                    );
                    continue;
                }
                let guard = ActiveClientGuard(Arc::clone(&active_clients));
                let live = Arc::clone(&shared_live);
                let client_ms = Arc::clone(&last_client_ms);
                let _ = std::thread::Builder::new()
                    .name("oskod-ipc-worker".into())
                    .spawn(move || {
                        let _guard = guard;
                        handle_client(stream, &live, &client_ms, daemon_epoch);
                    });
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

fn read_bounded_line(stream: LocalStream, max_bytes: usize) -> std::io::Result<Option<String>> {
    let mut reader = BufReader::new(stream.take((max_bytes + 1) as u64));
    let mut buf = Vec::with_capacity(256);
    let n = reader.read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "request line exceeds maximum length",
        ));
    }
    let line = String::from_utf8(buf).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "request is not valid UTF-8")
    })?;
    Ok(Some(line))
}

fn handle_client(
    stream: LocalStream,
    shared_live: &SharedLive,
    last_client_ms: &Arc<AtomicU64>,
    daemon_epoch: Instant,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let Ok(reader_stream) = stream.try_clone() else {
        return;
    };
    let writer = stream;

    let response = match read_bounded_line(reader_stream, MAX_IPC_REQ_BYTES) {
        Ok(None) => return,
        Ok(Some(line)) if line.trim().is_empty() => return,
        Err(err) => IpcResponse::Error {
            message: format!("invalid request: {err}"),
        },
        Ok(Some(line)) => match serde_json::from_str::<IpcRequest>(line.trim()) {
            Ok(IpcRequest::Ping) => IpcResponse::Pong {
                pid: std::process::id() as i32,
                version: VERSION.to_string(),
            },
            Ok(IpcRequest::Shutdown) => {
                RUNNING.store(false, Ordering::SeqCst);
                IpcResponse::Pong {
                    pid: std::process::id() as i32,
                    version: VERSION.to_string(),
                }
            }
            Ok(request @ (IpcRequest::Health | IpcRequest::Probe | IpcRequest::Live)) => {
                let reply = snapshot_reply(request, shared_live, last_client_ms, daemon_epoch);
                return write_reply(writer, &reply);
            }
            Ok(IpcRequest::Cmdlines { pids }) => {
                let mut map = HashMap::new();
                for pid in pids.into_iter().take(64) {
                    if let Some(cmd) = platform::proc_cmdline(pid) {
                        map.insert(pid, cmd);
                    }
                }
                IpcResponse::Cmdlines { map }
            }
            Err(err) => IpcResponse::Error {
                message: format!("invalid request: {err}"),
            },
        },
    };

    write_reply(writer, &response);
}

fn snapshot_reply(
    request: IpcRequest,
    shared_live: &SharedLive,
    last_client_ms: &AtomicU64,
    daemon_epoch: Instant,
) -> Arc<IpcResponse> {
    if !matches!(request, IpcRequest::Probe) {
        last_client_ms.store(
            (daemon_epoch.elapsed().as_millis() as u64).max(1),
            Ordering::Relaxed,
        );
    }
    if let Some(reply) = shared_live.read().ok().and_then(|g| g.clone())
        && let IpcResponse::Live { data } = reply.as_ref()
    {
        if matches!(request, IpcRequest::Live) {
            return reply;
        }
        return Arc::new(IpcResponse::Health {
            data: data.daemon.clone(),
        });
    }
    Arc::new(IpcResponse::Error {
        message: "daemon warming up".into(),
    })
}

fn write_reply(stream: impl Write, response: &IpcResponse) {
    let mut writer = BufWriter::new(stream);
    if serde_json::to_writer(&mut writer, response).is_ok() {
        let _ = writer.write_all(b"\n");
        let _ = writer.flush();
    }
}

#[test]
fn probe_does_not_activate_sampling_even_during_warmup() {
    let shared = SharedLive::default();
    let epoch = Instant::now();
    for request in [IpcRequest::Probe, IpcRequest::Health, IpcRequest::Live] {
        let active = !matches!(request, IpcRequest::Probe);
        let seen = AtomicU64::new(0);
        let reply = snapshot_reply(request, &shared, &seen, epoch);
        assert_eq!(seen.load(Ordering::Relaxed) != 0, active);
        let mut wire = Vec::new();
        write_reply(&mut wire, &reply);
        assert_eq!(wire.last(), Some(&b'\n'));
        assert!(matches!(serde_json::from_slice::<IpcResponse>(&wire),
            Ok(IpcResponse::Error { message }) if message == "daemon warming up"));
    }
}
