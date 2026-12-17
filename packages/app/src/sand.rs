use crate::{
    chunks::{self, Chunks, CH, CW},
    Layout,
};
use std::time::Duration;
const STEP: Duration = Duration::from_millis(20);
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Timer {
    pending: Duration,
    pub paused: bool,
}
impl Timer {
    pub fn advance(&mut self, elapsed: Duration) -> usize {
        if self.paused {
            return 0;
        }
        self.pending += elapsed.min(STEP * 8);
        let n = (self.pending.as_millis() / 20) as u32;
        self.pending -= STEP * n;
        n as usize
    }
}
use crate::species::Species;
pub use sand_engine::Cell;
use Cell::*;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Animal {
    pub rear: bool,
    pub y: usize,
    pub moved: bool,
    pub thirst: u8,
    pub x: usize,
    pub dir: i32,
    pub age: i32,
    pub food: i32,
    pub fox: bool,
}
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Basin {
    pub meadow: Vec<u8>,
    pub speed: u8,
    pub phase: u64,
    pub time: crate::timeline::Time,
    pub pending: usize,
    pub sun: u8,
    pub season: i8,
    pub forcing: u32,
    pub bugs: Vec<crate::life::Insect>,
    pub bank: Vec<u8>,
    pub nutrients: Vec<u8>,
    pub counts: crate::life::Counters,
    pub pack: crate::content::Pack,
    pub sites: Vec<crate::content::Site>,
    pub shade: Vec<u8>,
    pub thermal: Vec<[u8; 2]>,
    exposure: Vec<u16>,
    pub wind: bool,

    pub chunks: Chunks,
    pub view: usize,
    pub camera: usize,
    pub origin: u64,
    pub drift: bool,
    pub exported_water: u64,

    pub sky: crate::sky::Sky,
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Cell>,
    moved: Vec<bool>,
    pub seed: u32,
    rng: u32,
    pub tick: u64,
    pub eroded: u64,
    pub sand_in: u64,
    pub sand_out: u64,
    pub water_in: u64,
    pub erased_water: u64,
    pub absorbed: u64,
    pub seep: Vec<u16>,
    pub drips: u64,
    pub floor: Vec<usize>,
    pub depth: Vec<usize>,
    pub moisture: Vec<u8>,
    pub plants: Vec<u8>,
    pub animals: Vec<Animal>,
    pub species: Species,
    pub grazed: u64,
}
impl Basin {
    fn random(&mut self, n: usize) -> usize {
        sand_engine::random_index(&mut self.rng, n)
    }
    #[cfg(test)]
    fn blank(w: usize, h: usize, seed: u32) -> Self {
        Self::allocate(w, h, seed, crate::content::Pack::embedded())
    }
    fn allocate(w: usize, h: usize, seed: u32, pack: crate::content::Pack) -> Self {
        Self {
            w,
            h,
            meadow: vec![0; w],
            speed: 3,
            phase: 0,
            time: Default::default(),
            pending: 0,
            sun: 180,
            season: 0,
            forcing: 0,
            bugs: Vec::new(),
            bank: vec![0; w],
            nutrients: vec![60; w],
            counts: Default::default(),
            pack,
            sites: vec![crate::content::Site::default(); w],
            shade: vec![0; w * h],
            thermal: vec![[0, 0]; w * h],
            exposure: vec![0; w * h],
            wind: false,
            chunks: Chunks::new(w, h),
            view: w,
            camera: 0,
            origin: 0,
            drift: false,
            exported_water: 0,
            sky: crate::sky::Sky::new(w, h, seed),
            cells: vec![Air; w * h],
            moved: vec![false; w * h],
            seed,
            rng: seed,
            tick: 0,
            eroded: 0,
            sand_in: 0,
            sand_out: 0,
            water_in: 0,
            erased_water: 0,
            absorbed: 0,
            seep: vec![0; w],
            drips: 0,
            floor: vec![h - 1; w],
            depth: vec![0; w],
            moisture: vec![0; w],
            plants: vec![0; w],
            animals: vec![],
            species: Species::default(),
            grazed: 0,
        }
    }

