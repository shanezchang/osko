use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("OSKO_DATA_DIR")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Osko");
    }
    PathBuf::from("/tmp/Osko")
}

pub fn db_path() -> PathBuf {
    data_dir().join("telemetry.sqlite")
}

pub fn socket_path() -> PathBuf {
    data_dir().join("oskod.sock")
}
