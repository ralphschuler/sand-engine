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
