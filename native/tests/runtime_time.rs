use sand_host::script_scene::ScriptScene;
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

#[test]
fn scene_lifecycle_prefers_runtime_update_and_preserves_legacy_fallback() {
    let dir = package(Some(json!(["time.read"])));
    std::fs::write(dir.path().join("scripts/tick.rhai"), r#"
        fn tick(event) {
            if event.input.len() != 0 { throw "unexpected runtime input"; }
            #{"test_time:ambient": unix_seconds() % 256}
        }
        fn legacy(event) {
            #{"test_time:ambient": (event.input.unixSeconds + 1) % 256}
        }
    "#).unwrap();
    std::fs::write(dir.path().join("scene.json"), json!({
        "version": 2, "width": 64, "height": 64, "background": "#000000",
        "ambient": {"field":"test_time:ambient","default":0}
    }).to_string()).unwrap();
    let path = dir.path().join("mod.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["events"]["clock.changed"] = json!({"file":"scripts/tick.rhai","function":"legacy"});
    std::fs::write(&path, manifest.to_string()).unwrap();
    let mut scene = ScriptScene::load(dir.path()).unwrap();
    assert!(scene.runtime_update_at(601).unwrap());
    assert_eq!(scene.ambient(), 89);
    manifest["events"].as_object_mut().unwrap().remove("runtime.update");
    std::fs::write(&path, manifest.to_string()).unwrap();
    scene.try_reload(dir.path()).unwrap();
    assert!(scene.runtime_update_at(601).unwrap());
    assert_eq!(scene.ambient(), 90);
}

#[test]
fn live_dispatch_uses_host_utc_seconds() {
    use sand_host::script_mod::ScriptMod;
    use std::time::{SystemTime, UNIX_EPOCH};

    let dir = package(Some(json!(["time.read"])));
    let script = ScriptMod::load(dir.path()).unwrap();
    let now = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let before = now();
    let writes = script.dispatch("runtime.update", json!({})).unwrap();
    let after = now();
    let utc = writes[0].value.as_i64().unwrap();
    assert!((before..=after).contains(&utc));
    assert_eq!(writes[2].value.as_i64(), Some(utc));
}
