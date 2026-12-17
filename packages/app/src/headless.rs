//! Offline frame export, diagnostics and the legacy terrarium adapter.
use crate::{
    art, calendar, gpu,
    model::World,
    runtime::{Clock, Runtime, Scenario},
    sand::{Basin, Cell},
    tools::Controls,
    weather, Layout,
};
use std::{
    io::{BufWriter, Write},
    time::{Duration, Instant},
};

pub(crate) struct Options {
    pub frames: bool,
    pub soak: bool,
    pub still: bool,
    pub survey: bool,
    pub travel: bool,
    pub route: bool,
    pub long_pond: bool,
}

pub(crate) fn native(
    runtime: Runtime<'_>,
    clock: Clock,
    options: Options,
    mut basin: Basin,
    mut ui: Controls,
    mut gpu: Option<gpu::Device>,
    mut stats: gpu::Stats,
) -> Result<(), Box<dyn std::error::Error>> {
    let layout = runtime.layout;
    let (pw, _) = layout.panel();
    let mut mode = 0;
    let trial = matches!(runtime.scenario, Scenario::Pond { .. });
    let lab = runtime.scenario == Scenario::Contact;
    let grow = runtime.scenario == Scenario::Growth;
    let demo = runtime.scenario == Scenario::Exhibit;
    let nye = runtime.scenario == Scenario::Annual;
    let Options {
        frames,
        travel,
        route,
        long_pond: extended,
        ..
    } = options;
    let mut hash = 0u64;
    let input = if demo { 0 } else { weather::offline() };
    let started = Instant::now();
    let mut out = BufWriter::new(std::io::stdout().lock());
    let soak = options.soak;
    let minutes = if soak {
        std::env::var("SANDCLOCK_TEST_MINUTES")
            .ok()
            .map(|s| s.parse::<u64>())
            .transpose()?
            .unwrap_or(0)
    } else {
        0
    };
    if minutes > 480 || soak && (frames || runtime.scenario != Scenario::World || ui.paused) {
        return Err("Use --headless --soak alone for 0–480 minutes".into());
    }
    let count = if minutes > 0 {
        minutes * 300
    } else if soak {
        12000
    } else if options.still {
        1
    } else if options.survey {
        1200
    } else if travel {
        990
    } else {
        300
    };
    let mut costs = vec![];
    let mut block = Instant::now();
    for frame in 0..count {
        let frame_start = Instant::now();
        if options.survey && frame > 0 {
            basin.scroll()
        }
        let target = if minutes > 0 {
            (frame + 1) * 10
        } else {
            (frame + 1)
                * if extended {
                    9000
                } else if trial {
                    2500
                } else {
                    1000
                }
                / 300
        };
        while !ui.paused && basin.tick < target {
            let (weather, elapsed) = runtime.tick(&mut basin, &mut ui, clock, input)?;
            mode = weather;
            stats.sample(&basin, elapsed);
            if trial
                && (if extended {
                    [900, 2500, 4000, 5000, 5500, 7000, 9000].contains(&basin.tick)
                } else {
                    [500, 900, 1400, 1900, 2500].contains(&basin.tick)
                })
            {
                basin.measure()
            }
        }
        if grow && frame % 25 == 0 {
            eprintln!(
                "growth tick={} biomass={}",
                basin.tick,
                basin.plants.iter().map(|&p| p as usize).sum::<usize>()
            );
        }
        if lab && frame % 25 == 0 {
            let target = basin
                .pack
                .materials
                .iter()
                .find(|m| m.name == "IRON")
                .and_then(|m| {
                    basin
                        .pack
                        .reactions
                        .iter()
                        .find(|r| r.input == m.id && r.contact == Some(basin.pack.water))
                })
                .ok_or("lab requires a water contact rule")?
                .output;
            eprintln!(
                "lab tick={} changed={}",
                basin.tick,
                basin
                    .cells
                    .iter()
                    .filter(|c| **c == basin.element(target))
                    .count()
            )
        }
        if options.survey && frame % 60 == 0 {
            let deep = basin.cells[basin.w * 320..]
                .iter()
                .filter(|c| **c == Cell::Water)
                .count();
            eprintln!(
                "section,{frame},{deep},{},{}",
                basin.eroded, basin.chunks.active
            );
        }
        if travel || options.survey {
            eprintln!("camera,{},{}", frame, basin.origin + basin.camera as u64)
        }
        if route && frame % 15 == 0 {
            if let Some(a) = basin.animals.first() {
                eprintln!("route,{},{},{},{},{}", basin.tick, a.x, a.y, a.rear, a.food)
            }
        }
        let panel = gpu::frame(
            &basin,
            &ui,
            layout,
            if nye {
                calendar::preview(basin.tick).minute
            } else {
                600 + basin.tick as usize / 500
            },
            mode,
            &mut gpu,
            &mut stats,
        );
        if frames {
            for row in panel.chunks(pw) {
                let mut bytes = [0u8; 5120];
                for (p, b) in row.iter().zip(bytes.as_chunks_mut::<4>().0.iter_mut()) {
                    b.copy_from_slice(&p.to_le_bytes())
                }
                out.write_all(&bytes[..pw * 4])?
            }
        }
        for &p in &panel {
            hash = hash.wrapping_mul(31).wrapping_add(p as u64)
        }
        costs.push(frame_start.elapsed().as_micros());
        if minutes > 0 {
            let until = started + Duration::from_millis((frame + 1) * 200);
            if let Some(wait) = until.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait)
            }
            if started.elapsed() > Duration::from_secs(minutes * 60 + 2) {
                eprintln!("Paced run stopped after wall-time limit");
                break;
            }
        }
        if soak && frame % 600 == 599 {
            let mut ms = costs[costs.len() - 600..].to_vec();
            ms.sort_unstable();
            eprintln!(
                "block,{},{},{},{},{},{},{},{},{},{},{},{}",
                frame + 1,
                basin.tick,
                block.elapsed().as_millis(),
                ms[569],
                ms[593],
                ms[599],
                ms.iter().filter(|v| **v > 50000).count(),
                basin.origin + basin.camera as u64,
                basin.animals.len(),
                basin.plants.iter().filter(|p| **p > 0).count(),
                basin.chunks.active,
                basin.chunks.skipped
            );
            eprintln!(
                "biology,{},{},{},{},{},{},{}",
                basin.tick,
                basin.counts.drinks,
                basin.grazed,
                basin.counts.sprouted,
                basin.counts.litter,
                basin.bank.iter().map(|&v| v as u64).sum::<u64>(),
                basin.plants[basin.camera..basin.camera + basin.view]
                    .iter()
                    .filter(|&&v| v > 0)
                    .count()
            );
            block = Instant::now();
        }
    }
    costs.sort_unstable();
    eprintln!(
        "render_us p50={} p95={} p99={} max={} over50ms={} world_day={} minute={} rate={}",
        costs[costs.len() / 2],
        costs[costs.len() * 95 / 100],
        costs[costs.len() * 99 / 100],
        costs.last().unwrap(),
        costs.iter().filter(|&&c| c > 50000).count(),
        basin.time.day(172),
        basin.time.minute(600),
        basin.time.rate
    );
    stats.report(basin.chunks.work.len());
    eprintln!(
        "drips={} pending={}",
        basin.drips,
        basin.seep.iter().filter(|v| **v > 0).count()
    );
    eprintln!("{} ticks, {count} native frames in {:?}, digest {hash:016x}, water in {}, absorbed {}, grazed {}, sand +{} -{}",basin.tick,started.elapsed(),basin.water_in,basin.absorbed,basin.grazed,basin.sand_in,basin.sand_out);
    Ok(())
}

pub(crate) fn terrarium(layout: Layout, mut world: World) {
    let (pw, ph) = layout.panel();
    let mut hash = 0u64;
    let mut panel = vec![0; 400 * 1280];
    for frame in 0..720 {
        let mode = frame / 120;
        if frame % 3 == 0 {
            world.step(mode)
        }
        let pixels = art::draw(
            layout,
            &world,
            ((300 + (frame % 720) * 2) % 1440) as i32,
            frame as i32,
            mode,
        );
        if frame % 120 == 119 {
            layout.scale(&pixels, &mut panel, pw, ph);
            for &p in &panel {
                hash = hash.wrapping_mul(31).wrapping_add(p as u64)
            }
        }
    }
    println!("720 frames, {} steps, digest {hash:016x}", world.tick);
}
