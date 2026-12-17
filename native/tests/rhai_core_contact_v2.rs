use sand_host::core_scene::CoreWorld;
use serde_json::json;
use std::fs;

#[test]
fn core_mod_script_selects_contact_outcome_using_neighbor_temperature() {
    let core = tempfile::tempdir().unwrap();
    let scene = tempfile::tempdir().unwrap();
    let root = core.path();
    fs::create_dir(root.join("scripts")).unwrap();
    let solid = json!({
        "behavior": "solid",
        "physics": {"densityKgPerM3": 1500, "friction": 0.6},
        "thermal": {"conductivityWPerMK": 0, "specificHeatJPerKgK": 800}
    });
    let mut materials = json!({
        "version": 2, "ambientC": 20, "tickSeconds": 0.1, "cellVolumeM3": 0.000001,
        "reactions": [{
            "id": "core:change", "on": "contact", "target": "core:raw",
            "neighbor": "core:activator", "afterSeconds": 0.1,
            "scriptEvent": "contact.change",
            "outcomes": {"warm": {"replaceTargetWith": "core:warm"},
                         "hot": {"replaceTargetWith": "core:hot"}}
        }]
    });
    materials["elements"] = json!({
        "core:raw": solid, "core:activator": solid, "core:warm": solid, "core:hot": solid
    });
    fs::write(root.join("materials.json"), materials.to_string()).unwrap();
    fs::write(root.join("mod.json"), r#"{"version":2,"id":"material-demo","events":{
        "contact.change":{"file":"scripts/contact.rhai","function":"change"}
    }}"#).unwrap();
    fs::write(root.join("scripts/contact.rhai"), r#"
        fn change(e) {
            let t = e.input.neighbor.temperatureC;
            if t >= 80.0 { #{ "material-demo:outcome": "not-registered" } }
            else if t >= 50.0 { #{ "material-demo:outcome": "hot" } }
            else if t >= 30.0 { #{ "material-demo:outcome": "warm" } }
            else { #{} }
        }
    "#).unwrap();
    fs::write(scene.path().join("world.json"), r#"{"version":2,"width":11,"height":3,"particles":[
        {"x":0,"y":1,"element":"core:raw"}, {"x":1,"y":1,"element":"core:activator","temperatureC":20},
        {"x":3,"y":1,"element":"core:raw"}, {"x":4,"y":1,"element":"core:activator","temperatureC":35},
        {"x":6,"y":1,"element":"core:raw"}, {"x":7,"y":1,"element":"core:activator","temperatureC":60},
        {"x":9,"y":1,"element":"core:raw"}, {"x":10,"y":1,"element":"core:activator","temperatureC":90}
    ]}"#).unwrap();
    let mut world = CoreWorld::load(root, scene.path()).expect("the Core binds its own contact script");
    world.step();
    assert_eq!(world.material(0, 1), Some("core:raw"));
    assert_eq!(world.material(3, 1), Some("core:warm"));
    assert_eq!(world.material(6, 1), Some("core:hot"));
    assert_eq!(world.material(9, 1), Some("core:raw"));
}

#[test]
fn script_changes_pixel_color_and_mass_used_for_buoyancy_atomically() {
    use sand_host::script_scene::ScriptScene;

    let core = tempfile::tempdir().unwrap();
    let scene = tempfile::tempdir().unwrap();
    let root = core.path();
    fs::create_dir(root.join("scripts")).unwrap();
    let element = |behavior: &str, density: f64| json!({
        "behavior": behavior,
        "appearance": {"colorRange": ["#808080", "#808080"]},
        "physics": {"densityKgPerM3": density, "friction": 0.6},
        "thermal": {"conductivityWPerMK": 0, "specificHeatJPerKgK": 800}
    });
    let materials = json!({
        "version": 2, "ambientC": 20, "tickSeconds": 0.1, "cellVolumeM3": 0.000001,
        "elements": {
            "core:gas": element("gas", 0.6), "core:activator": element("solid", 1000.0)
        },
        "reactions": [{
            "id": "core:update", "on": "contact", "target": "core:gas",
            "neighbor": "core:activator", "afterSeconds": 0.1,
            "scriptEvent": "contact.update",
            "pixelEdits": ["color", "massKg", "friction"]
        }]
    });
    fs::write(root.join("materials.json"), materials.to_string()).unwrap();
    fs::write(root.join("mod.json"), r#"{"version":2,"id":"material-demo","events":{
        "contact.update":{"file":"scripts/contact.rhai","function":"update"}
    }}"#).unwrap();
    fs::write(root.join("scripts/contact.rhai"), r#"
        fn update(e) {
            let coefficient = if e.input.neighbor.temperatureC > 30.0 { 2.0 } else { 0.2 };
            #{ "material-demo:pixel": #{ color: [18, 52, 86], massKg: 0.000003, friction: coefficient } }
        }
    "#).unwrap();
    let scene_root = scene.path();
    fs::create_dir(scene_root.join("scripts")).unwrap();
    fs::write(scene_root.join("mod.json"), r#"{"version":2,"id":"stage","events":{
        "clock.changed":{"file":"scripts/light.rhai","function":"light"}
    }}"#).unwrap();
    fs::write(scene_root.join("scripts/light.rhai"), "fn light(e) { #{} }").unwrap();
    fs::write(scene_root.join("scene.json"), r##"{"version":2,"width":8,"height":3,
        "background":"#000000","ambient":{"default":255}}"##).unwrap();
    fs::write(scene_root.join("world.json"), r#"{"version":2,"width":8,"height":3,"particles":[
        {"x":2,"y":1,"element":"core:gas"}, {"x":3,"y":0,"element":"core:activator"},
        {"x":5,"y":1,"element":"core:gas"}, {"x":6,"y":0,"element":"core:activator","temperatureC":40}
    ]}"#).unwrap();
    let mut world = CoreWorld::load(root, scene_root).expect("Core allows explicit pixel edits");
    let display = ScriptScene::load(scene_root).unwrap();
    world.step();
    let frame = world.frame(&display).unwrap();
    assert_eq!(frame[2], 0x123456);
    assert_eq!(frame[5], 0x808080, "out-of-range friction rejects the whole proposal");
    world.step();
    assert_eq!(world.material(2, 1), Some("core:gas"), "mass above air density makes gas sink");
    assert_eq!(world.frame(&display).unwrap()[8 + 2], 0x123456, "color moves with the cell");
    assert_eq!(world.material(5, 0), Some("core:gas"), "invalid proposal did not change buoyancy");
}
