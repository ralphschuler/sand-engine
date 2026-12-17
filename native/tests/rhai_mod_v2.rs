use sand_host::script_mod::ScriptMod;
use serde_json::json;
use std::fs;

fn setup(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("scripts")).unwrap();
    fs::write(
        dir.path().join("mod.json"),
        r#"{
      "version": 2, "id": "testmod",
      "events": {
        "menu.action": { "file": "scripts/actions.rhai", "function": "change" },
        "clock.changed": { "file": "scripts/actions.rhai", "function": "clock" }
      }
    }"#,
    )
    .unwrap();
    fs::write(dir.path().join("scripts/actions.rhai"), source).unwrap();
    dir
}

#[test]
fn own_handlers_transform_typed_events_without_rust_actions() {
    let dir = setup(
        r#"
      fn change(event) { #{ "testmod:caption": event.input.label + "!" } }
      fn clock(event) { #{ "testmod:minute": event.input.minute + 1 } }
    "#,
    );
    let mut m = ScriptMod::load(dir.path()).unwrap();
    assert_eq!(
        m.dispatch("menu.action", json!({"label": "hello"}))
            .unwrap()[0]
            .value,
        json!("hello!")
    );
    assert_eq!(
        m.dispatch("clock.changed", json!({"minute": 41})).unwrap()[0].value,
        json!(42)
    );
    assert!(m.dispatch("world.changed", json!({})).unwrap().is_empty());
    let path = dir.path().join("scripts/actions.rhai");
    fs::write(&path, "fn change( {").unwrap();
    assert!(m.try_reload(dir.path()).is_err());
    assert_eq!(
        m.dispatch("menu.action", json!({"label": "still here"}))
            .unwrap()[0]
            .value,
        json!("still here!")
    );
    fs::write(
        &path,
        r#"fn change(event) { #{ "testmod:caption": "new" } } fn clock(event) { #{} }"#,
    )
    .unwrap();
    m.try_reload(dir.path()).unwrap();
    assert_eq!(
        m.dispatch("menu.action", json!({})).unwrap()[0].value,
        json!("new")
    );
}

#[test]
fn runtime_rejects_foreign_writes_loops_and_file_imports() {
    let dir = setup(
        r#"
      fn change(event) { #{ "other:setting": true } }
      fn clock(event) { loop { } }
    "#,
    );
    let m = ScriptMod::load(dir.path()).unwrap();
    assert!(m.dispatch("menu.action", json!({})).is_err());
    assert!(m.dispatch("clock.changed", json!({})).is_err());
    fs::write(
        dir.path().join("scripts/actions.rhai"),
        r#"
      fn change(event) { import "/tmp/hardcoded" as foreign; #{} }
      fn clock(event) { #{} }
    "#,
    )
    .unwrap();
    assert!(ScriptMod::load(dir.path()).is_err());
}

#[test]
fn runtime_refuses_symlink_and_path_traversal() {
    let dir = setup("fn change(event) { #{} } fn clock(event) { #{} }");
    let manifest = dir.path().join("mod.json");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        text.replace("scripts/actions.rhai", "../escape.rhai"),
    )
    .unwrap();
    assert!(ScriptMod::load(dir.path()).is_err());
    #[cfg(unix)]
    {
        fs::write(&manifest, text).unwrap();
        let other = tempfile::tempdir().unwrap();
        let script = other.path().join("other.rhai");
        fs::write(&script, "fn change(event) { #{} } fn clock(event) { #{} }").unwrap();
        let path = dir.path().join("scripts/actions.rhai");
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(script, path).unwrap();
        assert!(ScriptMod::load(dir.path()).is_err());
    }
}

#[test]
fn cli_runs_mod_and_keeps_caller_in_control_of_state() {
    let dir = setup(
        r#"
      fn change(event) { #{ "testmod:caption": event.input.item } }
      fn clock(event) { #{} }
    "#,
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_sand-host"))
        .arg("--mod-event")
        .arg(dir.path())
        .arg("menu.action")
        .arg(r#"{"item":"Water"}"#)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(),
        json!([{"key":"testmod:caption","value":"Water"}])
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn editable_json_settings_are_injected_and_watched_without_script_file_access() {
    let dir = setup(
        r#"
      fn change(event) { #{ "testmod:caption": event.settings.label } }
      fn clock(event) { #{} }
    "#,
    );
    let path = dir.path().join("mod.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["settings"] = json!("settings.json");
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    fs::write(dir.path().join("settings.json"), r#"{"label":"Erkner"}"#).unwrap();
    let mut m = ScriptMod::load(dir.path()).unwrap();
    assert_eq!(
        m.dispatch("menu.action", json!({})).unwrap()[0].value,
        json!("Erkner")
    );
    fs::write(
        dir.path().join("settings.json"),
        r#"{"label":"local preview"}"#,
    )
    .unwrap();
    m.try_reload(dir.path()).unwrap();
    assert_eq!(
        m.dispatch("menu.action", json!({})).unwrap()[0].value,
        json!("local preview")
    );
    manifest["settings"] = json!("../settings.json");
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(m.try_reload(dir.path()).is_err());
    assert_eq!(
        m.dispatch("menu.action", json!({})).unwrap()[0].value,
        json!("local preview")
    );
}
