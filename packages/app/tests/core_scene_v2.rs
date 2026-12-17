use sand_host::{core_scene::CoreWorld, script_scene::ScriptScene};
use serde_json::json;
use std::fs;

#[test]
fn separate_core_and_rhai_scene_share_physics_and_rendering() {
    let core = tempfile::tempdir().unwrap();
    let scene_dir = tempfile::tempdir().unwrap();
    let root = scene_dir.path();
    fs::create_dir(root.join("scripts")).unwrap();
    fs::write(core.path().join("materials.json"), r##"{
        "version":2,"ambientC":20,"tickSeconds":0.1,"cellVolumeM3":0.000001,
        "elements":{
          "core:torch":{"behavior":"solid","appearance":{"colorRange":["#FFFFFF","#FFFFFF"]},
            "optics":{"emission":{"color":[255,0,0],"intensity":255,"radius":8}},
            "physics":{"densityKgPerM3":350,"friction":0.6},"thermal":{"conductivityWPerMK":0,"specificHeatJPerKgK":800}},
          "core:wall":{"behavior":"solid","appearance":{"colorRange":["#FFFFFF","#FFFFFF"]},
            "optics":{"opaque":true},
            "physics":{"densityKgPerM3":350,"friction":0.6},"thermal":{"conductivityWPerMK":0,"specificHeatJPerKgK":800}},
          "core:smoke":{"behavior":"gas","appearance":{"colorRange":["#808080","#808080"]},
            "physics":{"densityKgPerM3":0.6,"friction":0.6},"thermal":{"conductivityWPerMK":0,"specificHeatJPerKgK":800}}
        }
    }"##).unwrap();
    fs::write(root.join("mod.json"),r#"{"version":2,"id":"day","events":{"clock.changed":{"file":"scripts/day.rhai","function":"clock"}}}"#).unwrap();
    fs::write(
        root.join("scripts/day.rhai"),
        r#"fn clock(e) { #{ "day:ambient": e.input.ambient } }"#,
    )
    .unwrap();
    fs::write(root.join("scene.json"),r##"{"version":2,"width":72,"height":10,"background":"#FFFFFF","ambient":{"field":"day:ambient","default":10}}"##).unwrap();
    fs::write(root.join("world.json"),r#"{"version":2,"width":72,"height":10,"particles":[
        {"x":61,"y":4,"element":"core:torch"},{"x":64,"y":4,"element":"core:wall"},{"x":62,"y":7,"element":"core:smoke"}
    ]}"#).unwrap();
    let mut scene = ScriptScene::load(root).unwrap();
    let mut world = CoreWorld::load(core.path(), root).unwrap();
    let shadow = world.frame(&scene).unwrap();
    assert!(shadow[4 * 72 + 62] > shadow[4 * 72 + 66]);
    assert_eq!(shadow[4 * 72 + 66], 0x0a0a0a);
    world.step();
    assert_eq!(world.material(62, 6), Some("core:smoke"));
    scene
        .dispatch("clock.changed", json!({"ambient":190}))
        .unwrap();
    assert_eq!(world.frame(&scene).unwrap()[4 * 72 + 66], 0xbebebe);
}
