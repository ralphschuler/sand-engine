use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use winit::{
    event::*,
    event_loop::*,
    keyboard::{Key, NamedKey},
    window::Window,
};
mod art;
mod package_watch;
mod calendar;
mod chunks;
mod content;
mod dunes;
mod geology;
mod gpu;
mod growth;
mod headless;
mod life;
mod package_source;
mod packages;
mod palette;
mod reload;
mod runtime;
mod sand;
mod sky;
mod snapshot;
mod species;
mod timeline;
mod tools;
mod trail;
fn local() -> i32 {
    calendar::system().minute as i32
}
mod model;
mod storage;
mod weather;
use model::World;
use runtime::{Clock as TickClock, Driver, Runtime, Scenario};
mod layout;
mod materials;
mod measure;
use layout::Layout;
#[allow(deprecated)]
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let flag = |name: &str| std::env::args().any(|a| a == name);
    if flag("--local-minute") {
        println!("{}", local());
        return Ok(());
    }
    let layout = if flag("--portrait") {
        Layout::TALL
    } else {
        Layout::WIDE
    };
    let (pw, ph) = layout.panel();
    let eco = flag("--terrarium");
    let frames = flag("--frames");
    let grow = flag("--grow-lab");
    let lab = flag("--contact-lab");
    let showcase = flag("--showcase");
    let material_lab = flag("--material-lab");
    let extended = flag("--dry-season");
    let trial = extended || flag("--trial") || flag("--control");
    let headless = flag("--headless") || frames;
    if material_lab
        && (layout.width != 320
            || eco
            || trial
            || showcase
            || grow
            || lab
            || flag("--preview")
            || flag("--new-year")
            || flag("--crossing")
            || flag("--drift")
            || !flag("--offline"))
    {
        return Err("Use --material-lab --offline alone in landscape".into());
    }
    if (grow || lab) && (!headless || layout.width != 320 || eco) {
        return Err("Use --contact-lab --frames in landscape".into());
    }
    let demo = flag("--preview") && !eco;
    let home = if flag("--home") {
        Some(
            std::env::args_os()
                .skip_while(|v| v != "--home")
                .nth(1)
                .ok_or("missing --home path")?,
        )
    } else {
        std::env::var_os("SANDCLOCK_HOME")
    };
    let home = home.or_else(|| {
        if std::env::var_os("SANDCLOCK_PACKAGES").is_some()
            || std::env::var_os("SANDCLOCK_PACK").is_some()
        {
            None
        } else {
            Some("SandboxHome".into())
        }
    });
    let profile = if flag("--profile") {
        Some(
            std::env::args()
                .skip_while(|v| v != "--profile")
                .nth(1)
                .ok_or("missing --profile name")?,
        )
    } else {
        None
    };
    if home.is_none() && profile.is_some() {
        return Err("--profile needs a mod root; use --home".into());
    }
    let home = home
        .as_deref()
        .map(|root| package_source::Home::new(std::path::Path::new(root), profile.as_deref()))
        .transpose()?;
    let title = home
        .as_ref()
        .map(package_source::Home::title)
        .transpose()?
        .flatten()
        .unwrap_or_else(|| "Sand Host".to_string());
    if let Some(root) = &home {
        if !root.any_json()? {
            if material_lab {
                return Err("Material lab needs an enabled JSON package and stage".into());
            }
            return empty_scene(pw, ph);
        }
    }
    let host = if let Some(root) = &home {
        packages::Host::installed(root)?
    } else {
        packages::Host::load()?
    };
    let mut session = timeline::Session::load(home.as_ref())?;
    let scenarios = [trial, showcase, grow, lab, flag("--new-year"), demo];
    if scenarios.into_iter().filter(|on| *on).count() > 1 {
        return Err("Choose one simulation scenario".into());
    }
    let scenario = if trial {
        Scenario::Pond {
            rain_at: (!flag("--control")).then_some(if extended { 5000 } else { 900 }),
        }
    } else if showcase {
        Scenario::Showcase
    } else if grow {
        Scenario::Growth
    } else if lab {
        Scenario::Contact
    } else if flag("--new-year") {
        Scenario::Annual
    } else if demo {
        Scenario::Exhibit
    } else {
        Scenario::World
    };

    let mut inputs = tools::Inputs::load(home.as_ref(), &host.world)?;
    let day = std::env::var("SANDCLOCK_DAY")
        .ok()
        .map(|d| d.parse::<u16>())
        .transpose()?;
    if day.is_some_and(|d| !(1..=366).contains(&d)) {
        return Err("Use ordinal day 1..366".into());
    }
    let season = || {
        host.seasons.map_or(0, |s| {
            s.effect(day.unwrap_or_else(|| {
                if headless {
                    172
                } else {
                    calendar::system().ordinal()
                }
            }))
        })
    };
    eprintln!("{title} — packages {:?}", host.order);
    let travel = flag("--travel");
    let route = flag("--crossing");
    let nye = flag("--new-year");
    if nye && (host.festival.is_none() || trial || showcase) {
        return Err("Use annual pixel package with its own preview".into());
    }
    let automatic_climate = !eco
        && std::env::var_os("SANDCLOCK_FIXTURE").is_none()
        && (headless || flag("--offline") || std::env::var_os("SANDCLOCK_COORDS").is_none());
    let fixed_seed = std::env::var("SANDCLOCK_SEED")
        .ok()
        .map(|seed| seed.parse::<u32>())
        .transpose()?;
    let mut basin = sand::Basin::native(
        layout,
        fixed_seed.unwrap_or(host.world.scene.seed),
        host.world,
    );
    let mut active_stage = host.stage;
    if material_lab {
        active_stage
            .as_ref()
            .ok_or("Material lab needs an enabled JSON package and stage")?
            .place(&mut basin);
    }
    basin.time = session.time();
    if let Some(d) = day {
        basin.time.millis = (u64::from(d.min(365)) - 1) * 86400000 + basin.time.millis % 86400000
    }
    if trial || showcase || lab || grow || nye || demo {
        basin.time = Default::default()
    }
    basin.season = season();
    basin.sun = basin.sun.saturating_add_signed(basin.season * 2);
    if flag("--fields") {
        measure::fields(&basin);
        return Ok(());
    }
    let pace = flag("--pace");
    let trace = flag("--trace-camera");
    let lag = flag("--slow-stream");
    if pace && (headless || layout.width != 320 || eco) {
        return Err("Use --pace in a landscape window".into());
    }
    if route {
        if !headless || layout.width != 320 || basin.pack.trail.is_none() || trial || showcase {
            return Err("Crossing requires landscape, headless and trail package".into());
        }
        basin.crossing_fixture()
    }
    if (trial || showcase) && basin.pack.trail.is_some() {
        return Err("Use the plain world for the pond or material fixture".into());
    }
    if trial || showcase {
        if eco || !headless || layout.width != 320 || std::env::var_os("SANDCLOCK_PACK").is_some() {
            return Err("Use a native landscape headless scenario with bundled content".into());
        }
    }
    if trial {
        basin.pond();
        basin.measure()
    }
    let mut timer = sand::Timer::default();
    let mut ui = tools::Controls::from_menu(&basin.pack, host.menu.as_deref())?;
    ui.configure(host.clock, host.weather, host.festival, host.enabled || nye);
    if let Ok(v) = std::env::var("SANDCLOCK_SPEED") {
        ui.speed = v.parse()?;
        if !(1..=4).contains(&ui.speed) {
            return Err("Use 1..4 pixels per second".into());
        }
    }
    if pace {
        ui.speed = 4;
        ui.paused = true
    }

    ui.drift = pace || flag("--drift") && !trial;
    let viewport = Layout {
        width: pw,
        height: ph,
    };
    let mut stats = gpu::Stats::default();
    let mut gpu = if eco || flag("--cpu") || flag("--check") {
        None
    } else {
        gpu::Device::new(pw + 2, ph)
    };
    if !eco && gpu.is_none() && !flag("--check") {
        eprintln!("Software renderer");
        if flag("--require-gpu") {
            return Err("GPU unavailable".into());
        }
    }

    let mut idle = Instant::now();
    let mut mode = 0;

    let preview = headless || flag("--preview");
    let smoke = flag("--smoke") || pace;
    let path = std::env::var_os("SANDCLOCK_SAVE")
        .map(std::path::PathBuf::from)
        .filter(|_| eco && !preview && !smoke);
    let mut world = path
        .as_deref()
        .map(storage::load)
        .transpose()?
        .unwrap_or_else(World::new);
    if let Some(file) = std::env::var_os("SANDCLOCK_SPECIES") {
        world.species = species::Species::parse(&std::fs::read(file)?)?;
    }
    if std::env::var_os("SANDCLOCK_SPECIES").is_some() {
        basin.species = world.species;
    }
    let snapshot = std::env::var_os("SANDCLOCK_WORLD")
        .map(std::path::PathBuf::from)
        .filter(|_| !headless && !smoke && !demo && !eco && !nye && !material_lab);
    if let Some(file) = &snapshot {
        let source = std::env::var_os("SANDCLOCK_RESTORE").map(std::path::PathBuf::from);
        if let Some(src) = &source {
            if !src.is_file() || file.try_exists()? {
                return Err(
                    "Recovery needs an existing SC10 source and a fresh destination".into(),
                );
            }
        }
        snapshot::restore(source.as_ref().unwrap_or(file), &mut basin)?;
        ui.drift |= basin.drift
    }

    if flag("--check") {
        if !flag("--offline") {
            weather::validate_coords()?;
        }
        eprintln!("OK – world, modules, session, input bindings and menus");
        return Ok(());
    }
    if let Some(keys) = std::env::var_os("SANDCLOCK_KEYS") {
        let text = keys.to_str().ok_or("keys must be ASCII")?;
        if text.len() > 256 || text.split(',').count() > 32 {
            return Err("Maximum 32 key events".into());
        }
        for key in text.split(',') {
            if !inputs.send(key, &mut ui, &mut basin) {
                return Err(format!("Unmapped key {key}").into());
            }
        }
    }
    ui.sync_time(&basin);
    if headless && !eco {
        let runtime = Runtime {
            scenario,
            driver: Driver::Fixed,
            layout,
            session: &session,
            automatic: automatic_climate,
        };
        let clock = TickClock {
            minute: 600,
            day: day.unwrap_or(172),
            year: host.seasons,
            civil: None,
        };
        return headless::native(
            runtime,
            clock,
            headless::Options {
                frames,
                soak: flag("--soak"),
                still: flag("--still"),
                survey: flag("--survey"),
                travel,
                route,
                long_pond: extended,
            },
            basin,
            ui,
            gpu,
            stats,
        );
    }
    if headless {
        headless::terrarium(layout, world);
        return Ok(());
    }
    let watch = if !eco && !preview && !smoke && !nye && snapshot.is_none() && !flag("--no-reload")
    {
        home.clone()
            .map(|root| reload::Watch::start(root, layout, fixed_seed, material_lab))
            .transpose()?
    } else {
        None
    };
    let mut year = host.seasons;
    let enabled = Arc::new(std::sync::atomic::AtomicBool::new(
        ui.live && session.mode(0).is_none(),
    ));
    let may_use_network = !preview && !smoke && !nye && !flag("--offline");
    let provider = if may_use_network {
        weather::provider(enabled.clone())
    } else {
        Arc::new(AtomicUsize::new(if preview || smoke {
            0
        } else {
            weather::offline()
        }))
    };
    let el = EventLoop::new()?;
    let probe = el.create_window(Window::default_attributes().with_visible(false))?;
    for m in probe.available_monitors() {
        eprintln!(
            "monitor {:?} {:?} {}",
            m.position(),
            m.size(),
            m.scale_factor()
        )
    }
    if flag("--monitors") {
        return Ok(());
    }
    let target = std::env::var("SANDCLOCK_DISPLAY_XY")
        .ok()
        .map(|xy| {
            probe
                .available_monitors()
                .find(|m| {
                    let p = m.position();
                    format!("{},{}", p.x, p.y) == xy
                })
                .ok_or("requested display is absent")
        })
        .transpose()?;
    let mut attrs = Window::default_attributes()
        .with_title(format!("{title} · Sand Host {}", env!("CARGO_PKG_VERSION")))
        .with_inner_size(winit::dpi::PhysicalSize::new(pw as u32, ph as u32));
    if let Some(m) = target.as_ref() {
        let p = m.position();
        let size = m.size();
        attrs = attrs
            .with_decorations(false)
            .with_position(winit::dpi::LogicalPosition::new(
                p.x as f64 / m.scale_factor(),
                p.y as f64 / m.scale_factor(),
            ))
            .with_inner_size(size.to_logical::<f64>(m.scale_factor()));
    }
    if flag("--fullscreen") {
        attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(target.clone())))
    }

    let window = Arc::new(el.create_window(attrs.with_visible(target.is_none()))?);
    if let Some(m) = target {
        if window.current_monitor().as_ref() != Some(&m) {
            return Err("Display mismatch".into());
        }
        if !flag("--cover") && !flag("--fullscreen") {
            let p = m.position();
            let size = m.size();
            let k = m.scale_factor();
            let _ = window
                .request_inner_size(winit::dpi::LogicalSize::new(pw as f64 / k, ph as f64 / k));
            window.set_outer_position(winit::dpi::LogicalPosition::new(
                (p.x as f64 + (size.width as f64 - pw as f64) / 2.) / k,
                (p.y as f64 + (size.height as f64 - ph as f64) / 2.) / k,
            ));
            if window.current_monitor().as_ref() != Some(&m) {
                return Err("Display changed".into());
            }
        }
        window.set_visible(true);
    }
    drop(probe);
    let context = softbuffer::Context::new(window.clone())?;
    let mut surface = softbuffer::Surface::new(&context, window.clone())?;
    let mut frame: usize = 0;
    let mut mouse_down = false;
    let mut cursor = None;
    let mut touch_time = None;
    let start = Instant::now();
    let mut last = start;
    let mut next = start;
    let mut previous = None;
    let mut probe = measure::Probe::default();
    let cam_start = basin.origin + basin.camera as u64;
    let mut camera_time = start;
    let mut intervals = Vec::<u128>::new();
    let mut display_errors = 0u32;
    el.run(move |event, el| match event {
        Event::WindowEvent { event, .. } => match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event: k, .. } if k.state.is_pressed() && !k.repeat => {
                idle = Instant::now();
                match k.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        if !ui.escape() {
                            el.exit()
                        }
                    }
                    Key::Named(NamedKey::Space) if !eco => {
                        inputs.send("space", &mut ui, &mut basin);
                    }
                    Key::Named(NamedKey::Space) => ui.weather = None,
                    Key::Character(c) if !eco => {
                        inputs.send(&c.to_ascii_lowercase(), &mut ui, &mut basin);
                    }
                    _ => (),
                }
            }
            WindowEvent::Focused(false)
            | WindowEvent::Resized(_)
            | WindowEvent::CursorLeft { .. } => {
                if !matches!(event, WindowEvent::CursorLeft { .. }) || mouse_down {
                    ui.cancel()
                }
                cursor = None;
                mouse_down = false;
            }
            WindowEvent::CursorMoved { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::MouseInput {
                button: MouseButton::Left,
                ..
            } => {
                let (id, phase, position) = match event {
                    WindowEvent::Touch(t) => {
                        touch_time = Some(Instant::now());
                        mouse_down = false;
                        (t.id, t.phase, Some(t.location))
                    }
                    WindowEvent::CursorMoved { position, .. } => {
                        cursor = Some(position);
                        if !mouse_down {
                            return;
                        }
                        (u64::MAX, TouchPhase::Moved, cursor)
                    }
                    WindowEvent::MouseInput { state, .. } => {
                        if touch_time.is_some_and(|last: Instant| {
                            last.elapsed() < Duration::from_millis(450)
                        }) {
                            return;
                        }
                        mouse_down = state.is_pressed();
                        (
                            u64::MAX,
                            if mouse_down {
                                TouchPhase::Started
                            } else {
                                TouchPhase::Ended
                            },
                            cursor,
                        )
                    }
                    _ => unreachable!(),
                };
                let size = window.inner_size();
                let point = position
                    .and_then(|p| viewport.map(size.width as usize, size.height as usize, p.x, p.y))
                    .map(|(x, y)| {
                        ui.subpixel = (x % 4, y % 4);
                        (x / 4, y / 4)
                    });
                if !eco {
                    idle = Instant::now();
                    ui.input(layout, &mut basin, id, phase, point)
                } else if phase == TouchPhase::Started && point.is_some() {
                    let automatic = if preview {
                        frame / 120 % 6
                    } else {
                        weather::resolved(provider.load(Ordering::Relaxed), basin.seed, basin.tick)
                            & 255
                    };
                    ui.weather = Some((ui.weather.unwrap_or(automatic) + 1) % 6)
                }
            }
            WindowEvent::RedrawRequested if Instant::now() >= next => {
                next = Instant::now() + Duration::from_millis(if eco { 67 } else { 33 });
                let now = Instant::now();
                if pace {
                    ui.paused = frame < 45
                }
                if !eco && !ui.paused && !ui.drawing() {
                    if !lag || frame % 5 == 0 {
                        basin.prefetch()
                    }
                    let size = window.inner_size();
                    let span = viewport
                        .bounds(size.width as usize, size.height as usize)
                        .2
                        .max(pw);
                    // Never accumulate a backlog of presentation steps.
                    let cap = (1_800_000_000u64 * pw as u64
                        / (span as u64 * basin.half_pixels_per_second()))
                    .min(65_000_000);
                    if display_errors == 0 {
                        basin.camera_dt((now - camera_time).as_nanos().min(cap as u128) as u64)
                    }
                }
                camera_time = now;
                let size = window.inner_size();
                if let (Some(a), Some(b)) =
                    (size.width.try_into().ok(), size.height.try_into().ok())
                {
                    let time = if nye {
                        calendar::preview(basin.tick).minute
                    } else if demo {
                        600 + (basin.tick % 1000) as usize / 500
                    } else {
                        local() as usize
                    };
                    stats.scaled =
                        !eco && (size.width as usize != pw || size.height as usize != ph);
                    ui.sync_time(&basin);
                    let pixels = if eco {
                        let mode = ui.weather.unwrap_or(if preview {
                            frame / 120 % 6
                        } else {
                            weather::resolved(
                                provider.load(Ordering::Relaxed),
                                basin.seed,
                                basin.tick,
                            ) & 255
                        });
                        if frame.is_multiple_of(if preview { 3 } else { 75 }) {
                            world.step(mode)
                        }
                        art::draw(
                            layout,
                            &world,
                            if preview {
                                ((300 + (frame % 720) * 2) % 1440) as i32
                            } else {
                                local()
                            },
                            (frame % 10000000) as i32,
                            mode,
                        )
                    } else {
                        gpu::frame(&basin, &ui, layout, time, mode, &mut gpu, &mut stats)
                    };
                    let handoff = Instant::now();
                    let present = (|| {
                        surface.resize(a, b)?;
                        let mut buf = surface.buffer_mut()?;
                        if eco {
                            layout.scale(
                                &pixels,
                                &mut buf,
                                size.width as usize,
                                size.height as usize,
                            )
                        } else if size.width as usize == pw && size.height as usize == ph {
                            buf.copy_from_slice(&pixels)
                        } else {
                            viewport.project(
                                &basin,
                                &stats.mask,
                                &pixels,
                                &mut buf,
                                size.width as usize,
                                size.height as usize,
                            )
                        }
                        if pace || trace && frame <= 600 {
                            probe.observe(
                                &buf,
                                size.width as usize,
                                size.height as usize,
                                viewport,
                                ui.paused,
                            )
                        }
                        buf.present()
                    })();
                    if let Err(err) = present {
                        display_errors = display_errors.saturating_add(1);
                        if display_errors.is_power_of_two() {
                            eprintln!("Presentation failure {display_errors} — {err}")
                        }
                        next = Instant::now() + Duration::from_millis(250);
                        return;
                    }
                    if stats.handoff.len() < 4096 {
                        stats.handoff.push(handoff.elapsed().as_secs_f64() * 1000.)
                    }
                    display_errors = 0;
                    if frame == 0 && smoke {
                        eprintln!("buffer {}x{}", size.width, size.height)
                    }
                    frame = frame.wrapping_add(1);
                    if smoke || trace && frame <= 600 {
                        let now = Instant::now();
                        if let Some(t) = previous {
                            intervals.push(now.duration_since(t).as_micros())
                        }
                        previous = Some(now)
                    }
                    if trace && !pace && frame <= 600 {
                        probe.record(&basin, frame, *intervals.last().unwrap_or(&0));
                    }
                    if pace {
                        probe.record(&basin, frame, *intervals.last().unwrap_or(&0));
                        if basin.origin + basin.camera as u64 >= cam_start + 259
                            || start.elapsed() > Duration::from_secs(125)
                        {
                            stats.report(basin.chunks.work.len());
                            el.exit()
                        }
                    } else if smoke && frame == 180 {
                        intervals.sort_unstable();
                        eprintln!(
                            "Present intervals us p95 {} p99 {} over50ms {}",
                            intervals[170],
                            intervals[177],
                            intervals.iter().filter(|v| **v > 50000).count()
                        );
                        stats.report(basin.chunks.work.len());
                        println!(
                            "Presented 180 frames at {}x{} in {:?}, {} ticks",
                            size.width,
                            size.height,
                            start.elapsed(),
                            basin.tick
                        );
                        el.exit()
                    }
                    if frame.is_multiple_of(4500) {
                        if let Some(p) = &path {
                            if let Err(e) = storage::save(p, &world) {
                                eprintln!("{e}")
                            }
                        }
                    }
                }
            }
            _ => (),
        },
        Event::AboutToWait => {
            if !eco {
                if let Some(outcome) = watch.as_ref().and_then(reload::Watch::poll) {
                    match outcome {
                        Ok(mut candidate) => {
                            let stage_unchanged = !material_lab || active_stage == candidate.stage;
                            let new_time = (session.time() != candidate.session.time())
                                .then(|| candidate.session.time());
                            let preserved =
                                candidate.apply_world(&mut basin, stage_unchanged, new_time);
                            candidate.controls.paused = ui.paused;
                            candidate.controls.drift = ui.drift;
                            candidate.controls.speed = ui.speed;
                            candidate.controls.weather = ui.weather;
                            ui = candidate.controls;
                            inputs = candidate.inputs;
                            session = candidate.session;
                            year = candidate.seasons;
                            active_stage = candidate.stage;
                            window.set_title(&format!(
                                "{} · Sand Host {}",
                                candidate.title,
                                env!("CARGO_PKG_VERSION")
                            ));
                            eprintln!(
                                "Mod reloaded — {}",
                                if preserved {
                                    "world retained"
                                } else {
                                    "new world from updated rules"
                                }
                            );
                        }
                        Err(err) => {
                            eprintln!("Mod not reloaded — previous valid world retained: {err}")
                        }
                    }
                }
                let now = Instant::now();
                let civil = calendar::system();
                let clock = TickClock {
                    minute: if nye {
                        calendar::preview(basin.tick).minute
                    } else if demo {
                        600
                    } else {
                        civil.minute
                    },
                    day: day.unwrap_or_else(|| civil.ordinal()),
                    year,
                    civil: Some(civil),
                };
                // Keep lighting responsive while paused, without advancing physics.
                clock.illuminate(&mut basin);
                if idle.elapsed() >= Duration::from_secs(30) {
                    ui.dismiss();
                    idle = now;
                }
                timer.paused = ui.paused;
                Runtime::sync_controls(&mut basin, &ui);
                enabled.store(ui.live && session.mode(0).is_none(), Ordering::Relaxed);
                let runtime = Runtime {
                    scenario,
                    driver: Driver::Window,
                    layout,
                    session: &session,
                    automatic: automatic_climate,
                };
                for _ in 0..timer.advance(now - last) {
                    let sample = provider.load(Ordering::Relaxed);
                    match runtime.tick(&mut basin, &mut ui, clock, sample) {
                        Ok((weather, elapsed)) => {
                            mode = weather;
                            stats.sample(&basin, elapsed);
                        }
                        Err(err) => {
                            eprintln!("Simulation stopped: {err}");
                            el.exit();
                            return;
                        }
                    }
                }
                last = now;
            }
            if Instant::now() >= next {
                window.request_redraw()
            }
            el.set_control_flow(ControlFlow::WaitUntil(if eco {
                next
            } else {
                next.min(last + Duration::from_millis(20))
            }));
        }
        Event::LoopExiting => {
            if let Some(file) = &snapshot {
                if let Err(e) = snapshot::save(file, &basin) {
                    eprintln!("World save failed {e}")
                }
            }
            if let Some(p) = &path {
                if let Err(e) = storage::save(p, &world) {
                    eprintln!("{e}")
                }
            }
        }
        _ => (),
    })?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay() {
        let mut a = World::new();
        let mut b = World::new();
        for i in 0..10000 {
            a.step(i % 6);
            b.step(i % 6);
            assert_eq!(a, b);
            assert!(a.animals.len() <= 15);
            if i % 100 == 0 {
                b = World::decode(&serde_json::to_vec(&b).unwrap()).unwrap()
            }
        }
    }
    #[test]
    fn portrait() {
        let w = World::new();
        for m in 0..6 {
            let src = art::draw(Layout::TALL, &w, 360 + m as i32 * 180, 5, m);
            let mut panel = vec![0; 400 * 1280];
            Layout::TALL.scale(&src, &mut panel, 400, 1280);
            for y in 0..1280 {
                assert_eq!(panel[y * 400 + 399], src[y / 4 * 100 + 99])
            }
            Layout::TALL.scale(&src, &mut panel, 1280, 400);
            assert_eq!(panel[0], 0);
            assert_ne!(panel[640], 0)
        }
    }
    #[test]
    fn interrupted_save() {
        let p = std::env::temp_dir().join(format!("sandclock-test-{}", std::process::id()));
        std::fs::create_dir(&p).unwrap();
        let file = p.join("state");
        let mut w = World::new();
        w.step(1);
        storage::save(&file, &w).unwrap();
        let tmp = file.with_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&tmp, b"SC1\n{").unwrap();
        assert!(storage::load(&tmp).is_err());
        assert!(storage::save(&file, &World::new()).is_err());
        assert_eq!(storage::load(&file).unwrap(), w);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_file(tmp).unwrap();
        std::fs::remove_dir(p).unwrap()
    }
}

