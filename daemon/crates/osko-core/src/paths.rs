use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("OSKO_DATA_DIR")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.trim().is_empty()
        {
            return PathBuf::from(local).join("Osko");
        }
        if let Ok(profile) = std::env::var("USERPROFILE")
            && !profile.trim().is_empty()
        {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("Osko");
        }
        std::env::temp_dir().join("Osko")
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Osko");
        }
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/Osko-{uid}"))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("osko");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home).join(".local").join("share").join("osko");
        }
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/Osko-{uid}"))
    }
}

pub fn db_path() -> PathBuf {
    data_dir().join("telemetry.sqlite")
}

pub fn socket_path() -> PathBuf {
    data_dir().join("oskod.sock")
}

pub fn lock_path() -> PathBuf {
    data_dir().join("oskod.lock")
}

/// Returns the default installation root directory (independent of `OSKO_DATA_DIR`).
pub fn install_root_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.trim().is_empty()
        {
            return PathBuf::from(local).join("Osko");
        }
        if let Ok(profile) = std::env::var("USERPROFILE")
            && !profile.trim().is_empty()
        {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("Osko");
        }
        std::env::temp_dir().join("Osko")
    }

    #[cfg(not(target_os = "windows"))]
    {
        data_dir()
    }
}
