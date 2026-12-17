//! Compose a pure material Core package with a separately authored Rhai scene.
use crate::{
    package_watch,
    script_mod::{self, ScriptMod},
    script_scene::ScriptScene,
};
use sand_engine::{LightEmitter, LightField, MaterialCatalogV2, MaterialWorld};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    hash::{DefaultHasher, Hasher},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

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
    core: PathBuf,
    contact_events: BTreeSet<String>,
    contact_scripts: Option<CoreScriptCandidate>,
}

/// A fully loaded candidate, not applied until the running Core validates it.
pub struct CoreScriptCandidate {
    program: ScriptMod,
    revision: u64,
}

pub type CoreWatcher = package_watch::StablePackageWatcher<CoreScriptCandidate>;

fn script_revision(root: &Path) -> io::Result<u64> {
    let mut hash = DefaultHasher::new();
    ScriptMod::hash_files(root, &mut hash)?;
    Ok(hash.finish())
}

fn load_scripts(root: &Path) -> io::Result<CoreScriptCandidate> {
    let revision = script_revision(root)?;
    let program = ScriptMod::load_for_contact_rules(root)?;
    if script_revision(root)? != revision {
        return Err(bad("Core scripts changed while being loaded"));
    }
    Ok(CoreScriptCandidate { program, revision })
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
        let contact_events: BTreeSet<String> = catalog
            .contact_script_events()
            .chain(catalog.observer_events())
            .map(str::to_owned)
            .collect();
        let contact_scripts = if contact_events.is_empty() {
            None
        } else {
            let scripts = load_scripts(&core).map_err(|e| bad(format!("Core scripts: {e}")))?;
            Self::validate_handlers(&contact_events, &scripts)?;
            Some(scripts)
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
            core,
            contact_events,
            contact_scripts,
        })
    }

    fn validate_handlers(
        events: &BTreeSet<String>,
        candidate: &CoreScriptCandidate,
    ) -> io::Result<()> {
        for event in events {
            if !candidate.program.has_event(event) {
                return Err(bad(format!("Core mod.json: no handler for {event}")));
            }
        }
        Ok(())
    }

    /// The material layout, temperatures and cell overrides stay in this world.
    /// Only the handler package is watched; changing materials needs a restart.
    pub fn watcher(&self) -> io::Result<Option<CoreWatcher>> {
        self.contact_scripts
            .as_ref()
            .map(|scripts| {
                package_watch::watch(
                    "core-script-reload",
                    self.core.clone(),
                    scripts.revision,
                    script_revision,
                    load_scripts,
                )
            })
            .transpose()
    }

    pub fn try_reload(&mut self) -> io::Result<()> {
        if self.contact_scripts.is_some() {
            self.apply_reload(load_scripts(&self.core))?;
        }
        Ok(())
    }

    pub fn apply_reload(&mut self, candidate: io::Result<CoreScriptCandidate>) -> io::Result<()> {
        let candidate = candidate?;
        let running = self.contact_scripts.as_ref().ok_or_else(|| bad("Core has no active scripts"))?;
        if running.program.id() != candidate.program.id() {
            return Err(bad("Core reload cannot change the active mod ID"));
        }
        Self::validate_handlers(&self.contact_events, &candidate)?;
        self.contact_scripts = Some(candidate);
        Ok(())
    }

    pub fn step(&mut self) {
        if let Some(candidate) = &self.contact_scripts {
            let scripts = &candidate.program;
            let outcome_key = format!("{}:outcome", scripts.id());
            let pixel_key = format!("{}:pixel", scripts.id());
            self.world.step_with_events(|event, input| {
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
            }, |event, input| {
                let writes = scripts.dispatch(event, input).ok()?;
                let [write] = writes.as_slice() else { return None };
                (write.key == pixel_key).then(|| write.value.clone())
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