// An empty content root has no clock, weather provider, simulation or HUD.
#[allow(deprecated)]
fn empty_scene(w: usize, h: usize) -> Result<(), Box<dyn std::error::Error>> {
    let flag = |name: &str| std::env::args().any(|a| a == name);
    eprintln!("No JSON content. Empty scene.");
    if flag("--check") || flag("--headless") || flag("--frames") {
        if flag("--frames") {
            use std::io::Write;
            let mut stdout = std::io::stdout().lock();
            let black = vec![0u8; w * h * 4];
            for _ in 0..if flag("--still") { 1 } else { 300 } {
                stdout.write_all(&black)?
            }
        }
        return Ok(());
    }
    let el = EventLoop::new()?;
    let mut attrs = Window::default_attributes()
        .with_title(concat!("Sand Host ", env!("CARGO_PKG_VERSION")))
        .with_inner_size(winit::dpi::PhysicalSize::new(w as u32, h as u32));
    if flag("--fullscreen") {
        attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)))
    }
    let win = Arc::new(el.create_window(attrs)?);
    let ctx = softbuffer::Context::new(win.clone())?;
    let mut surface = softbuffer::Surface::new(&ctx, win.clone())?;
    el.run(move |event, el| {
        if let Event::WindowEvent { event, .. } = event {
            match event {
                WindowEvent::CloseRequested => el.exit(),
                WindowEvent::KeyboardInput { event, .. }
                    if event.logical_key == Key::Named(NamedKey::Escape) =>
                {
                    el.exit()
                }
                WindowEvent::Resized(_) => win.request_redraw(),
                WindowEvent::RedrawRequested => {
                    let size = win.inner_size();
                    if let (Some(w), Some(h)) = (
                        std::num::NonZeroU32::new(size.width),
                        std::num::NonZeroU32::new(size.height),
                    ) {
                        if surface
                            .resize(w, h)
                            .and_then(|_| {
                                let mut buf = surface.buffer_mut()?;
                                buf.fill(0);
                                buf.present()
                            })
                            .is_err()
                        {
                            el.exit()
                        }
                    }
                }
                _ => (),
            }
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod live_reload_contract {
    #[test]
    fn in_place_policy_is_explicit() {
        use crate::{content::Pack, reload::compatible};
        let base = Pack::embedded();
        let mut next = base.clone();
        next.palette.sky = 17;
        assert!(
            compatible(&base, &next),
            "visual edits preserve the existing grid"
        );
        next.scene.seed ^= 1;
        assert!(
            !compatible(&base, &next),
            "a new world seed requires new terrain"
        );
    }
}

pub mod script_mod;

pub mod script_scene;

pub mod core_scene;

#[cfg(feature = "gpu-lab")]
pub mod vulkan_window;
