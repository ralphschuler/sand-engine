use sand_host::{core_scene::CoreWorld, script_scene::ScriptScene};
use std::{fs, time::Duration};

#[test]
fn watched_core_replaces_only_a_valid_script_without_resetting_running_cells() {
    let core = tempfile::tempdir().unwrap();
    let scene = tempfile::tempdir().unwrap();
    let root = core.path();
    fs::create_dir(root.join("scripts")).unwrap();
    let source = root.join("scripts/contact.rhai");
    fs::write(root.join("materials.json"), r#"{
        "version":2,"ambientC":20,"tickSeconds":0.1,"cellVolumeM3":0.000001,
        "elements":{
            "core:sample":{"behavior":"solid","physics":{"densityKgPerM3":1000,"friction":0.6},
                "thermal":{"conductivityWPerMK":0,"specificHeatJPerKgK":800}},
            "core:marker":{"behavior":"solid","physics":{"densityKgPerM3":1000,"friction":0.6},
                "thermal":{"conductivityWPerMK":0,"specificHeatJPerKgK":800}},
            "core:gas":{"behavior":"gas","physics":{"densityKgPerM3":0.6,"friction":0.6},
                "thermal":{"conductivityWPerMK":0,"specificHeatJPerKgK":800}}
        },
        "reactions":[{"id":"core:tint","on":"contact","target":"core:sample",
            "neighbor":"core:marker","afterSeconds":0.1,"scriptEvent":"contact.tint",
            "pixelEdits":["color"]}]
    }"#).unwrap();
    fs::write(root.join("mod.json"), r#"{"version":2,"id":"material-demo","events":{
        "contact.tint":{"file":"scripts/contact.rhai","function":"tint"}
    }}"#).unwrap();
    let original = r#"fn tint(e) { #{ "material-demo:pixel": #{ color: [10, 20, 30] } } }"#;
    let revised = r#"fn tint(e) { #{ "material-demo:pixel": #{ color: [18, 52, 86] } } }"#;
    fs::write(&source, original).unwrap();
    let stage = scene.path();
    fs::create_dir(stage.join("scripts")).unwrap();
    fs::write(stage.join("mod.json"), r#"{"version":2,"id":"stage","events":{
        "clock.changed":{"file":"scripts/light.rhai","function":"light"}
    }}"#).unwrap();
    fs::write(stage.join("scripts/light.rhai"), "fn light(e) { #{} }").unwrap();
    fs::write(stage.join("scene.json"), r##"{"version":2,"width":8,"height":6,
        "background":"#000000","ambient":255}"##).unwrap();
    fs::write(stage.join("world.json"), r#"{"version":2,"width":8,"height":6,"particles":[
        {"x":0,"y":1,"element":"core:sample"}, {"x":1,"y":1,"element":"core:marker"},
        {"x":5,"y":4,"element":"core:gas"}
    ]}"#).unwrap();

    let mut world = CoreWorld::load(root, stage).unwrap();
    let view = ScriptScene::load(stage).unwrap();
    let mut updates = world.watcher().unwrap().expect("scripted Core is watched");
    world.step();
    assert_eq!(world.frame(&view).unwrap()[8], 0x0a141e);

    fs::write(&source, "fn tint(e) {").unwrap();
    let bad = updates.wait_for_change(Duration::from_secs(8)).expect("invalid edit observed");
    assert!(world.apply_reload(bad).is_err());
    world.step();
    assert_eq!(world.frame(&view).unwrap()[8], 0x0a141e);
    assert_eq!(world.material(5, 2), Some("core:gas"));

    fs::write(&source, revised).unwrap();
    let good = updates.wait_for_change(Duration::from_secs(8)).expect("valid edit observed");
    world.apply_reload(good).expect("compatible package");
    assert_eq!(world.frame(&view).unwrap()[8], 0x0a141e, "existing cell state stays intact");
    assert_eq!(world.material(5, 2), Some("core:gas"), "moving cell was not reset");
    world.step();
    assert_eq!(world.frame(&view).unwrap()[8], 0x123456);
    assert_eq!(world.material(5, 1), Some("core:gas"));
}
