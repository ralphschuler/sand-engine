//! Compose a pure material Core package with a separately authored Rhai scene.
use crate::{
    script_mod::{self, ScriptMod},
    script_scene::ScriptScene,
};
use sand_engine::{LightEmitter, LightField, MaterialCatalogV2, MaterialWorld};
use serde::Deserialize;
use std::{io, path::Path, time::Duration};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    version: u8,
    width: usize,
    height: usize,
    particles: Vec<Placement>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Placement {
    x: usize,
    y: usize,
    element: String,
    temperature_c: Option<f64>,
}

pub struct CoreWorld {
    world: MaterialWorld,
    size: (usize, usize),
    step: Duration,
    contact_scripts: Option<ScriptMod>,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

impl CoreWorld {
    /// The caller explicitly selects each folder; scripts do not open either file.
    pub fn load(core: &Path, scene: &Path) -> io::Result<Self> {
        let core = core.canonicalize()?;
        let materials = script_mod::read_scoped(&core, Path::new("materials.json"), 256 * 1024)
            .map_err(|e| bad(format!("Core materials.json: {e}")))?;
        let data =
            script_mod::read_scoped(&scene.canonicalize()?, Path::new("world.json"), 512 * 1024)
                .map_err(|e| bad(format!("Scene world.json: {e}")))?;
        let layout: Layout =
            serde_json::from_slice(&data).map_err(|e| bad(format!("world.json: {e}")))?;
        let size = (layout.width, layout.height);
        if layout.version != 2
            || !matches!(size.0.checked_mul(size.1), Some(1..=262_144))
            || layout.particles.len() > 10_000
            || size.0 > 2048
            || size.1 > 2048
        {
            return Err(bad(
                "world.json: invalid version, dimensions or particle count",
            ));
        }
        let catalog = MaterialCatalogV2::from_json("Core materials.json", &materials)?;
        let contact_scripts = if catalog.contact_script_events().next().is_some() {
            let scripts = ScriptMod::load(&core).map_err(|e| bad(format!("Core scripts: {e}")))?;
            for event in catalog.contact_script_events() {
                if !scripts.has_event(event) {
                    return Err(bad(format!("Core mod.json: no handler for {event}")));
                }
            }
            Some(scripts)
        } else {
            None
        };
        let default_temperature = catalog.ambient_c();
        let step = Duration::from_secs_f64(catalog.tick_seconds());
        let mut world = MaterialWorld::new(size.0, size.1, catalog)?;
        for (i, p) in layout.particles.into_iter().enumerate() {
            world
                .place(
                    p.x,
                    p.y,
                    &p.element,
                    p.temperature_c.unwrap_or(default_temperature),
                )
                .map_err(|e| bad(format!("world.json particles[{i}]: {e}")))?;
        }
        Ok(Self {
            world,
            size,
            step,
            contact_scripts,
        })
    }

    pub fn step(&mut self) {
        if let Some(scripts) = &self.contact_scripts {
            let outcome_key = format!("{}:outcome", scripts.id());
            let pixel_key = format!("{}:pixel", scripts.id());
            self.world.step_physics_with_contact_scripts(|event, input| {
                let writes = scripts.dispatch(event, input).ok()?;
                let [write] = writes.as_slice() else {
                    return None;
                };
                if write.key == outcome_key && write.value.is_string()
                    || write.key == pixel_key && write.value.is_object()
                {
                    Some(write.value.clone())
                } else {
                    None
                }
            });
        } else {
            self.world.step_physics();
        }
    }

    pub fn tick_duration(&self) -> Duration {
        self.step
    }

    pub fn material(&self, x: usize, y: usize) -> Option<&str> {
        self.world.material(x, y)
    }

    /// Base scene and material albedo are composed under the same ambient and
    /// local emitters. UI stays on top and is intentionally not shaded.
    pub fn frame(&self, scene: &ScriptScene) -> io::Result<Vec<u32>> {
        let (w, h) = scene.size();
        let (mw, mh) = self.size;
        let mut pixels = scene.background_frame();
        let ambient = scene.ambient();
        let mut opaque = vec![false; mw * mh];
        let mut colors = vec![None; mw * mh];
        let mut lamps = vec![];
        for cell in self.world.visual_cells() {
            let (x, y) = cell.position;
            let index = y * mw + x;
            opaque[index] = cell.optics.opaque;
            colors[index] = Some(cell.color);
            if let Some(e) = cell.optics.emission {
                lamps.push(LightEmitter {
                    x,
                    y,
                    color: e.color,
                    intensity: e.intensity,
                    radius: e.radius,
                });
            }
        }
        let illumination =
            LightField::new(mw, mh, ambient, lamps)?.frame(|x, y| opaque[y * mw + x]);
        for (y, row) in pixels.chunks_exact_mut(w).enumerate() {
            let index = y * mh / h * mw;
            for (x, pixel) in row.iter_mut().enumerate() {
                let i = index + x * mw / w;
                let [r, g, b] =
                    colors[i].unwrap_or([(*pixel >> 16) as u8, (*pixel >> 8) as u8, *pixel as u8]);
                let [lr, lg, lb] = illumination[i];
                let lit = |base: u8, scale: u8| u32::from(base) * u32::from(scale) / 255;
                *pixel = (lit(r, lr) << 16) | (lit(g, lg) << 8) | lit(b, lb);
            }
        }
        scene.draw_buttons(&mut pixels);
        Ok(pixels)
    }
}
