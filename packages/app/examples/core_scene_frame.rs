use sand_host::{core_scene::CoreWorld, script_scene::ScriptScene};
use serde_json::json;
use std::{
    io::{self, Write},
    path::Path,
};

fn main() -> io::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let core = dir.join("core-materials-v2");
    let preview = dir.join("script-mod-v2");
    let mut scene = ScriptScene::load(&preview)?;
    let mut world = CoreWorld::load(&core, &preview)?;
    for _ in 0..15 {
        world.step();
    }
    scene.dispatch("clock.changed", json!({"unixSeconds":42}))?;
    if std::env::args().any(|arg| arg == "--evening") {
        scene.dispatch("menu.action", json!({"id":"evening","label":"EVENING"}))?;
    }
    let (w, h) = scene.size();
    let mut out = io::stdout().lock();
    writeln!(out, "P6\n{w} {h}\n255")?;
    let pixels = world.frame(&scene)?;
    let mut rgb = Vec::with_capacity(pixels.len() * 3);
    for p in pixels {
        rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    out.write_all(&rgb)
}
