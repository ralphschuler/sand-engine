//! Optional v2 presentation. Validated scene bindings translate mod-owned values
//! into reusable drawing primitives; there are no per-mod drawing actions.
use crate::script_mod::{self, ScriptMod};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::Duration;

type State = BTreeMap<String, Value>;

fn bad(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Binding<T> {
    Literal(T),
    State { field: String, default: T },
}

impl<T: Clone + DeserializeOwned> Binding<T> {
    fn resolve(&self, state: &State, owner: &str) -> io::Result<T> {
        match self {
            Self::Literal(value) => Ok(value.clone()),
            Self::State { field, default } => {
                if !field
                    .split_once(':')
                    .is_some_and(|(id, suffix)| id == owner && !suffix.is_empty())
                {
                    return Err(bad(format!(
                        "scene binding {field} is not owned by {owner}"
                    )));
                }
                state
                    .get(field)
                    .map(|value| {
                        serde_json::from_value(value.clone())
                            .map_err(|e| bad(format!("scene binding {field}: {e}")))
                    })
                    .unwrap_or_else(|| Ok(default.clone()))
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Circle {
    x: Binding<i32>,
    y: Binding<i32>,
    radius: Binding<i32>,
    color: Binding<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Button {
    id: String,
    label: String,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    color: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    version: u8,
    width: usize,
    height: usize,
    background: Binding<String>,
    ambient: Option<Binding<u8>>,
    #[serde(default)]
    circles: Vec<Circle>,
    #[serde(default)]
    buttons: Vec<Button>,
}

#[derive(Clone, Copy)]
struct Disc {
    x: i32,
    y: i32,
    radius: i32,
    color: u32,
}

struct Drawing {
    background: u32,
    ambient: u8,
    circles: Vec<Disc>,
}

pub struct ScriptScene {
    scripts: ScriptMod,
    config: Scene,
    state: State,
    drawing: Drawing,
    revision: u64,
}

fn revision(home: &Path) -> io::Result<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let root = home.canonicalize()?;
    let mut hash = DefaultHasher::new();
    script_mod::read_scoped(&root, Path::new("scene.json"), 16 * 1024)?.hash(&mut hash);
    ScriptMod::hash_files(&root, &mut hash)?;
    Ok(hash.finish())
}

pub struct SceneWatcher {
    queue: mpsc::Receiver<io::Result<ScriptScene>>,
    stop: Arc<AtomicBool>,
}

impl SceneWatcher {
    pub fn wait_for_change(&mut self, timeout: Duration) -> Option<io::Result<ScriptScene>> {
        self.queue.recv_timeout(timeout).ok()
    }

    pub fn poll(&self) -> Option<io::Result<ScriptScene>> {
        self.queue.try_recv().ok()
    }
}

impl Drop for SceneWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn color(v: &str) -> io::Result<u32> {
    v.strip_prefix('#')
        .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .ok_or_else(|| bad("scene color must be #RRGGBB"))
}

impl Scene {
    fn validate_layout(&self) -> io::Result<()> {
        if self.version != 2
            || !matches!(self.width.checked_mul(self.height), Some(1..=1_048_576))
            || self.width > 2048
            || self.height > 2048
            || self.circles.len() > 32
            || self.buttons.len() > 16
        {
            return Err(bad(
                "scene.json: invalid version, dimensions or primitive count",
            ));
        }
        let mut ids = BTreeSet::new();
        for b in &self.buttons {
            if b.id.is_empty()
                || b.id.len() > 48
                || !ids.insert(&b.id)
                || b.label.is_empty()
                || b.label.len() > 18
                || !b.label.bytes().all(|c| c.is_ascii_uppercase())
                || b.width < 5 + b.label.len() * 4
                || b.height < 9
                || b.x.checked_add(b.width).is_none_or(|x| x > self.width)
                || b.y.checked_add(b.height).is_none_or(|y| y > self.height)
            {
                return Err(bad(format!("scene.json: invalid button {}", b.id)));
            }
            color(&b.color)?;
        }
        Ok(())
    }

    fn drawing(&self, state: &State, owner: &str) -> io::Result<Drawing> {
        let background = color(&self.background.resolve(state, owner)?)?;
        let mut circles = Vec::new();
        for c in &self.circles {
            let x = c.x.resolve(state, owner)?;
            let y = c.y.resolve(state, owner)?;
            let radius = c.radius.resolve(state, owner)?;
            if !(-4096..=4096).contains(&x)
                || !(-4096..=4096).contains(&y)
                || !(0..=512).contains(&radius)
            {
                return Err(bad(
                    "scene circle lies outside the supported coordinate range",
                ));
            }
            circles.push(Disc {
                x,
                y,
                radius,
                color: color(&c.color.resolve(state, owner)?)?,
            });
        }
        let ambient = self
            .ambient
            .as_ref()
            .map_or(Ok(255), |value| value.resolve(state, owner))?;
        Ok(Drawing {
            background,
            ambient,
            circles,
        })
    }
}

impl ScriptScene {
    pub fn load(home: &Path) -> io::Result<Self> {
        let rev = revision(home)?;
        let scripts = ScriptMod::load(home)?;
        let bytes =
            script_mod::read_scoped(&home.canonicalize()?, Path::new("scene.json"), 16 * 1024)?;
        let config: Scene =
            serde_json::from_slice(&bytes).map_err(|e| bad(format!("scene.json: {e}")))?;
        config.validate_layout()?;
        let state = State::new();
        let drawing = config.drawing(&state, scripts.id())?;
        if revision(home)? != rev {
            return Err(bad("scene files changed while loading"));
        }
        Ok(Self {
            revision: rev,
            scripts,
            config,
            state,
            drawing,
        })
    }

    pub fn size(&self) -> (usize, usize) {
        (self.config.width, self.config.height)
    }

    pub fn try_reload(&mut self, home: &Path) -> io::Result<()> {
        self.apply_reload(Self::load(home))
    }

    pub fn apply_reload(&mut self, candidate: io::Result<Self>) -> io::Result<()> {
        let mut candidate = candidate?;
        if candidate.scripts.id() != self.scripts.id() || candidate.size() != self.size() {
            return Err(bad(
                "reload cannot change the active mod ID or scene dimensions",
            ));
        }
        candidate.drawing = candidate
            .config
            .drawing(&self.state, candidate.scripts.id())?;
        candidate.state = self.state.clone();
        *self = candidate;
        Ok(())
    }

    /// Sample only the declared package, off-thread. Require two identical
    /// observations around edits before offering a complete immutable candidate.
    pub fn watcher(&self, home: &Path) -> io::Result<SceneWatcher> {
        let home = home.canonicalize()?;
        let initial = self.revision;
        let (send, queue) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("script-mod-reload".into())
            .spawn(move || {
                let mut last = Ok(initial);
                let mut stable = None;
                while !flag.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(400));
                    if flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let now = revision(&home).map_err(|e| e.to_string());
                    if now == last {
                        stable = None;
                        continue;
                    }
                    if stable.as_ref() != Some(&now) {
                        stable = Some(now);
                        continue;
                    }
                    let candidate = match &now {
                        Ok(expected) => {
                            let found = Self::load(&home);
                            if revision(&home).ok() != Some(*expected) {
                                stable = None;
                                continue;
                            }
                            found
                        }
                        Err(e) => Err(bad(e.clone())),
                    };
                    match send.try_send(candidate) {
                        Ok(()) => {
                            last = now;
                            stable = None;
                        }
                        Err(mpsc::TrySendError::Full(_)) => {}
                        Err(mpsc::TrySendError::Disconnected(_)) => break,
                    }
                }
            })?;
        Ok(SceneWatcher { queue, stop })
    }

    pub fn dispatch(&mut self, name: &str, input: Value) -> io::Result<()> {
        let deltas = self.scripts.dispatch(name, input)?;
        if deltas.is_empty() {
            return Ok(());
        }
        let mut candidate = self.state.clone();
        for delta in deltas {
            candidate.insert(delta.key, delta.value);
        }
        if candidate.len() > 64 || serde_json::to_vec(&candidate)?.len() > 32 * 1024 {
            return Err(bad("scene state exceeds limits"));
        }
        let drawing = self.config.drawing(&candidate, self.scripts.id())?;
        self.state = candidate;
        self.drawing = drawing;
        Ok(())
    }

    pub fn activate(&mut self, x: usize, y: usize) -> io::Result<bool> {
        let Some(button) = self
            .config
            .buttons
            .iter()
            .rev()
            .find(|b| (b.x..b.x + b.width).contains(&x) && (b.y..b.y + b.height).contains(&y))
        else {
            return Ok(false);
        };
        self.dispatch("menu.action", json!({"id":button.id, "label":button.label}))?;
        Ok(true)
    }

    pub fn ambient(&self) -> u8 {
        self.drawing.ambient
    }

    pub fn frame(&self) -> Vec<u32> {
        let mut pixels = self.background_frame();
        self.draw_buttons(&mut pixels);
        pixels
    }

    pub(crate) fn background_frame(&self) -> Vec<u32> {
        let (w, h) = self.size();
        let mut pixels = vec![self.drawing.background; w * h];
        for c in &self.drawing.circles {
            let left = (c.x - c.radius).max(0);
            let right = (c.x + c.radius).min(w as i32 - 1);
            let top = (c.y - c.radius).max(0);
            let bottom = (c.y + c.radius).min(h as i32 - 1);
            for y in top..=bottom {
                for x in left..=right {
                    if (x - c.x).pow(2) + (y - c.y).pow(2) <= c.radius.pow(2) {
                        pixels[y as usize * w + x as usize] = c.color;
                    }
                }
            }
        }
        pixels
    }

    pub(crate) fn draw_buttons(&self, pixels: &mut [u32]) {
        let w = self.config.width;
        for b in &self.config.buttons {
            let shade = color(&b.color).expect("layout colors checked");
            for y in b.y..b.y + b.height {
                pixels[y * w + b.x..y * w + b.x + b.width].fill(shade);
            }
            crate::tools::label(pixels, w, b.x + 3, b.y + 2, &b.label, 0xffffff, 1);
        }
    }
}

/// Open a separate opt-in v2 preview. The v1 window path is unchanged.
#[allow(deprecated)]
pub fn window(home: &Path) -> Result<(), Box<dyn std::error::Error>> {
    window_with_core(home, None)
}

/// Start the opt-in v2 window with an independent, UI-free material core.
#[allow(deprecated)]
pub fn window_with_core(
    home: &Path,
    core: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        num::NonZeroU32,
        sync::Arc,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };
    use winit::{
        event::{ElementState, Event, MouseButton, TouchPhase, WindowEvent},
        event_loop::{ControlFlow, EventLoop},
        keyboard::{Key, NamedKey},
        window::Window,
    };
    let home = home.to_path_buf();
    let mut scene = ScriptScene::load(&home)?;
    let watcher = scene.watcher(&home)?;
    let (w, h) = scene.size();
    let mut world = core
        .map(|folder| crate::core_scene::CoreWorld::load(folder, &home))
        .transpose()?;
    let mut next_physics = Instant::now();
    let events = EventLoop::new()?;
    let win = Arc::new(
        events.create_window(
            Window::default_attributes()
                .with_title("Sand Host – Script Mod Preview")
                .with_inner_size(winit::dpi::PhysicalSize::new(w as u32, h as u32)),
        )?,
    );
    let ctx = softbuffer::Context::new(win.clone())?;
    let mut surface = softbuffer::Surface::new(&ctx, win.clone())?;
    let mut cursor = None;
    let mut previous = None;
    let compose = |scene: &ScriptScene, world: Option<&crate::core_scene::CoreWorld>| {
        world.map_or_else(|| Ok(scene.frame()), |world| world.frame(scene))
    };
    let mut pixels = compose(&scene, world.as_ref())?;
    let mut last_error: Option<String> = None;
    let sample_point = |x: f64, y: f64, size: winit::dpi::PhysicalSize<u32>| {
        if x < 0.0 || y < 0.0 || x >= f64::from(size.width) || y >= f64::from(size.height) {
            None
        } else {
            Some((
                (x * w as f64 / f64::from(size.width)) as usize,
                (y * h as f64 / f64::from(size.height)) as usize,
            ))
        }
    };
    events.run(move |event, el| {
        let update = match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                el.exit();
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::KeyboardInput { event, .. },
                ..
            } => match (event.state, event.logical_key.as_ref()) {
                (ElementState::Pressed, Key::Named(NamedKey::Escape)) => {
                    el.exit();
                    return;
                }
                (ElementState::Pressed, Key::Character("r" | "R")) if !event.repeat => {
                    previous = None;
                    scene.try_reload(&home).map(|_| true)
                }
                _ => return,
            },
            Event::WindowEvent {
                event: WindowEvent::CursorMoved { position, .. },
                ..
            } => {
                cursor = sample_point(position.x, position.y, win.inner_size());
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::CursorLeft { .. },
                ..
            } => {
                cursor = None;
                return;
            }
            Event::WindowEvent {
                event:
                    WindowEvent::MouseInput {
                        state: ElementState::Released,
                        button: MouseButton::Left,
                        ..
                    },
                ..
            } => cursor.map_or(Ok(false), |(x, y)| scene.activate(x, y)),
            Event::WindowEvent {
                event: WindowEvent::Touch(t),
                ..
            } if t.phase == TouchPhase::Ended => {
                sample_point(t.location.x, t.location.y, win.inner_size())
                    .map_or(Ok(false), |(x, y)| scene.activate(x, y))
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                win.request_redraw();
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::RedrawRequested,
                ..
            } => {
                let size = win.inner_size();
                if let (Some(sw), Some(sh)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                {
                    let result = surface.resize(sw, sh).and_then(|_| {
                        let mut buf = surface.buffer_mut()?;
                        let (dw, dh) = (sw.get() as usize, sh.get() as usize);
                        for (y, row) in buf.chunks_exact_mut(dw).enumerate() {
                            let line = y * h / dh * w;
                            for (x, pixel) in row.iter_mut().enumerate() {
                                *pixel = pixels[line + x * w / dw];
                            }
                        }
                        buf.present()
                    });
                    if let Err(e) = result {
                        eprintln!("Script preview surface: {e}");
                        el.exit();
                    }
                }
                return;
            }
            Event::AboutToWait => {
                let current = Instant::now();
                let mut changed = false;
                let mut deadline = current + Duration::from_secs(1);
                if let Some(world) = &mut world {
                    let dt = world.tick_duration().max(Duration::from_millis(8));
                    for _ in 0..4 {
                        if next_physics > current {
                            break;
                        }
                        world.step();
                        next_physics += dt;
                        changed = true;
                    }
                    if next_physics <= current {
                        next_physics = current + dt;
                    }
                    deadline = deadline.min(next_physics);
                }
                el.set_control_flow(ControlFlow::WaitUntil(deadline));
                if let Some(candidate) = watcher.poll() {
                    match scene.apply_reload(candidate) {
                        Ok(()) => {
                            previous = None;
                            changed = true;
                        }
                        Err(err) => eprintln!("Script preview kept the previous mod: {err}"),
                    }
                }
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or_default();
                if previous == Some(now) {
                    Ok(changed)
                } else {
                    previous = Some(now);
                    scene
                        .dispatch("clock.changed", json!({"unixSeconds":now}))
                        .map(|_| true)
                }
            }
            _ => return,
        };
        let update = update.and_then(|dirty| {
            if dirty {
                compose(&scene, world.as_ref()).map(Some)
            } else {
                Ok(None)
            }
        });
        match update {
            Ok(Some(rendered)) => {
                last_error = None;
                pixels = rendered;
                win.request_redraw();
            }
            Ok(None) => {}
            Err(err) => {
                let message = err.to_string();
                if last_error.as_ref() != Some(&message) {
                    eprintln!("Script preview kept the previous frame: {message}");
                }
                last_error = Some(message);
            }
        }
    })?;
    Ok(())
}
