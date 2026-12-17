use sand_host::{core_scene::CoreWorld, script_scene::ScriptScene};
use std::fs;
#[test]
fn post_tick_observers_only_paint_their_own_cell() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::create_dir(p.join("scripts")).unwrap();
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../../mods/example/core/materials.json")).unwrap();
    data["elements"]["example:sand"]["observe"] = serde_json::json!({"moved":"grain.move"});
    data["elements"]["example:stone"]["observe"] =
        serde_json::json!({"temperatureChanged":"stone.heat"});
    fs::write(p.join("materials.json"), data.to_string()).unwrap();
    fs::write(
        p.join("mod.json"),
        r#"{"version":2,"id":"demo","events":{
"grain.move":{"file":"scripts/test.rhai","function":"fall"},
"stone.heat":{"file":"scripts/test.rhai","function":"heat"},
"clock.changed":{"file":"scripts/test.rhai","function":"clock"}}}"#,
    )
    .unwrap();
    fs::write(p.join("scripts/test.rhai"),r#"
fn clock(e){ #{} }
fn fall(e){ if e.input.from[1] == 0 { return #{ "demo:pixel": #{ color:[1,2,3] } }; } #{} }
fn heat(e){ if e.input.cell.temperatureC > e.input.previousC { return #{ "demo:pixel": #{ color:[4,5,6] } }; } #{ "demo:pixel": #{ color:[1,2,3], massKg:1 } } }
"#).unwrap();
    fs::write(
        p.join("scene.json"),
        r##"{"version":2,"width":8,"height":3,"background":"#000000","ambient":255}"##,
    )
    .unwrap();
    fs::write(p.join("world.json"),r#"{"version":2,"width":8,"height":3,"particles":[
{"x":0,"y":0,"element":"example:sand"},{"x":4,"y":0,"element":"example:stone"},{"x":5,"y":0,"element":"example:stone","temperatureC":90}]}"#).unwrap();
    let mut world = CoreWorld::load(p, p).unwrap();
    let scene = ScriptScene::load(p).unwrap();
    let before = world.frame(&scene).unwrap();
    world.step();
    let frame = world.frame(&scene).unwrap();
    assert_eq!(frame[8], 0x010203);
    assert_eq!(frame[4], 0x040506);
    assert_eq!(frame[5], before[5]);
    assert_eq!(world.material(0, 1), Some("example:sand"));
}

#[test]
fn rejects_contact_namespace_and_missing_handlers() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../../mods/example/core/materials.json")).unwrap();
    fs::write(p.join("world.json"), r#"{"version":2,"width":8,"height":3,"particles":[{"x":0,"y":0,"element":"example:sand"}]}"#).unwrap();
    fs::create_dir(p.join("scripts")).unwrap();
    fs::write(p.join("scripts/a.rhai"), "fn idle(e){ #{} }").unwrap();
    fs::write(p.join("mod.json"), r#"{"version":2,"id":"demo","events":{"other.event":{"file":"scripts/a.rhai","function":"idle"}}}"#).unwrap();
    for (name, expected) in [
        ("contact.bad", "elements.example:sand.observe"),
        ("grain.move", "no handler for grain.move"),
    ] {
        data["elements"]["example:sand"]["observe"] = serde_json::json!({"moved":name});
        fs::write(p.join("materials.json"), data.to_string()).unwrap();
        let err = CoreWorld::load(p, p).err().unwrap().to_string();
        assert!(err.contains(expected), "{err}");
    }
}
