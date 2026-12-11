use anyhow::{Context, Result};
use std::path::Path;

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as LocalListener, UnixStream as LocalStream};

#[cfg(windows)]
pub use uds_windows::{UnixListener as LocalListener, UnixStream as LocalStream};

/// Binds a private local domain socket at `sock_path` (Unix domain socket on Unix,
/// native Windows `AF_UNIX` socket on Windows 10 1803+ / Windows 11).
pub fn bind_private_socket(sock_path: &Path) -> Result<LocalListener> {
    if sock_path.exists() {
        std::fs::remove_file(sock_path)
            .with_context(|| format!("failed to remove stale socket {}", sock_path.display()))?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Restrict socket creation mask so there is no TOCTOU permission window before chmod.
        let old_umask = unsafe { libc::umask(0o077) };
        let bind_res = LocalListener::bind(sock_path);
        unsafe { libc::umask(old_umask) };
        let listener = bind_res
            .with_context(|| format!("failed to bind unix socket {}", sock_path.display()))?;
        std::fs::set_permissions(sock_path, std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("failed to chmod socket {}", sock_path.display()))?;
        Ok(listener)
    }

    #[cfg(windows)]
    {
        let listener = LocalListener::bind(sock_path)
            .with_context(|| format!("failed to bind AF_UNIX socket {}", sock_path.display()))?;
        Ok(listener)
    }
}

/// Connects to the local daemon socket at `sock_path`.
pub fn connect_socket(sock_path: &Path) -> std::io::Result<LocalStream> {
    LocalStream::connect(sock_path)
}
