use crate::sand::{Basin, Cell::*};
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Guilds {
    pub grazer_thirst: u8,
    pub grazer_speed: u8,
    pub insect_speed: u8,
    pub insect_range: u16,
    pub seed_interval: u16,
    pub insects: u8,
    #[serde(default = "one")]
    pub root_buffer: u8,
    #[serde(default = "one")]
    pub soil_buffer: u8,
}
fn one() -> u8 {
    1
}
impl Guilds {
    pub fn valid(&self) -> bool {
        (5..=90).contains(&self.grazer_thirst)
            && (1..=6).contains(&self.grazer_speed)
            && (1..=10).contains(&self.insect_speed)
            && (16..=512).contains(&self.insect_range)
            && (3..=200).contains(&self.seed_interval)
            && (1..=32).contains(&self.insects)
            && (1..=40).contains(&self.root_buffer)
            && (1..=12).contains(&self.soil_buffer)
    }
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Insect {
    pub x: usize,
    pub dir: i32,
    pub pollen: bool,
    pub age: u32,
}
#[derive(Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Counters {
    pub evaporated: u64,
    pub carried: u64,
    pub sprouted: u64,
    pub litter: u64,
    pub drinks: u64,
    pub floated: u64,
}
impl Basin {
    pub fn insects(&mut self) {
        let g = &self.pack.guilds;
        let start = self.camera;
        let end = start + self.view;
        if self.bugs.len() < g.insects as usize {
            let x = start + crate::chunks::hash(self.seed, self.tick) as usize % self.view;
            self.bugs.push(Insect {
                x,
                dir: 1,
                pollen: false,
                age: 0,
            })
        }
        for k in 0..self.bugs.len() {
            let mut b = self.bugs[k].clone();
            b.age = b.age.wrapping_add(1);
            let r = g.insect_range as usize;
            let zone = b.x.saturating_sub(r).max(start)..(b.x + r).min(end);
            let target = zone
                .filter(|&x| self.plants[x] > 35 && x.abs_diff(b.x) > 5)
                .min_by_key(|&x| x.abs_diff(b.x));
            if !b.pollen {
                if let Some(x) = target {
                    b.dir = if x > b.x { 1 } else { -1 }
                }
            }
            for _ in 0..g.insect_speed {
                if b.x <= start {
                    b.dir = 1
                }
                if b.x + 1 >= end {
                    b.dir = -1
                }
                b.x = (b.x as i32 + b.dir).clamp(start as i32, end as i32 - 1) as usize;
                if self.plants[b.x] > 32 && !b.pollen {
                    b.pollen = true
                }
            }
            if b.pollen && b.age.is_multiple_of(g.seed_interval as u32) {
                let i = self.floor[b.x].saturating_sub(32) * self.w + b.x;
                if self.cells[i] == Air {
                    self.cells[i] = Seed;
                    self.chunks.wake(b.x, i / self.w);
                    self.counts.carried += 1;
                    b.pollen = false
                }
            }
            self.bugs[k] = b
        }
    }
    fn retain_water(&mut self, x: usize) {
        self.absorbed += 1;
        self.moisture[x] = self.moisture[x].saturating_add(55)
    }
    fn infiltrate(&mut self, x: usize) {
        if let Some(g) = &self.pack.geology {
            let (rate, delay) = g.seep();
            let draw = crate::chunks::hash(
                self.seed ^ 0xad38 ^ (self.tick as u32).rotate_left(11),
                self.origin + x as u64,
            );
            if self.seep[x] == 0 && draw % 100 < rate {
                self.seep[x] = delay;
                return;
            }
        }
        self.retain_water(x)
    }
    fn percolate(&mut self, x: usize) {
        self.seep[x] = self.seep[x].saturating_sub(5);
        if self.seep[x] != 0 {
            return;
        }
        // Only search when a stored drop matures. Never drill or bypass a flooded ceiling.
        let mut rock = false;
        for y in self.floor[x]..self.h {
            let i = y * self.w + x;
            match self.cells[i] {
                Rock => rock = true,
                Sand(_) => rock = false,
                Air if rock => {
                    self.install(i, Water);
                    self.chunks.wake(x, y);
                    self.drips += 1;
                    return;
                }
                _ => break,
            }
        }
        self.retain_water(x)
    }
    pub fn biology(&mut self) {
        let mut last_wet = None;
        let lo = self.camera.saturating_sub(24);
        let hi = (self.camera + self.view + 24).min(self.w);
        for x in lo..hi {
            if self.depth[x] > 0 {
                last_wet = Some(x)
            }
            if last_wet.is_some_and(|a| x - a < 20) {
                self.moisture[x] = self.moisture[x].max(95)
            }
        }
        last_wet = None;
        for x in (lo..hi).rev() {
            if self.seep[x] > 0 {
                self.percolate(x)
            }
            if self.depth[x] > 0 {
                last_wet = Some(x)
            }
            if last_wet.is_some_and(|a| a - x < 20) {
                self.moisture[x] = self.moisture[x].max(95)
            }
            let y = self.floor[x];
            if y == 0 || y >= self.h {
                continue;
            }
            let site = self.sites[x];
            let temp = site.temperature as i32 + self.season as i32 + self.sun as i32 / 8 - 8;
            let loss = 1 + (temp.max(0) as u32 * self.sun as u32 / 12000) + u32::from(self.wind);
            // Staggered storage loss. Deep roots outlast one short dry spell.
            let key = crate::chunks::hash(self.seed ^ 0xb106, self.origin + x as u64) as u64;
            let soil = u64::from(self.pack.guilds.soil_buffer);
            let interval = if self.sun < 34 { 20 * soil } else { soil };
            let drying = if !(self.tick / 5 + key).is_multiple_of(interval) {
                0
            } else {
                (loss * site.evaporation as u32).div_ceil(4).min(8) as u8
            };
            if self.depth[x] > 0 {
                let i = (y - self.depth[x]) * self.w + x;
                let chance =
                    crate::chunks::hash(self.seed ^ (self.tick as u32), self.origin + x as u64)
                        % 1000;
                let infiltration = if self.depth[x] > 2 {
                    1 + site.permeability as u32 / 15
                } else {
                    95 + site.permeability as u32 * 2
                };
                if chance < infiltration + loss * 2 && self.cells[i] == Water {
                    self.cells[i] = Air;
                    self.chunks.wake(x, i / self.w);
                    if chance >= infiltration {
                        self.counts.evaporated += 1;
                        self.sky.vapor(x.saturating_sub(self.camera) / 8)
                    } else {
                        self.infiltrate(x)
                    }
                }
            }
            self.moisture[x] = self.moisture[x].saturating_sub(drying);
            let i = (y - 1) * self.w + x;
            if self.cells[i] == Seed {
                self.cells[i] = Air;
                self.chunks.wake(x, y - 1);
                self.bank[x] = self.bank[x].saturating_add(1)
            }
            let scene = &self.pack.scene;
            let good = self.sun >= scene.light_min
                && (scene.temperature[0]..=scene.temperature[1]).contains(&temp)
                && self.depth[x] < scene.flood_depth
                && self.moisture[x] >= scene.water_min;
            let p = self.plants[x];
            if p > 0 {
                if !good && (self.depth[x] >= scene.flood_depth || self.moisture[x] < 15) {
                    let buffer = u64::from(self.pack.guilds.root_buffer);
                    let period = if self.depth[x] >= scene.flood_depth {
                        1
                    } else if p < 16 {
                        (buffer / 4).max(1)
                    } else {
                        buffer + key % (1 + buffer / 3)
                    };
                    if !(self.tick / 5 + key).is_multiple_of(period) {
                        continue;
                    }
                    self.plants[x] = p.saturating_sub(2);
                    if self.plants[x] == 0 {
                        self.nutrients[x] = self.nutrients[x].saturating_add(32);
                        self.counts.litter += 1;
                        self.bank[x] = self.bank[x].saturating_add(1)
                    }
                } else if good && self.nutrients[x] > 0 {
                    self.plants[x] = (p + 2).min(100);
                    if p < 99 && p % 6 < 2 {
                        self.nutrients[x] -= 1
                    }
                    if p > 65 && crate::chunks::hash(self.seed ^ x as u32, self.tick) % 110 == 0 {
                        let target = (x + if self.wind { 22 } else { 9 }).min(hi - 1);
                        self.insert(target, y.saturating_sub(42), Seed)
                    }
                }
            } else if good
                && self.nutrients[x] >= 4
                && self.bank[x] > 0
                && self.plants[x.saturating_sub(6)..(x + 7).min(self.w)]
                    .iter()
                    .all(|&p| p == 0)
            {
                self.plants[x] = 3;
                self.bank[x] -= 1;
                self.counts.sprouted += 1
            }
        }
    }
}

#[test]
fn seep_delay_and_blocked_roof() {
    use crate::{content::Pack, geology::Geology, Layout};
    let mut p = Pack::parse(include_bytes!("../testdata/reference-home/core/world.json")).unwrap();
    let data = include_str!("../testdata/examples/geology/Karst/geology.json")
        .replace("\"seep_percent\": 65", "\"seep_percent\": 100");
    p.geology = Some(Geology::parse("test", data.as_bytes(), &p).unwrap());
    let mut b = Basin::native(Layout::WIDE, 42, p);
    let x = b.camera + 64;
    b.floor[x] = 210;
    for y in 210..250 {
        b.cells[y * b.w + x] = Rock
    }
    let i = 250 * b.w + x;
    b.cells[i] = Air;
    b.infiltrate(x);
    b.infiltrate(x);
    assert_eq!(b.absorbed, 1);
    for _ in 0..10 {
        b.percolate(x)
    }
    assert_eq!(b.cells[i], Air);
    b.percolate(x);
    assert_eq!(b.cells[i], Water);
    assert_eq!(b.drips, 1);
    b.infiltrate(x);
    for _ in 0..11 {
        b.percolate(x)
    }
    assert_eq!((b.drips, b.absorbed), (1, 2));
}
