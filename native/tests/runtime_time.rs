use serde_json::{json, Value};
use std::process::Command;

fn package(capabilities: Option<Value>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut manifest = json!({
        "version": 2, "id": "test_time",
        "events": {"runtime.update": {"file":"scripts/tick.rhai","function":"tick"}}
    });
    if let Some(capabilities) = capabilities {
        manifest["capabilities"] = capabilities;
    }
    std::fs::write(dir.path().join("mod.json"), manifest.to_string()).unwrap();
    std::fs::create_dir(dir.path().join("scripts")).unwrap();
    std::fs::write(dir.path().join("scripts/tick.rhai"), r#"
        fn read_time() { unix_seconds() }
        fn tick(event) {
            #{
                "test_time:first": unix_seconds(),
                "test_time:second": read_time(),
                "test_time:input_size": event.input.len()
            }
        }
    "#).unwrap();
    dir
}

#[test]
fn injected_time_is_stable_inside_the_dispatch_and_is_not_event_input() {
    let dir = package(Some(json!(["time.read"])));
    for (input, supplied, expected_size) in [(None, -1_i64, 0), (Some(r#"{"marker":5}"#), 1_798_000_000, 1)] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sand-host"));
        command.arg("--mod-event").arg(dir.path()).arg("runtime.update");
        if let Some(input) = input {
            command.arg(input);
        }
        let output = command.args(["--at-unix", &supplied.to_string()]).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let writes: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(writes, json!([
            {"key":"test_time:first","value":supplied},
            {"key":"test_time:input_size","value":expected_size},
            {"key":"test_time:second","value":supplied}
        ]));
    }
}

#[test]
fn capability_is_explicit_and_unknown_capabilities_are_rejected_on_load() {
    let dir = package(None);
    let output = Command::new(env!("CARGO_BIN_EXE_sand-host"))
        .arg("--mod-event").arg(dir.path()).arg("runtime.update").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Function not found: unix_seconds"));

    let invalid = package(Some(json!(["time.write"])));
    let output = Command::new(env!("CARGO_BIN_EXE_sand-host"))
        .arg("--mod-event").arg(invalid.path()).arg("unused.event").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown capability time.write"));
}
