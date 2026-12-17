use sand_host::script_scene::ScriptScene;
use serde_json::json;
use std::fs;

fn setup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("scripts")).unwrap();
    fs::write(
        dir.path().join("mod.json"),
        r#"{
        "version":2, "id":"skytest", "events":{
            "clock.changed":{"file":"scripts/view.rhai","function":"clock"},
            "menu.action":{"file":"scripts/view.rhai","function":"click"}
        }
    }"#,
    )
    .unwrap();
    fs::write(dir.path().join("scene.json"), r##"{
       "version":2,"width":120,"height":40,
       "background":{"field":"skytest:background","default":"#000000"},
       "circles":[{"x":{"field":"skytest:sun_x","default":25},"y":14,"radius":4,"color":"#FFFF00"}],
       "buttons":[{"id":"flip","label":"FLIP","x":86,"y":26,"width":32,"height":13,"color":"#225588"}]
    }"##).unwrap();
    fs::write(
        dir.path().join("scripts/view.rhai"),
        r##"
        fn clock(e) { #{ "skytest:sun_x": e.input.x, "skytest:background": "#223344" } }
        fn click(e) {
            if e.input.id == "flip" { #{ "skytest:background": "#552244" } } else { #{} }
        }
    "##,
    )
    .unwrap();
    dir
}

#[test]
fn event_moves_the_sun_and_configured_menu_changes_pixels() {
    let dir = setup();
    let mut scene = ScriptScene::load(dir.path()).unwrap();
    assert_eq!(scene.size(), (120, 40));
    let frame = scene.frame();
    assert_eq!(frame[0], 0);
    assert_eq!(frame[14 * 120 + 25], 0xffff00);
    scene.dispatch("clock.changed", json!({"x":50})).unwrap();
    let frame = scene.frame();
    assert_eq!(frame[0], 0x223344);
    assert_eq!(frame[14 * 120 + 50], 0xffff00);
    assert_eq!(frame[14 * 120 + 25], 0x223344);
    assert!(!scene.activate(75, 35).unwrap());
    assert!(scene.activate(100, 34).unwrap());
    assert_eq!(scene.frame()[0], 0x552244);
}

#[test]
fn bad_proposals_do_not_change_live_pixels() {
    let dir = setup();
    let mut scene = ScriptScene::load(dir.path()).unwrap();
    scene.dispatch("clock.changed", json!({"x":45})).unwrap();
    let before = scene.frame();
    assert!(scene
        .dispatch("clock.changed", json!({"x":"not a number"}))
        .is_err());
    assert_eq!(scene.frame(), before);
}

#[test]
fn watcher_reloads_valid_changes_and_keeps_last_frame_on_bad_edits() {
    let dir = setup();
    let mut scene = ScriptScene::load(dir.path()).unwrap();
    let mut watcher = scene.watcher(dir.path()).unwrap();
    let path = dir.path().join("scripts/view.rhai");
    fs::write(&path, "fn clock(").unwrap();
    let bad = watcher
        .wait_for_change(std::time::Duration::from_secs(5))
        .unwrap();
    assert!(scene.apply_reload(bad).is_err());
    assert_eq!(scene.frame()[0], 0);
    fs::write(
        path,
        r##"fn clock(e) { #{ "skytest:background":"#123456" } } fn click(e) { #{} }"##,
    )
    .unwrap();
    let good = watcher
        .wait_for_change(std::time::Duration::from_secs(5))
        .unwrap();
    scene.apply_reload(good).unwrap();
    scene.dispatch("clock.changed", json!({})).unwrap();
    assert_eq!(scene.frame()[0], 0x123456);
}