    pub fn native(layout: Layout, seed: u32, pack: crate::content::Pack) -> Self {
        let (view, h) = layout.panel();
        let mut b = Self::allocate(view + 7 * CW, h, seed, pack);
        b.view = view;
        b.camera = 3 * CW;
        b.sky = crate::sky::Sky::new(view / 4, h / 4, seed);
        b.generate(0);
        b.surface();
        b.species = b.pack.population.species;
        b.populate(0, b.pack.population.residents);
        b
    }
    fn populate(&mut self, epoch: u64, limit: usize) {
        let population = self.pack.population;
        let mut candidates = vec![];
        for x in self.camera + 12..self.camera + self.view - 12 {
            let gx = self.origin + x as u64;
            let site = self.sites[x];
            if self.depth[x] > 1 || self.floor[x] >= self.h || self.floor[x] < 15 {
                continue;
            }
            let draw = chunks::hash(self.seed ^ 0x0193 ^ epoch as u32, gx);
            let score = (draw % 1000) * (1 + site.habitat as u32);
            candidates.push((score, x))
        }
        candidates.sort_unstable_by(|a, b| b.cmp(a));
        for (_, x) in candidates {
            if self.animals.len() >= limit {
                return;
            }
            if self
                .animals
                .iter()
                .any(|a| a.x.abs_diff(x) < population.spacing)
            {
                continue;
            }
            let fox = chunks::hash(self.seed ^ 34 ^ epoch as u32, self.origin + x as u64) % 100
                < self.sites[x].predators as u32
                && !self.animals.iter().any(|a| a.fox);
            self.spawn(x, fox)
        }
    }
    fn soil(&self, x: usize, y: usize, top: bool) -> Cell {
        Sand(
            self.pack
                .soil(&self.sites[x], self.seed, self.origin + x as u64, y, top),
        )
    }
    fn generate(&mut self, first: usize) {
        self.columns(first, self.w)
    }
    fn columns(&mut self, first: usize, end: usize) {
        for x in first..end {
            let gx = self.origin + x as u64;
            let site = self.pack.site(self.seed, gx);
            let surface = self.pack.ground(&site, self.h);
            let tint = chunks::hash(self.seed ^ 138, gx);

            self.sites[x] = site;
            self.meadow[x] = if self.pack.trail.is_some_and(|t| t.lift(self.seed, gx) > 32)
                && chunks::hash(self.seed ^ 245, gx) % 100 < 4 + site.plants as u32 / 12
            {
                site.plants.max(12)
            } else {
                0
            };
            self.bank[x] = u8::from(
                chunks::hash(self.seed ^ 581, gx) % 100 < self.pack.population.seed_chance,
            );
            self.nutrients[x] = self.pack.population.nutrients;
            self.floor[x] = surface;
            self.depth[x] = 0;
            self.moisture[x] = site.wetness.saturating_add((tint % 25) as u8);
            self.plants[x] = if tint % 1000 < site.plants as u32 {
                (20 + tint % 65) as u8
            } else {
                0
            };
            let terrain = self.pack.terrain;
            let waterline = terrain.waterline * self.h / 100;
            let head = surface as i32 - waterline as i32
                + (site.pools as i32 - 45) / 2
                + (site.fields[1] as i32 - 5000) / 500;
            let pool = if self.pack.trail.is_some_and(|t| t.lift(self.seed, gx) < 20) {
                0
            } else {
                head.clamp(0, terrain.max_pool as i32) as usize
            };
            let section = self
                .pack
                .geology
                .as_ref()
                .map(|g| g.section(&self.pack, self.seed, gx, &site));
            if section.as_ref().is_some_and(|s| s.entrance()) {
                self.plants[x] = 0;
                self.bank[x] = 0;
            }
            for y in 0..self.h {
                self.shade[y * self.w + x] =
                    chunks::hash(self.seed ^ (y as u32).wrapping_mul(233), gx) as u8;
                self.exposure[y * self.w + x] = 0;
                self.thermal[y * self.w + x] = [0, 0];
                self.cells[y * self.w + x] = if let Some(sec) = &section {
                    let cell = sec.at((y * 400 / self.h) as i32, |top| self.soil(x, y, top));
                    self.sand_in += u64::from(matches!(cell, Sand(_)));
                    self.water_in += u64::from(cell == Water);
                    cell
                } else if y < surface && y + pool >= surface {
                    self.water_in += 1;
                    Water
                } else if y < surface {
                    Air
                } else if y < surface + site.depth as usize {
                    self.sand_in += 1;
                    self.soil(
                        x,
                        y,
                        (y - surface) * 100 < site.depth as usize * site.surface_fraction as usize,
                    )
                } else {
                    Rock
                };
            }
            if section.is_none() {
                self.ledge(x, gx, surface)
            }
            self.chunks.columns[x] = true;
        }
    }
    pub fn prefetch(&mut self) {
        if self.pending > 0 {
            let x = self.w - self.pending;
            self.columns(x, x + 1);
            self.pending -= 1
        }
    }
    pub fn scroll(&mut self) {
        if self.camera + 1 == 4 * CW && self.pending > 0 {
            return;
        }
        self.camera += 1;
        if self.camera < 4 * CW {
            return;
        }
        self.origin += CW as u64;
        self.camera -= CW;
        for row in self.cells.chunks_mut(self.w) {
            for c in &row[..CW] {
                match c {
                    Sand(_) => self.sand_out += 1,
                    Water => self.exported_water += 1,
                    _ => (),
                }
            }
            row.copy_within(CW.., 0)
        }
        for row in self.shade.chunks_mut(self.w) {
            row.copy_within(CW.., 0)
        }
        for row in self.exposure.chunks_mut(self.w) {
            row.copy_within(CW.., 0)
        }
        for row in self.thermal.chunks_mut(self.w) {
            row.copy_within(CW.., 0)
        }
        self.sites.copy_within(CW.., 0);
        self.bank.copy_within(CW.., 0);
        self.meadow.copy_within(CW.., 0);
        self.nutrients.copy_within(CW.., 0);
        self.bugs.retain_mut(|a| {
            if a.x < CW {
                return false;
            }
            a.x -= CW;
            true
        });
        self.chunks.shift();
        self.floor.copy_within(CW.., 0);
        self.depth.copy_within(CW.., 0);
        self.exported_water += self.seep[..CW].iter().filter(|v| **v > 0).count() as u64;
        self.seep.copy_within(CW.., 0);
        self.seep[self.w - CW..].fill(0);
        self.moisture.copy_within(CW.., 0);
        self.plants.copy_within(CW.., 0);
        self.animals.retain_mut(|a| {
            if a.x < CW {
                return false;
            }
            a.x -= CW;
            true
        });
        for y in 0..self.h {
            let end = (y + 1) * self.w;
            self.cells[end - CW..end].fill(Air)
        }
        self.pending = CW;
    }
    fn area(&self) -> std::ops::Range<usize> {
        self.camera.saturating_sub(24)..(self.camera + self.view + 24).min(self.w)
    }
    fn swap(&mut self, i: usize, j: usize) {
        self.particle_field().swap(i, j)
    }
    #[cfg(test)]
    pub fn new(layout: Layout, seed: u32) -> Self {
        let (w, h) = (layout.width, layout.height);
        let mut s = Self::blank(w, h, seed);
        let mut ridge = 0i32;
        let mut goal = 0i32;
        for x in 0..w {
            if x % 22 == 0 {
                goal = s.random(31) as i32 - 15
            }
            ridge += (goal - ridge).signum();
            let ground = (h as i32 * 7 / 10 + ridge) as usize;
            for y in ground..h {
                let cell = if y < ground + 11 {
                    Sand(((y + x / 26) / 3 % 4) as u8)
                } else {
                    Rock
                };
                s.insert(x, y, cell)
            }
            s.moisture[x] = (50 + s.random(135)) as u8;
            if s.random(8) == 0 {
                s.plants[x] = (12 + s.random(68)) as u8
            }
        }
        s.surface();
        for j in 0..(w / 36).max(4) {
            let x = s.random(w - 10) + 5;
            s.spawn(x, j == 0)
        }
        s
    }
    pub(crate) fn spawn(&mut self, x: usize, fox: bool) {
        let x = if self.view != self.w && self.h >= 400 {
            let Some(to) = (0..=48)
                .flat_map(|d| [x.saturating_sub(d), x + d])
                .find(|&to| {
                    to > 8
                        && to + 8 < self.w - self.pending
                        && self.depth[to] <= 1
                        && (to - 8..to + 8).all(|p| self.walkable(p, p + 1))
                })
            else {
                return;
            };
            to
        } else {
            x
        };
        self.animals.push(Animal {
            rear: false,
            y: self.floor[x],
            moved: false,
            thirst: 0,
            x,
            dir: 1,
            age: 0,
            food: 100,
            fox,
        })
    }
    pub(crate) fn insert(&mut self, x: usize, y: usize, c: Cell) {
        let i = y * self.w + x;
        if self.cells[i] == Air {
            if matches!(c, Sand(_)) {
                self.sand_in += 1
            }
            if c == Water {
                self.water_in += 1
            }
            self.install(i, c);
            self.chunks.wake(x, y);
        }
    }
    pub(crate) fn rules_reloaded(&mut self) {
        self.exposure.fill(0);
        self.chunks.awake.fill(true);
    }
    fn particle_field(&mut self) -> sand_engine::ParticleField<'_> {
        sand_engine::ParticleField {
            w: self.w,
            h: self.h,
            cells: &mut self.cells,
            shade: &mut self.shade,
            thermal: &mut self.thermal,
            exposure: &mut self.exposure,
            moved: &mut self.moved,
            chunks: &mut self.chunks,
            rng: &mut self.rng,
            sand_in: &mut self.sand_in,
            sand_out: &mut self.sand_out,
            eroded: &mut self.eroded,
            floated: &mut self.counts.floated,
            materials: &self.pack.materials,
            reactions: &self.pack.reactions,
            water: self.pack.water,
            seed: self.seed,
            origin: self.origin,
            tick: self.tick,
            wind: self.wind,
            erosion: self
                .pack
                .geology
                .as_ref()
                .map(crate::geology::Geology::erosion),
        }
    }

    pub fn element(&self, id: u8) -> Cell {
        sand_engine::element(&self.pack.materials[id as usize])
    }

    fn material(&self, cell: Cell) -> Option<u8> {
        sand_engine::material(cell, self.pack.water)
    }

    pub(crate) fn install(&mut self, i: usize, cell: Cell) {
        self.particle_field().install(i, cell)
    }

    #[cfg(test)]
    fn react(&mut self, i: usize, id: u8) -> bool {
        self.particle_field().react(i, id)
    }

    fn physics(&mut self) {
        let area = self.area();
        self.particle_field().step(area);
    }
    fn surface(&mut self) {
        for x in 0..self.w {
            if !std::mem::take(&mut self.chunks.columns[x]) {
                continue;
            }
            let mut y = self.h;
            while y > 0 && self.cells[(y - 1) * self.w + x].solid() {
                y -= 1
            }
            if self.view != self.w && self.h >= 400 {
                // An exposed shelf must be backed by structural rock.
                for t in 0..y {
                    if self.cells[t * self.w + x] == Rock {
                        y = t;
                        while y > 0 && self.cells[(y - 1) * self.w + x].solid() {
                            y -= 1
                        }
                        break;
                    }
                }
            }
            if y.abs_diff(self.floor[x]) > 3 && self.tick > 0 {
                self.plants[x] = 0
            }
            self.floor[x] = y;
            let mut d = 0;
            while d < y && self.cells[(y - d - 1) * self.w + x] == Water {
                d += 1
            }
            self.depth[x] = d;
        }
    }
    fn ecology(&mut self) {
        for x in self.area() {
            let y = self.floor[x];
            if y == 0 || y == self.h {
                continue;
            }
            let i = (y - 1) * self.w + x;
            if self.cells[i] == Seed {
                self.cells[i] = Air;
                self.chunks.wake(x, y);
                self.plants[x] = self.plants[x].max(3)
            }
            if self.depth[x] > 0 && self.random(5) == 0 {
                self.cells[i] = Air;
                self.chunks.wake(x, y);
                self.absorbed += 1;
                for a in x.saturating_sub(3)..=(x + 3).min(self.w - 1) {
                    self.moisture[a] = self.moisture[a].saturating_add(32)
                }
            }
            self.moisture[x] = self.moisture[x].saturating_sub(self.sites[x].evaporation.max(1));
            let p = self.plants[x];
            if p > 0 {
                self.plants[x] = if self.depth[x] > 4 || self.moisture[x] < 15 {
                    p.saturating_sub(2)
                } else {
                    (p + 1).min(100)
                };
                if p >= 75 && self.random(80) == 0 {
                    let a = (x + self.random(25)).saturating_sub(12).min(self.w - 1);
                    self.insert(a, y.saturating_sub(17), Seed)
                }
            }
        }
        self.surface();
    }
    fn walkable(&self, x: usize, to: usize) -> bool {
        self.floor[to] > 6 && self.floor[to].abs_diff(self.floor[x]) <= 2 && self.depth[to] <= 1
    }
    fn drinkable(&self, x: usize, y: usize) -> bool {
        // A shore is reachable from a dry bank, but never through a wall or from a cave below.
        if y.abs_diff(self.floor[x]) > 2 {
            return false;
        }
        if self.moisture[x] > 175 {
            return true;
        }
        (x.saturating_sub(1)..=(x + 1).min(self.w - 1)).any(|u| {
            let surface = self.floor[u].saturating_sub(self.depth[u]);
            self.depth[u] > 0
                && surface.abs_diff(y) <= 2
                && surface < self.h
                && self.cells[surface * self.w + u] == Water
        })
    }
    fn animals(&mut self) {
        for i in 0..self.animals.len() {
            let mut a = self.animals[i].clone();
            if a.food <= 0 {
                continue;
            }
            a.moved = false;
            if self.view != self.w && !a.rear {
                if let Some(y) = self.landing(a.x, a.y, 4) {
                    a.y = y
                } else {
                    a.y = (a.y + 4).min(self.h);
                    if a.y == self.h {
                        a.food = 0
                    }
                    self.animals[i] = a;
                    continue;
                }
            }
            a.age += 1;
            a.food -= 1;
            let traits = self.species.get(a.fox);
            let native = self.w != self.view;
            let g = self.pack.guilds;
            if native && !a.fox && !a.rear {
                a.thirst = a
                    .thirst
                    .saturating_add(if self.moisture[a.x] < 25 { 3 } else { 1 });
                if self.drinkable(a.x, a.y) {
                    if a.thirst > g.grazer_thirst {
                        self.counts.drinks += 1
                    }
                    a.thirst = 0
                }
                if a.thirst > 180 {
                    a.food -= 1
                }
            }
            let seeking = a.thirst > g.grazer_thirst;
            // Walk the reachable run on both sides. A wall, missing support or deep water terminates the search.
            let mut target = None;
            let mut cost = usize::MAX;
            if !a.rear && (seeking || a.food < 80) {
                for dir in [-1, 1] {
                    let mut y = a.y;
                    for d in 1..=self.pack.population.search {
                        let x = (a.x as i32 + dir * d as i32) as usize;
                        if x >= self.w - self.pending {
                            break;
                        }
                        let site = self.sites[x];
                        let goal = if seeking {
                            self.drinkable(x, y)
                        } else if a.fox {
                            self.animals
                                .iter()
                                .any(|b| !b.fox && b.food > 0 && b.x == x && b.y.abs_diff(y) <= 3)
                        } else {
                            self.plants[x] >= 25 && self.depth[x] < 2
                        };
                        if goal && y.abs_diff(self.floor[x]) <= 3 {
                            let c = d * (200 - site.habitat as usize);
                            if c < cost {
                                cost = c;
                                target = Some(x)
                            }
                        }
                        if d * 100 >= cost {
                            break;
                        }
                        if native {
                            let Some(next) = self.landing(x, y, site.climb as usize) else {
                                break;
                            };
                            y = next
                        }
                    }
                }
            }
            if a.rear
                || self
                    .pack
                    .trail
                    .is_some_and(|t| t.lift(self.seed, self.origin + a.x as u64) <= 2)
            {
            } else if seeking || a.food < 80 {
                if let Some(t) = target {
                    if t != a.x {
                        a.dir = (t as i32 - a.x as i32).signum()
                    }
                }
            } else if self.random(13) == 0 {
                a.dir *= -1
            }
            for _ in 0..if native && !a.fox {
                (traits.speed * g.grazer_speed as i32).min(8)
            } else {
                traits.speed
            } {
                if native
                    && !a.rear
                    && !a.fox
                    && (seeking && self.drinkable(a.x, a.y)
                        || !seeking
                            && a.food < 80
                            && self.floor[a.x].abs_diff(a.y) <= 2
                            && self.plants[a.x] >= 20)
                {
                    break;
                }
                let nx = (a.x as i32 + a.dir).clamp(0, self.w as i32 - 1) as usize;
                let dest = if let Some(y) = self.follow(&mut a, nx) {
                    Some(y)
                } else if native {
                    self.landing(nx, a.y, self.sites[nx].climb as usize)
                } else {
                    self.walkable(a.x, nx).then_some(self.floor[nx])
                };
                if nx == a.x || dest.is_none_or(|y| y >= self.h || y.abs_diff(a.y) > 2) {
                    a.dir *= -1;
                    break;
                }
                a.x = nx;
                a.y = dest.unwrap();
                a.moved = true;
            }
            if a.rear {
                if let Some(t) = self.pack.trail {
                    if let Some(food) = (a.x.saturating_sub(2)..(a.x + 3).min(self.w))
                        .find(|&x| a.food < 85 && self.meadow[x] >= 10)
                    {
                        self.meadow[food] -= 10;
                        a.food += t.forage as i32;
                        self.grazed += 1
                    }
                }
            } else if a.food < 85 {
                if a.fox {
                    if let Some(b) = self.animals.iter_mut().find(|b| {
                        !b.fox && b.food > 0 && b.x.abs_diff(a.x) < 3 && a.y.abs_diff(b.y) < 4
                    }) {
                        b.food = 0;
                        a.food += 52
                    }
                } else if a.y.abs_diff(self.floor[a.x]) <= 2 && self.plants[a.x] >= 20 {
                    self.plants[a.x] -= 18;
                    a.food += 29;
                    self.grazed += 1
                }
            }
            if !a.rear && self.depth[a.x] > 3 {
                a.food -= 4
            }
            if !a.rear
                && a.age % traits.breeding_interval == 0
                && a.food > 75
                && self.animals.len()
                    < if native {
                        self.pack.population.capacity
                    } else {
                        16
                    }
                && (!a.fox || self.animals.iter().filter(|b| b.fox).count() < 2)
            {
                a.food -= 38;
                if a.y == self.floor[a.x] {
                    self.spawn(a.x, a.fox)
                }
            }
            self.animals[i] = a;
        }
        self.animals
            .retain(|a| a.food > 0 && a.age < self.species.get(a.fox).lifespan);
        if self.view != self.w {
            let pop = self.pack.population;
            if self.tick / pop.immigration_ticks
                != self.tick.saturating_sub(10) / pop.immigration_ticks
                && self.animals.len() < pop.residents
            {
                self.populate(self.tick / pop.immigration_ticks, self.animals.len() + 1)
            }
        } else if self.tick.is_multiple_of(500) && self.animals.len() < 5 {
            let x = self.random(self.view);
            self.spawn(
                x,
                !self.animals.iter().any(|a| a.fox) && self.sites[x].predators > 5,
            )
        }
    }
    pub fn step(&mut self, weather: usize) {
        self.prefetch();
        self.camera_dt(20_000_000);
        self.physics_tick(weather)
    }
    pub fn physics_tick(&mut self, weather: usize) {
        self.time.advance();
        self.tick += 1;
        self.wind = matches!(weather, 2 | 4) || self.forcing & (1 << 24) != 0;
        if self.tick % 5 == 1 && self.forcing != 0 {
            let cloud = (self.forcing >> 8) & 255;
            let humidity = (self.forcing >> 16) & 255;
            self.sky.force(self.tick, cloud.min(100), humidity.min(100))
        }

        let native = self.w != self.view;
        let scale = if native { 4 } else { 1 };
        if self.tick % 5 == 1 {
            self.sky.step(
                self.tick - 1,
                weather,
                &self.moisture[self.camera..],
                &self.depth[self.camera..],
                scale,
            )
        }
        // Scale precipitation to catchment width. A narrow panel has fewer
        // soil columns, so the same flux would overwhelm infiltration.
        let rain = match weather {
            1 => 2,
            4 => 4,
            3 if self.tick.is_multiple_of(3) => 1,
            _ => 0,
        };
        let rain = if self.w < 200 {
            (rain + usize::from(self.tick % 2 == 1)) / 2
        } else {
            rain
        };
        for _ in 0..rain {
            if let Some((x, y)) = self.sky.rain_origin() {
                self.insert(
                    self.camera + (x * scale + (self.tick as usize % scale)).min(self.view - 1),
                    (y * scale).min(self.h - 1),
                    Water,
                )
            }
        }
        // A gust can lift one dry, exposed grain. Both endpoints are local.
        if self.wind && self.tick.is_multiple_of(3) {
            let x = self.camera + self.random(self.view - 4);
            let y = self.floor[x];
            if y > 2
                && y < self.h
                && self.depth[x] == 0
                && self.moisture[x] < 95
                && matches!(self.cells[y * self.w + x], Sand(_))
                && self.cells[(y - 1) * self.w + x] == Air
                && self.cells[(y - 1) * self.w + x + 1] == Air
            {
                self.swap(y * self.w + x, (y - 1) * self.w + x + 1)
            }
        }
        // A spring keeps a small refuge alive in prolonged dry weather.
        if !native && self.tick.is_multiple_of(12) {
            let x = self.camera + self.view / 2 + self.seed as usize % (self.view / 4);
            let y = self.floor[x].saturating_sub(1);
            self.insert(x, y, Water);
        }
        if self.wind && self.tick.is_multiple_of(3) {
            // Only scan chunks with mobile material.
            for c in (0..self.chunks.awake.len()).rev() {
                if !self.chunks.awake[c] {
                    continue;
                }
                let x0 = c % self.chunks.cols * CW;
                if x0 >= self.area().end || x0 + CW <= self.area().start {
                    continue;
                }
                let y0 = c / self.chunks.cols * CH;
                for y in y0..(y0 + CH).min(self.h - 1) {
                    for x in (x0..(x0 + CW).min(self.w - 1)).rev() {
                        let i = y * self.w + x;
                        if self.cells[i] == Seed
                            && self.cells[i + 1] == Air
                            && self.cells[i + self.w] == Air
                        {
                            self.swap(i, i + 1)
                        }
                    }
                }
            }
        }
        if self.tick.is_multiple_of(53) {
            let x = self.camera + self.random(self.view);
            self.insert(x, self.floor[x].saturating_sub(20), Seed)
        }
        self.physics();
        self.surface();
        if self.tick.is_multiple_of(5) {
            if native {
                self.biology();
                self.surface()
            } else {
                self.ecology()
            }
        }
        if self.tick.is_multiple_of(10) {
            self.animals();
            if native {
                self.insects()
            }
        }
    }
}
pub fn demo_weather(tick: u64) -> usize {
    match tick % 1000 {
        0..=149 => 0,
        150..=349 => 4,
        350..=499 => 1,
        500..=649 => 2,
        _ => 0,
    }
}
impl Basin {
    pub fn refresh(&mut self) {
        self.surface()
    }
    pub fn erase(&mut self, x: usize, y: usize) {
        let i = y * self.w + x;
        if self.cells[i] == Rock {
            return;
        }
        if matches!(self.cells[i], Sand(_)) {
            self.sand_out += 1
        }
        if self.cells[i] == Water {
            self.erased_water += 1
        }
        if self.floor[x].abs_diff(y) <= 2 {
            self.plants[x] = 0
        }
        self.install(i, Air);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn check(b: &Basin) {
        assert_eq!(
            b.sand_in - b.sand_out,
            b.cells.iter().filter(|v| matches!(v, Sand(_))).count() as u64
        );
        assert_eq!(
            b.water_in - b.absorbed - b.erased_water - b.exported_water,
            b.cells.iter().filter(|&&v| v == Water).count() as u64
        )
    }
    #[test]
    fn fall_support_slide() {
        let mut b = Basin::blank(9, 8, 7);
        b.insert(4, 0, Sand(1));
        b.physics();
        assert_eq!(b.cells[13], Sand(1));
        for x in 3..=5 {
            b.insert(x, 2, Rock)
        }
        b.physics();
        assert_eq!(b.cells[13], Sand(1));
        b.install(21, Air);
        b.physics();
        assert_eq!(b.cells[21], Sand(1));
        check(&b)
    }
    #[test]
    fn pile_and_balance() {
        let mut left = 0;
        for seed in 0..128 {
            let mut b = Basin::blank(15, 12, seed);
            b.insert(7, 11, Rock);
            b.insert(7, 10, Sand(0));
            b.physics();
            left += usize::from(b.cells[11 * 15 + 6] == Sand(0));
        }
        assert!((35..=93).contains(&left), "left {left}");
        let mut b = Basin::blank(31, 20, 45);
        for _ in 0..64 {
            b.insert(15, 0, Sand(1));
            b.physics()
        }
        for _ in 0..40 {
            b.physics()
        }
        b.surface();
        check(&b);
        assert!(b.floor[15] < b.floor[10]);
        assert!(b.floor[15] < b.floor[20]);
        assert!(b.floor.windows(2).all(|p| p[0].abs_diff(p[1]) <= 1))
    }
    #[test]
    fn water_spreads_and_sand_sinks() {
        let mut b = Basin::blank(9, 8, 5);
        b.insert(4, 7, Water);
        b.insert(4, 6, Sand(0));
        b.physics();
        assert_eq!(b.cells[67], Sand(0));
        b.physics();
        assert_ne!(b.cells[58], Water);
        check(&b)
    }
    #[test]
    fn fixed_time() {
        let mut timer = Timer::default();
        assert_eq!(timer.advance(Duration::from_millis(19)), 0);
        timer.paused = true;
        assert_eq!(timer.advance(Duration::from_secs(8)), 0);
        timer.paused = false;
        assert_eq!(timer.advance(Duration::from_millis(21)), 2);
        assert_eq!(timer.advance(Duration::from_secs(3)), 8);
    }
    #[test]
    fn same_weather_and_touch_trace() {
        let l = Layout::WIDE;
        let make = |seed| Basin::new(l, seed);
        let mut a = make(42);
        let mut b = make(42);
        assert_ne!(a.cells, make(43).cells);
        assert_ne!(a.animals, make(43).animals);
        let mut first = crate::tools::Controls::default();
        let mut second = crate::tools::Controls::default();
        for i in 0..1000 {
            crate::tools::trace(&mut first, l, &mut a);
            crate::tools::trace(&mut second, l, &mut b);
            a.step(demo_weather(i));
            b.step(demo_weather(i));
            if i % 50 == 0 {
                check(&a)
            }
        }
        check(&a);
        assert_eq!(a, b);
        assert!(a.grazed > 0 && a.absorbed > 0)
    }
    #[test]
    fn sustained_weather() {
        for l in [Layout::TALL, Layout::WIDE] {
            let mut b = Basin::new(l, u32::MAX);
            for i in 0..12000 {
                b.step((i / 2000) % 6);
                if i % 500 == 0 {
                    check(&b);
                    assert!(b.animals.len() <= 16);
                    let _ = crate::dunes::draw(&b, i % 1440, i / 2000);
                }
            }
            check(&b)
        }
    }
    #[test]
    fn wet_and_dry() {
        let mut wet = Basin::new(
            Layout {
                width: 100,
                height: 90,
            },
            7,
        );
        let mut dry = Basin::new(
            Layout {
                width: 100,
                height: 90,
            },
            7,
        );
        let rain =
            crate::weather::fixture(include_bytes!("../testdata/fixtures/rain.json")).unwrap();
        for _ in 0..400 {
            wet.step(rain);
            dry.step(0)
        }
        let sum = |xs: &[u8]| xs.iter().map(|&x| x as usize).sum::<usize>();
        assert!(wet.absorbed > dry.absorbed);
        assert!(sum(&wet.moisture) > sum(&dry.moisture));
        assert_ne!(wet.plants, dry.plants);
        check(&wet);
        check(&dry)
    }
    #[test]
    fn seed_stress_and_grazing() {
        let mut b = Basin::blank(15, 15, 99);
        for x in 0..15 {
            b.insert(x, 14, Rock)
        }
        b.moisture.fill(100);
        b.insert(6, 1, Seed);
        for _ in 0..14 {
            b.physics()
        }
        b.surface();
        b.ecology();
        assert!(b.plants[6] > 0);
        for _ in 0..30 {
            b.ecology()
        }
        let grown = b.plants[6];
        b.moisture[6] = 0;
        b.ecology();
        assert!(b.plants[6] < grown);
        b.spawn(5, false);
        b.animals[0].food = 50;
        b.tick = 10;
        b.animals();
        assert_eq!(b.grazed, 1);
        b.depth[7] = 3;
        assert!(!b.walkable(6, 7));
        b.depth[7] = 0;
        b.floor[7] = 8;
        assert!(!b.walkable(6, 7))
    }
}

// Offline microclimate. Each cycle lasts 84 seconds. Seeded variation
// changes the precipitation type without consuming the world's RNG.
pub fn climate(seed: u32, tick: u64) -> usize {
    let cycle = tick / 4200;
    let r = seed
        .wrapping_add(cycle as u32)
        .wrapping_mul(2654435761)
        .rotate_left(11);
    let t = tick % 4200;
    match t {
        0..=999 => 0,
        1000..=1549 => 2,
        1550..=1749 if r.is_multiple_of(4) => 4,
        1550..=2150 => {
            if r % 7 == 3 {
                3
            } else {
                1
            }
        }
        2151..=2499 if r % 2 == 1 => 5,
        2500..=3200 => 0,
        3201..=3500 => 1,
        _ => 0,
    }
}
#[test]
#[ignore = "one simulated hour on each panel; use cargo test --release -- --ignored"]
fn endurance() {
    for l in [Layout::WIDE, Layout::TALL] {
        let mut b = Basin::new(l, 42);
        let mut active = 0;
        for i in 0..180000 {
            b.step(climate(b.seed, b.tick));
            if i % 500 == 499 {
                let water = b.cells.iter().filter(|&&c| c == Water).count();
                let grains = b.cells.iter().filter(|c| matches!(c, Sand(_))).count();
                assert_eq!(grains as u64, b.sand_in - b.sand_out);
                assert_eq!(
                    water as u64,
                    b.water_in - b.absorbed - b.erased_water - b.exported_water
                );
                assert!(b.animals.len() <= 16);
                if !b.animals.is_empty() && b.plants.iter().any(|&a| a > 12) {
                    active += 1
                }
                assert!(water < l.width * l.height / 3, "flood at {i}");
            }
        }
        eprintln!(
            "{}x{} active samples {active}/360, grazed {}, sand {}, water {}",
            l.width,
            l.height,
            b.grazed,
            b.sand_in - b.sand_out,
            b.water_in - b.absorbed
        );
        assert!(active > 300)
    }
}
#[test]
#[ignore = "stress continuous precipitation on the narrow panel"]
fn storm_drainage() {
    let mut b = Basin::new(Layout::TALL, 77);
    for _ in 0..90000 {
        b.step(4)
    }
    let water = b.cells.iter().filter(|&&c| c == Water).count();
    eprintln!("After 30 simulated minutes of storm, {water} water cells");
    assert!(water < 3200);
    assert_eq!(water as u64, b.water_in - b.absorbed);
}

impl Basin {
    // Isolated scripted demo of the bundled v1 material pack.
    pub fn contact_lab(&mut self) -> Result<(), String> {
        let m = self
            .pack
            .materials
            .iter()
            .find(|m| m.name == "IRON")
            .ok_or("lab requires IRON")?
            .id;
        let x = self.camera + 420;
        if self.tick == 0 {
            for a in 0..440 {
                for h in 0..if a < 6 || a >= 434 || (315..321).contains(&a) {
                    58
                } else if a % 14 < 2 {
                    32
                } else {
                    6
                } {
                    self.insert(x + a, 184 - h, Body(m))
                }
            }
        }
        if (40..480).contains(&self.tick) && self.tick % 3 == 0 {
            for a in (12..308).step_by(3) {
                self.insert(x + a, 42, Water)
            }
        }
        Ok(())
    }
    pub fn showcase(&mut self) {
        let center = self.view * 2 / 5;
        let x = center + self.camera;
        if self.tick == 110 {
            let y = (x..x + 160).map(|a| self.floor[a]).min().unwrap() - 30;
            for a in x..x + 160 {
                for j in y..y + 9 {
                    self.insert(a, j, Body(4))
                }
                if (a - x) % 50 < 7 {
                    for j in y..self.floor[a] {
                        self.insert(a, j, Body(4))
                    }
                }
            }
        }
        if self.tick == 185 {
            for a in x + 18..x + 40 {
                for j in 0..self.h {
                    if self.cells[j * self.w + a] == Body(4) {
                        self.install(j * self.w + a, Body(5));
                        break;
                    }
                }
            }
        }
        if self.tick == 260 {
            for a in x + 100..x + 155 {
                for y in 120..150 {
                    self.insert(a, y, Water)
                }
            }
        }
        if self.tick == 480 {
            for a in x + 270..(x + 333).min(self.w) {
                for y in 124..151 {
                    self.insert(a, y, Water)
                }
            }
        }
    }
}
impl Basin {
    pub fn pond(&mut self) {
        self.animals.clear();
        self.sand_in = 0;
        self.water_in = 0;
        let mid = self.w / 2;
        for x in 0..self.w {
            let d = x.abs_diff(mid);
            let level = 267 + 64usize.saturating_sub(d / 2);
            let y0 = if d < 140 {
                level
            } else {
                267 + (chunks::noise(self.seed, x as u64, 100, 23)
                    * (d.saturating_sub(140).min(60) as i32)
                    / 60
                    + 12) as usize
                    - 12
            };
            for y in 0..self.h {
                self.cells[y * self.w + x] = if y >= y0 + 34 {
                    Rock
                } else if y >= y0 {
                    self.sand_in += 1;
                    Sand(self.sites[x].top)
                } else if y >= 276 && d < 140 {
                    self.water_in += 1;
                    Water
                } else {
                    Air
                }
            }
            self.moisture[x] = if d < 130 { 180 } else { 55 };
            self.plants[x] = if chunks::hash(self.seed, x as u64) % 12 == 0 {
                72
            } else {
                0
            };
            self.bank[x] = u8::from(x % 12 == 1);
            self.chunks.columns[x] = true;
        }
        self.surface();
        for distance in [172, 241, 373, 504] {
            for x in [mid + distance, mid - distance] {
                self.spawn(x, false)
            }
        }
    }
    pub fn measure(&self) {
        let mid = self.w / 2;
        let grazers = self.animals.iter().filter(|a| !a.fox);
        let count = grazers.clone().count();
        let distance = grazers
            .map(|a| a.x.abs_diff(mid).saturating_sub(110))
            .sum::<usize>() as f64
            / count.max(1) as f64;
        let sum = |xs: &[u8], near: bool| {
            self.area()
                .filter(|x| {
                    let d = x.abs_diff(mid);
                    if near {
                        (108..=132).contains(&d)
                    } else {
                        d > 175
                    }
                })
                .map(|x| xs[x] as u64)
                .sum::<u64>()
        };
        eprintln!(
            "sample,{},{},{},{},{},{:.1},{},{},{},{},{},{},{}",
            self.tick,
            sum(&self.plants, true),
            sum(&self.plants, false),
            sum(&self.moisture, false),
            count,
            distance,
            self.counts.carried,
            self.counts.sprouted,
            self.counts.evaporated,
            self.counts.litter,
            self.grazed,
            self.counts.floated,
            self.depth.iter().sum::<usize>()
        )
    }
}
impl Basin {
    pub fn fits(&self, base: &Self) -> bool {
        let w = base.w;
        let h = base.h;
        let n = w * h;
        let q = &self.chunks;
        let total = base.chunks.cols * base.chunks.rows;
        (-24..=24).contains(&self.season)
            && self.pending <= CW
            && self.time.valid()
            && self.phase < 1_000_000_000
            && (1..=SLOW).contains(&self.speed)
            && self.view == base.view
            && self.w == w
            && self.h == h
            && (3 * CW..4 * CW).contains(&self.camera)
            && self.origin < 1 << 48
            && self.origin.is_multiple_of(CW as u64)
            && self.tick < u64::MAX / 2
            && self.sky.fits(&base.sky)
            && self.pack == base.pack
            && self.species.valid()
            && self.sites.len() == w
            && self.bank.len() == w
            && self.meadow.len() == w
            && self.nutrients.len() == w
            && self.seep.len() == w
            && self.seep.iter().all(|v| *v <= 600)
            && self.moisture.len() == w
            && self.plants.len() == w
            && self.floor.len() == w
            && self.depth.len() == w
            && self.thermal.len() == n
            && self.exposure.len() == n
            && self.shade.len() == n
            && self.cells.len() == n
            && self.moved.len() == n
            && q.cols == base.chunks.cols
            && q.rows == base.chunks.rows
            && q.work.len() == total
            && q.awake.len() == total
            && q.dirty.len() == total
            && q.columns.len() == w
            && self.sites[..w - self.pending]
                .iter()
                .enumerate()
                .all(|(i, site)| *site == self.pack.site(self.seed, self.origin + i as u64))
            && self
                .floor
                .iter()
                .zip(&self.depth)
                .all(|(&y, &d)| y <= h && d <= y)
            && self.plants.iter().all(|&p| p <= 100)
            && self.cells.iter().all(|&c| {
                self.material(c).is_none_or(|id| {
                    (id as usize) < self.pack.materials.len() && self.element(id) == c
                })
            })
            && self.animals.len() <= 16
            && self.animals.iter().all(|a| {
                a.x < w
                    && (!a.rear || self.pack.trail.is_some())
                    && a.y <= h
                    && a.dir.unsigned_abs() == 1
                    && (0..=280).contains(&a.age)
                    && (1..=200).contains(&a.food)
            })
            && self.bugs.len() <= 32
            && self
                .bugs
                .iter()
                .all(|a| a.x < w && a.dir.unsigned_abs() == 1)
    }
}
#[cfg(test)]
mod native_checks {
    use super::*;
    use crate::{content::Pack, Layout};
    fn scene() -> Basin {
        Basin::native(Layout::WIDE, 42, Pack::embedded())
    }
    #[test]
    fn no_sand_sources_or_dormant_pass() {
        let mut b = scene();
        let n = b.sand_in;
        for t in 0..250 {
            b.step(if t > 140 { 2 } else { 0 })
        }
        assert_eq!(b.sand_in, n);
        assert!(b.chunks.active < 300);
        assert!(b.chunks.skipped > 0);
        assert_eq!(
            b.cells.iter().filter(|c| matches!(c, Sand(_))).count() as u64,
            n
        )
    }
    #[test]
    fn one_cell_and_color_at_tile_edge() {
        let mut b = Basin::blank(192, 96, 23);
        b.physics();
        b.insert(63, 15, Sand(0));
        b.insert(63, 16, Rock);
        b.insert(62, 16, Rock);
        let shade = b.shade[15 * 192 + 63];
        b.physics();
        assert_eq!(b.cells[16 * 192 + 64], Sand(0));
        assert_eq!(b.shade[16 * 192 + 64], shade);
        assert_eq!(b.cells[15 * 192 + 63], Air);
        b.physics();
        assert_eq!(b.shade[17 * 192 + 64], shade)
    }
    #[test]
    fn heat_crosses_edge_and_water_quenches() {
        let mut b = Basin::blank(192, 96, 23);
        b.physics();
        b.tick = 4;
        b.insert(63, 32, Body(5));
        b.insert(64, 32, Body(4));
        b.physics();
        assert_eq!(b.cells[32 * 192 + 64], Body(5));
        assert!(b.cells.contains(&Gas(6)));
        let i = 32 * 192 + 63;
        b.insert(63, 33, Water);
        b.insert(63, 34, Rock);
        b.insert(62, 34, Rock);
        b.insert(64, 34, Rock);
        b.insert(62, 33, Rock);
        b.insert(64, 33, Rock);
        b.physics();
        assert_eq!(b.cells[i], Sand(8));
        let mut a = Basin::blank(192, 96, 99);
        a.insert(65, 65, Body(5));
        for _ in 0..86 {
            a.tick += 1;
            a.physics()
        }
        assert!(a.cells.contains(&Body(7)));
        for _ in 0..190 {
            a.tick += 1;
            a.physics()
        }
        assert!(a.cells.contains(&Sand(8)));
        assert!(!a.cells.iter().any(|c| matches!(c, Gas(_) | Body(_))))
    }
    #[test]
    fn stream_is_continuous() {
        let mut b = scene();
        for _ in 0..3 {
            for _ in 0..63 {
                b.prefetch();
                b.scroll()
            }
            let before = b.origin + b.camera as u64;
            let old = b.cells.clone();
            let shade = b.shade.clone();
            let old_camera = b.camera;
            b.prefetch();
            b.scroll();
            assert_eq!(b.origin + b.camera as u64, before + 1);
            for y in 0..b.h {
                let i = y * b.w + old_camera + 1;
                let j = y * b.w + b.camera;
                assert_eq!(&old[i..i + b.view - 1], &b.cells[j..j + b.view - 1]);
                assert_eq!(&shade[i..i + b.view - 1], &b.shade[j..j + b.view - 1])
            }
            let mut reference = scene();
            reference.origin = b.origin;
            reference.generate(0);
            reference.chunks.columns.fill(true);
            reference.surface();
            b.surface();
            for x in (0..b.w - b.pending).rev() {
                assert_eq!(b.sites[x], b.pack.site(b.seed, b.origin + x as u64));
                assert_eq!(b.floor[x], reference.floor[x]);
                for y in 0..b.h {
                    let i = y * b.w + x;
                    assert_eq!(b.cells[i], reference.cells[i])
                }
            }
        }
    }
    #[test]
    fn contrasting_site_and_json_rule() {
        let mut b = scene();
        let dry = b.sites.iter().min_by_key(|s| s.wetness).unwrap();
        let wet = b.sites.iter().max_by_key(|s| s.wetness).unwrap();
        assert!(
            wet.wetness > dry.wetness + 40
                && wet.plants > dry.plants
                && wet.evaporation < dry.evaporation
                && wet.depth != dry.depth
        );
        let sites = b.sites.clone();
        for _ in 0..20 {
            b.step(4)
        }
        assert_eq!(sites, b.sites);
        let p = Pack::parse(include_bytes!("../testdata/packs/highland.json")).unwrap();
        assert!((0..10000).any(|x| p.site(42, x).top == 10));
        let mut b = Basin::blank(128, 80, 5);
        b.pack = p;
        b.insert(56, 44, Sand(10));
        b.insert(57, 44, Water);
        b.physics();
        assert_eq!(b.cells[44 * 128 + 56], Sand(1));
        let mut bad = serde_json::to_value(&b.pack).unwrap();
        bad["biomes"][0]["top"] = serde_json::json!(222);
        assert!(Pack::parse(&serde_json::to_vec(&bad).unwrap()).is_err())
    }
    #[test]
    fn pond_counterfactual() {
        let mut b = scene();
        let mut dry = scene();
        b.pond();
        dry.pond();
        let land = |s: &Basin| {
            s.area()
                .filter(|x| x.abs_diff(s.w / 2) > 175)
                .map(|x| s.plants[x] as usize)
                .sum::<usize>()
        };
        let distance = |s: &Basin| {
            let a = s.animals.iter().filter(|a| !a.fox);
            a.clone()
                .map(|a| a.x.abs_diff(s.w / 2).saturating_sub(110))
                .sum::<usize>()
                / a.count().max(1)
        };
        let initial = land(&b);
        let far = distance(&b);
        for _ in 0..900 {
            b.step(0);
            dry.step(0)
        }
        assert_eq!(b, dry);
        assert!(distance(&b) < far && land(&b) < initial);
        assert!((0..b.w).any(|x| x.abs_diff(b.w / 2) < 132 && b.plants[x] > 30));
        for _ in 0..1600 {
            b.step(1);
            dry.step(0)
        }
        assert!(land(&b) > land(&dry) && b.counts.sprouted > dry.counts.sprouted);
        assert!(
            b.counts.evaporated > 0
                && b.counts.carried > 0
                && b.counts.floated > 0
                && b.counts.litter > 0
        );
        for s in [b, dry] {
            assert_eq!(
                s.water_in,
                s.absorbed
                    + s.counts.evaporated
                    + s.cells.iter().filter(|&&c| c == Water).count() as u64
            )
        }
    }
}
// IDs 1..4 retain their SC5 integer speeds. 5 selects three half-pixels/s.
pub const SLOW: u8 = 5;
impl Basin {
    pub fn half_pixels_per_second(&self) -> u64 {
        if self.speed == SLOW {
            3
        } else {
            2 * self.speed as u64
        }
    }
    pub fn camera_dt(&mut self, ns: u64) {
        if !self.drift || self.view == self.w {
            return;
        }
        self.phase += ns.min(250_000_000) * self.half_pixels_per_second() / 2;
        if self.phase >= 1_000_000_000 {
            if self.camera + 1 == 4 * CW && self.pending > 0 {
                self.phase = 999_999_999;
                return;
            }
            self.phase -= 1_000_000_000;
            self.scroll()
        }
    }
    fn landing(&self, x: usize, y: usize, step: usize) -> Option<usize> {
        let free = |v: usize| !self.cells[v * self.w + x].solid();
        (y.saturating_sub(step).max(10)..=(y + step).min(self.h - 1)).find(|&v| {
            !free(v) && (v - 10..v).all(free) && self.cells[(v - 2) * self.w + x] != Water
        })
    }
    fn ledge(&mut self, x: usize, gx: u64, ground: usize) {
        let t = self.pack.terrain;
        // A jittered feature has compact support. Its anchor and shape never depend on the generation order.
        let anchor = crate::trail::anchor(self.seed ^ 877, gx, t.feature_spacing);
        let center = anchor.0;
        let key = chunks::hash(self.seed ^ 877, center);
        let d = (gx as i64 - center as i64) as i32;
        let site = self.sites[x];
        let zone = self.pack.site(self.seed, center);
        let roll = ((key >> 12) % 100) as u8;
        let span = t.span.min((anchor.1 / 2) as i32 - 1);
        if d.abs() >= span || roll >= t.arch_chance + t.shelf_chance {
            return;
        }
        let width = 38 + (key >> 4) % 39;
        let ramp = (d.abs() - width as i32).max(0);
        let contour =
            chunks::noise(self.seed ^ 122, gx, 43, 20) + chunks::noise(self.seed ^ 234, gx, 15, 7);
        let ramp = ramp * ramp / 110 + contour * d.abs().min(72) / 72;
        let high = self.pack.ground(&zone, self.h) as i32 - t.rise + (key % 24) as i32
            - zone.wetness as i32 / 14;
        let spur = roll >= t.arch_chance;
        let rim = if spur {
            high + 18 + contour + (d + 32).abs() / 4 + (d - 28).max(0) * 2
        } else {
            high + ramp + (16 - d.abs() / 3).max(0)
        };
        let cap = self.pack.trail.map_or(span as usize, |tr| {
            tr.lift(self.seed, gx).saturating_sub(22)
        });
        let top =
            (rim.max(22) as usize).max(ground.saturating_sub(((span - d.abs()) as usize).min(cap)));
        if top >= ground {
            return;
        }
        let gap = if key % 2 == 0 { 10 } else { -12 };
        let vent = !spur && (d - gap).abs() <= t.spring_width;
        let cave = (d + ((key >> 8) % 30) as i32 - 15).abs();
        let radius = 52 + (key >> 6) % 39;
        let pillar = if spur { d < 8 } else { cave > radius as i32 };
        let roof =
            (14 + cave * cave / 185 + (key % 12) as i32 + chunks::noise(self.seed ^ 13, gx, 13, 9))
                as usize;
        let wet = if spur {
            0
        } else {
            t.water.min((site.pools as usize / 8) + 7)
        };
        let prop = key % 100 < t.prop_chance && (-51..=-48).contains(&d);
        for y in top.saturating_sub(if prop { 9 } else { wet })..ground {
            let i = y * self.w + x;
            let next = if y < top {
                if prop {
                    Rock
                } else if y >= (high + 16 - wet as i32) as usize && d.abs() < 48 {
                    Water
                } else {
                    continue;
                }
            } else if vent || (!pillar && y > top + roof) {
                continue;
            } else if y < top + t.crust {
                self.soil(x, y, true)
            } else {
                Rock
            };
            if self.cells[i] == Water {
                self.water_in -= 1
            }
            self.cells[i] = next;
            match next {
                Sand(_) => self.sand_in += 1,
                Water => self.water_in += 1,
                _ => (),
            }
        }
    }
}
#[test]
fn channels_and_obstructions() {
    let mut b = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    let mut fall = false;
    for _ in 0..60 {
        b.step(0);
        for x in b.area() {
            let g = b.origin + x as u64;
            let base = b.pack.ground(&b.pack.site(b.seed, g), b.h);
            if (base.saturating_sub(32)..base.saturating_sub(22)).any(|y| {
                b.cells[y * b.w + x] == Water
                    && (y + 1..y + 12).all(|v| b.cells[v * b.w + x] == Air)
            }) {
                fall = true
            }
        }
    }
    assert!(fall);
    let mut q = Basin::blank(80, 80, 2);
    for x in 0..80 {
        for y in 55 - x / 4..80 {
            q.cells[y * 80 + x] = Rock
        }
    }
    assert_eq!(q.landing(12, 53, 2), Some(52));
    for y in 31..52 {
        q.cells[y * 80 + 13] = Rock
    }
    assert_eq!(q.landing(13, 52, 2), None);
    let before = b.cells.clone();
    let _ = crate::dunes::native(&b, 600, 0);
    assert_eq!(before, b.cells)
}
#[test]
fn drift_rate() {
    let mut b = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    b.drift = true;
    let mut last = b.camera as u64;
    for _ in 0..1000 {
        for dt in [15, 45, 40] {
            b.prefetch();
            b.camera_dt(dt * 1_000_000);
            let g = b.origin + b.camera as u64;
            assert!(g == last || g == last + 1);
            last = g
        }
    }
    assert_eq!(last, 492)
}
#[test]
fn climate_order_and_partition() {
    let mut fingerprints = std::collections::BTreeSet::new();
    for seed in [42, 11, 985, 3943, 0, u32::MAX] {
        let mut b = Basin::native(Layout::WIDE, seed, crate::content::Pack::embedded());
        let ground = b.floor.clone();
        let cells = b.cells.clone();
        let sites = b.sites.clone();
        fingerprints.insert(ground.clone());
        b.cells.fill(Air);
        b.sites.fill(Default::default());
        b.floor.fill(0);
        b.water_in = 0;
        b.sand_in = 0;
        for k in (0..b.w / CW).rev() {
            b.columns(k * CW, (k + 1) * CW)
        }
        b.refresh();
        assert_eq!(sites, b.sites);
        assert_eq!(cells, b.cells);
        assert_eq!(ground, b.floor);
        for pair in b.sites.windows(2) {
            assert_eq!(
                pair[0].weights.iter().map(|&v| v as u32).sum::<u32>(),
                65535
            );
            for i in 0..3 {
                assert!(pair[0].fields[i].abs_diff(pair[1].fields[i]) < 180)
            }
            assert!(pair[0].weights[0].abs_diff(pair[1].weights[0]) < 6000);
            assert!(
                b.pack
                    .ground(&pair[0], 400)
                    .abs_diff(b.pack.ground(&pair[1], 400))
                    <= 1
            )
        }
    }
    assert_eq!(fingerprints.len(), 6)
}
#[test]
fn buffered_resume() {
    let mut b = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    let base = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    for _ in 0..64 {
        b.scroll()
    }
    assert!(b.pending > 0);
    assert!(b.fits(&base));
    let mut other: Basin = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
    b.drift = true;
    other.drift = true;
    for n in 0..300 {
        b.step(n % 6);
        other.step(n % 6)
    }
    assert_eq!(b, other)
}

#[test]
fn slow_trace() {
    let mut b = Basin::native(crate::Layout::WIDE, 42, crate::content::Pack::embedded());
    b.drift = true;
    b.speed = SLOW;
    let x = b.camera;
    for i in 1..=1000 {
        b.camera_dt(20_000_000);
        assert_eq!(b.camera - x, i * 3 / 100);
    }
}

#[test]
fn wet_border() {
    let run = || {
        let mut b = Basin::blank(256, 64, 5);
        b.chunks.awake.fill(false);
        for x in [63, 180] {
            b.insert(x, 20, Body(10));
        }
        b.insert(64, 21, Rock);
        b.insert(65, 20, Rock);
        b.insert(65, 21, Rock);
        b.insert(63, 21, Rock);
        b.insert(64, 20, Water);
        for _ in 0..15 {
            b.physics()
        }
        assert_eq!(b.exposure[20 * 256 + 63], 15);
        b.install(20 * 256 + 64, Air);
        for _ in 0..120 {
            b.physics()
        }
        assert_eq!(b.cells[20 * 256 + 63], Body(10));
        assert_eq!(b.chunks.active, 0);
        b.insert(64, 20, Water);
        for _ in 0..95 {
            b.physics();
            assert!(b.chunks.active <= 2)
        }
        assert_eq!(b.cells[20 * 256 + 63], Body(11));
        assert_eq!(b.cells[20 * 256 + 180], Body(10));
        b
    };
    assert_eq!(run(), run())
}
#[test]
fn cloud_fixture_and_growth() {
    let mut wet = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    let mut dry = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    let forcing =
        crate::weather::fixture(include_bytes!("../testdata/fixtures/squall.json")).unwrap();
    wet.forcing = forcing as u32;
    let before = wet.water_in;
    for _ in 0..60 {
        wet.step(forcing & 255);
        dry.step(0)
    }
    assert!(wet.wind && !dry.wind && wet.water_in > before && wet.water_in > dry.water_in);
    assert_ne!(wet.sky, dry.sky);
    let x = (dry.camera + 50..dry.camera + dry.view - 50)
        .find(|&x| {
            dry.depth[x - 22..x + 22].iter().all(|d| *d == 0) && dry.sites[x].temperature > 12
        })
        .unwrap();
    dry.plants[x] = 12;
    dry.moisture[x] = 0;
    dry.biology();
    assert!(dry.plants[x] < 12);
    dry.moisture[x] = 125;
    dry.sun = 0;
    let a = dry.plants[x];
    dry.biology();
    assert_eq!(a, dry.plants[x]);
    dry.sun = 150;
    dry.biology();
    assert!(dry.plants[x] > a);
}

#[test]
fn drying_resumes_sleep() {
    let mut b = Basin::blank(256, 64, 5);
    b.chunks.awake.fill(false);
    b.pack
        .reactions
        .iter_mut()
        .find(|r| r.input == 10)
        .unwrap()
        .dry_loss = 2;
    let i = 20 * 256 + 63;
    b.insert(63, 20, Body(10));
    b.insert(64, 20, Water);
    for _ in 0..15 {
        assert!(!b.react(i, 10))
    }
    b.install(i + 1, Air);
    for _ in 0..10 {
        b.physics()
    }
    assert_eq!((b.exposure[i], b.chunks.active), (0, 0))
}

#[test]
fn drink_from_bank() {
    let mut b = Basin::blank(256, 64, 5);
    b.floor[80] = 32;
    b.floor[81] = 37;
    b.depth[81] = 5;
    b.insert(81, 32, Water);
    b.moisture[80] = 0;
    assert!(b.drinkable(80, 32));
    assert!(!b.drinkable(80, 50));
    b.erase(81, 32);
    assert!(!b.drinkable(80, 32));
}

#[test]
fn roots_survive_brief_drought() {
    let host =
        crate::packages::Host::home(std::path::Path::new("testdata/reference-home")).unwrap();
    let mut b = Basin::native(Layout::WIDE, 30, host.world);
    let x = b.camera + 100;
    b.plants[x] = 80;
    b.moisture[x] = 0;
    b.depth[x - 25..=x + 25].fill(0);
    for _ in 0..100 {
        b.tick += 5;
        b.biology()
    }
    assert!((60..80).contains(&b.plants[x]));
    for _ in 0..1300 {
        b.tick += 5;
        b.biology()
    }
    assert_eq!(b.plants[x], 0);
}

#[cfg(test)]
mod geology_checks {
    use super::*;
    use crate::{content::Pack, geology::Geology};
    const K: &[u8] = include_bytes!("../testdata/examples/geology/Karst/geology.json");
    const S: &[u8] = include_bytes!("../testdata/examples/geology/Schiefer/geology.json");
    fn pack(bytes: &[u8]) -> Pack {
        let mut p =
            Pack::parse(include_bytes!("../testdata/reference-home/core/world.json")).unwrap();
        p.geology = Some(Geology::parse("geology.json", bytes, &p).unwrap());
        p
    }
    #[test]
    fn invalid_geology() {
        for (a, b, field) in [
            ("SILT", "XYZ", "sediment.material"),
            ("112", "999", "relief.peak_height"),
            ("72", "125", "caves.radius"),
            ("#754554", "#ZZZZZZ", "strata[1].color"),
        ] {
            let data = std::str::from_utf8(K).unwrap().replace(a, b);
            let e = Geology::parse("geology.json", data.as_bytes(), &Pack::embedded())
                .unwrap_err()
                .to_string();
            assert!(e.contains(&format!("geology.json.{field}")), "{e}");
        }
    }
    #[test]
    fn order_and_passages() {
        for data in [K, S] {
            let p = pack(data);
            let mut connected = 0;
            for seed in 37..45 {
                let mut b = Basin::native(Layout::WIDE, seed, p.clone());
                let old = b.cells.clone();
                let shade = b.shade.clone();
                b.cells.fill(Air);
                b.shade.fill(0);
                for x in (0..b.w).step_by(CW).rev() {
                    b.columns(x, x + CW)
                }
                assert!(old == b.cells && shade == b.shade);
                let mut stack = vec![0usize];
                let mut visited = vec![false; b.cells.len()];
                while let Some(i) = stack.pop() {
                    if visited[i] || !matches!(b.cells[i], Air | Water) {
                        continue;
                    }
                    visited[i] = true;
                    if i >= b.w * 330 {
                        connected += 1;
                        break;
                    }
                    if i >= b.w {
                        stack.push(i - b.w)
                    }
                    if i % b.w != 0 {
                        stack.push(i - 1)
                    }
                    if i % b.w != b.w - 1 {
                        stack.push(i + 1)
                    }
                    stack.push(i + b.w);
                }
            }
            assert!(connected >= 4, "{connected}");
        }
    }
    #[test]
    fn landslide() {
        let mut b = Basin::native(Layout::WIDE, 42, pack(K));
        let water = || Water;
        let deep = |b: &Basin| {
            b.cells[b.w * 260..]
                .iter()
                .filter(|c| **c == water())
                .count()
        };
        let before = deep(&b);
        for n in 0..180 {
            b.tick = n;
            b.physics()
        }
        assert!(deep(&b) > before);
        assert!(b.eroded > 0);
        assert_eq!(
            b.water_in,
            b.cells.iter().filter(|c| **c == Water).count() as u64
        );
        assert_eq!(
            b.sand_in,
            b.cells.iter().filter(|c| matches!(c, Sand(_))).count() as u64
        );
        assert!(b.chunks.active < b.chunks.work.len() / 2);
    }
}

#[test]
fn rain_seep_budget_across_scroll() {
    let mut p =
        crate::content::Pack::parse(include_bytes!("../testdata/reference-home/core/world.json"))
            .unwrap();
    p.geology = Some(
        crate::geology::Geology::parse(
            "test",
            include_bytes!("../testdata/examples/geology/Karst/geology.json"),
            &p,
        )
        .unwrap(),
    );
    let mut b = Basin::native(Layout::WIDE, 42, p);
    for n in 0..800 {
        if n % 2 == 0 {
            b.scroll()
        }
        b.step(4);
        if n % 50 == 49 {
            let liquid = b.cells.iter().filter(|&&c| c == Water).count() as u64;
            let stored = b.seep.iter().filter(|&&t| t != 0).count() as u64;
            assert_eq!(
                b.water_in,
                liquid + stored + b.absorbed + b.counts.evaporated + b.exported_water
            );
        }
    }
    assert!(b.drips > 0);
}

#[test]
fn material_workshop_checks_all_ten_json_rules() {
    use serde_json::Value;
    let bytes = include_bytes!("../testdata/examples/materials/materials.json");
    let file: Value = serde_json::from_slice(bytes).unwrap();
    let module: crate::materials::Module = serde_json::from_slice(bytes).unwrap();
    let base =
        crate::content::Pack::parse(include_bytes!("../testdata/reference-home/core/world.json"))
            .unwrap();
    let (pack, stage) = module.apply(base).unwrap();
    assert_eq!(pack.materials.len(), 32);
    assert_eq!(pack.reactions.len(), 15);
    let mut scene = Basin::native(crate::Layout::WIDE, 42, pack.clone());
    stage.unwrap().place(&mut scene);
    assert!(scene.cells.iter().any(|c| *c == Body(18)));
    assert!(scene.cells.iter().any(|c| *c == Sand(22)));
    let mut world = Basin::allocate(64, 32, 42, pack);
    let i = 16 * world.w + 16;
    let j = i - world.w;
    for rule in file["reactions"].as_array().unwrap() {
        let r: crate::content::Rule = serde_json::from_value(rule.clone()).unwrap();
        let start = world.element(r.input);
        world.install(i, start);
        world.install(j, Air);
        assert!(
            !world.react(i, r.input),
            "must not react without contact or heat"
        );
        if let Some(contact) = r.contact {
            world.install(j, world.element(contact));
        } else {
            assert!(r.threshold.is_some());
            world.install(j, world.element(5));
        }
        let limit = r.contact_ticks.unwrap_or(1);
        for _ in 1..limit {
            assert!(!world.react(i, r.input), "must observe the dwell time");
            assert_eq!(world.cells[i], start);
        }
        assert!(world.react(i, r.input), "expected conversion for {rule}");
        assert_eq!(world.cells[i], world.element(r.output));
    }
}
