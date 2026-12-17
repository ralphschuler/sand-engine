use std::{path::Path, process::Command};

#[test]
fn repository_workspace_runs_the_canonical_mods() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(app.ends_with("packages/app"), "app crate still lives outside packages/app");
    let root = app.parent().unwrap().parent().unwrap();
    assert!(root.join("Cargo.lock").is_file(), "workspace owns Cargo.lock");
    assert!(root.join("packages/engine/Cargo.toml").is_file());
    assert!(root.join("packages/mods/roguelite/README.md").is_file());

    let mods = root.join("packages/mods");
    let sandclock = mods.join("sandclock");
    let program = env!("CARGO_BIN_EXE_sand-host");
    let legacy = Command::new(program)
        .arg("--home").arg(sandclock.join("legacy"))
        .args(["--offline", "--check"])
        .output().unwrap();
    assert!(legacy.status.success(), "{}", String::from_utf8_lossy(&legacy.stderr));

    let sky = Command::new(program).arg("--mod-event").arg(sandclock.join("sky"))
        .args(["runtime.update", "{}", "--at-unix", "1797649200"])
        .output().unwrap();
    assert!(sky.status.success(), "{}", String::from_utf8_lossy(&sky.stderr));
    let writes: serde_json::Value = serde_json::from_slice(&sky.stdout).unwrap();
    assert!(writes.as_array().unwrap().iter().any(|entry| {
        entry["key"] == "sandclock-sky:ambient" && entry["value"].is_number()
    }), "the real mod must respond to its generic runtime event");

    let example = mods.join("example");
    let scene = sand_host::script_scene::ScriptScene::load(&example.join("scene")).unwrap();
    let mut world = sand_host::core_scene::CoreWorld::load(
        &example.join("core"),
        &example.join("scene"),
    ).unwrap();
    assert_eq!(world.material(3, 1), Some("example:sand"));
    let before = world.frame(&scene).unwrap();
    world.step();
    let after = world.frame(&scene).unwrap();
    assert_eq!(before.len(), 640 * 320);
    assert_ne!(before, after, "the falling grains must change the rendered frame");
    assert_ne!(world.material(3, 1), Some("example:sand"));
    assert_eq!(world.material(3, 2), Some("example:sand"));
}

#[test]
fn sandclock_sky_renders_distinct_seasons_and_phases() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mods/sandclock/sky");
    let mut scene = sand_host::script_scene::ScriptScene::load(&package).unwrap();
    assert_eq!(scene.size(), (1280, 400));
    let mut frames = std::collections::BTreeSet::new();
    for unix in [1797850800, 1782039600, 1797866100, 1798075680, 1782071400] {
        scene.dispatch_at("runtime.update", serde_json::json!({}), unix).unwrap();
        let frame = scene.frame();
        assert_eq!(frame.len(), 1280 * 400);
        assert!(frames.insert(frame), "clock probes produced an identical frame");
    }
}
