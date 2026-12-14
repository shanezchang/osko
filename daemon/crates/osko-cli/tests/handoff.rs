use osko_core::db::TelemetryDb;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_osko"));
    cmd.env("OSKO_DATA_DIR", dir);
    cmd
}

#[test]
fn stdio_and_cli_share_offline_projections_without_creating_a_store() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("osko-handoff-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("telemetry.sqlite");
    let run = || -> anyhow::Result<Vec<Value>> {
        let mut child = cli(&dir)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        for message in [
            json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"test","version":"1"},"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"osko_doctor","arguments":{}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"osko_replay","arguments":{"ts":1234}}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"osko_diagnose","arguments":{"from_ts":1200,"to_ts":1500}}}),
        ] {
            writeln!(stdin, "{message}")?;
        }
        drop(stdin);
        let out = child.wait_with_output()?;
        assert!(out.status.success());
        let stdout = String::from_utf8(out.stdout)?;
        assert!(!stdout.contains("osko-handoff-"));
        let frames = stdout
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<Vec<Value>, _>>()?;
        assert_eq!(frames.len(), 4);
        for (id, frame) in frames.iter().enumerate() {
            assert_eq!(frame["id"], id);
        }
        Ok(frames)
    };
    let missing = run()?;
    assert!(!path.exists());
    assert_eq!(
        missing[1]["result"]["structuredContent"]["db_readable"],
        false
    );
    assert_eq!(missing[2]["result"]["isError"], true);
    assert_eq!(missing[3]["result"]["isError"], true);

    drop(TelemetryDb::open_rw(&path)?);
    let original = std::fs::read(&path)?;
    let empty = run()?;
    assert_eq!(empty[1]["result"]["structuredContent"]["db_readable"], true);
    for (index, args) in [
        (2, &["why", "--at", "1234", "--brief", "--json"][..]),
        (
            3,
            &["diagnose", "--from", "1200", "--to", "1500", "--json"][..],
        ),
    ] {
        let out = cli(&dir).args(args).output()?;
        assert!(out.status.success());
        let expected: Value = serde_json::from_slice(&out.stdout)?;
        let result = &empty[index]["result"];
        assert_eq!(result["structuredContent"], expected);
        assert_eq!(
            serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap())?,
            expected
        );
    }
    assert_eq!(empty[3]["result"]["structuredContent"]["unknown_secs"], 300);
    assert_eq!(std::fs::read(path)?, original);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
