//! Shared cellular update and tile wakeup. No I/O or app services.
use crate::{
    chunks::{self, Chunks, CH, CW},
    element, material, Cell, Material, Rule,
};
use Cell::*;

/// Zero-copy view for embedders with their own world storage.
/// The grid and side arrays must all be w*h, with matching nonempty chunks,
/// and use a validated catalog. For checked construction, use crate::Grid.
pub struct ParticleField<'a> {
    pub w: usize,
    pub h: usize,
    pub cells: &'a mut [Cell],
    pub shade: &'a mut [u8],
    pub thermal: &'a mut [[u8; 2]],
    pub exposure: &'a mut [u16],
    pub moved: &'a mut [bool],
    pub chunks: &'a mut Chunks,
    pub rng: &'a mut u32,
    pub sand_in: &'a mut u64,
    pub sand_out: &'a mut u64,
    pub eroded: &'a mut u64,
    pub floated: &'a mut u64,
    pub materials: &'a [Material],
    pub reactions: &'a [Rule],
    pub water: u8,
    pub seed: u32,
    pub origin: u64,
    pub tick: u64,
    pub wind: bool,
    pub erosion: Option<u32>,
}

pub fn random_index(rng: &mut u32, n: usize) -> usize {
    *rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
    (*rng >> 8) as usize % n
}

impl ParticleField<'_> {
    fn element(&self, id: u8) -> Cell {
        element(&self.materials[id as usize])
    }

    fn material(&self, cell: Cell) -> Option<u8> {
        material(cell, self.water)
    }

    fn random(&mut self, n: usize) -> usize {
        random_index(self.rng, n)
    }

    pub fn swap(&mut self, i: usize, j: usize) {
        self.cells.swap(i, j);
        self.shade.swap(i, j);
        self.thermal.swap(i, j);
        self.exposure.swap(i, j);
        self.chunks.wake(i % self.w, i / self.w);
        self.chunks.wake(j % self.w, j / self.w);
    }
    pub fn install(&mut self, i: usize, c: Cell) {
        self.cells[i] = c;
        self.shade[i] = chunks::hash(
            self.seed ^ self.tick as u32,
            self.origin.wrapping_mul(65537).wrapping_add(i as u64),
        ) as u8;
        self.exposure[i] = 0;
        self.thermal[i] = if let Some(id) = self.material(c) {
            let m = &self.materials[id as usize];
            [m.heat, m.fuel]
        } else {
            [0, 0]
        };
        self.chunks.wake(i % self.w, i / self.w)
    }
    fn transform(&mut self, i: usize, out: Option<u8>) {
        let c = out.map_or(Air, |id| self.element(id));
        if matches!(self.cells[i], Sand(_)) {
            *self.sand_out += 1
        }
        if matches!(c, Sand(_)) {
            *self.sand_in += 1
        }
        self.install(i, c)
    }
    pub fn react(&mut self, i: usize, id: u8) -> bool {
        let x = i % self.w;
        let y = i / self.w;
        let ns = [
            if x > 0 { i - 1 } else { i },
            if x + 1 < self.w { i + 1 } else { i },
            if y > 0 { i - self.w } else { i },
            if y + 1 < self.h { i + self.w } else { i },
        ];
        let m = &self.materials[id as usize];
        let mut temp = self.thermal[i][0].saturating_sub(3);
        let fuel = self.thermal[i][1];
        if m.heat > 0 && fuel > 0 {
            temp = temp.max(m.heat)
        }
        for &j in &ns {
            if matches!(self.cells[j], Body(_) | Gas(_) | Sand(_)) {
                temp = temp.max(self.thermal[j][0].saturating_sub(25) / 2)
            }
        }
        self.thermal[i][0] = temp;
        for r in self.reactions {
            if r.input != id {
                continue;
            }
            let matches = r.threshold.is_some_and(|v| temp >= v)
                || r.contact.is_some_and(|v| {
                    ns.iter()
                        .any(|&j| j != i && self.material(self.cells[j]) == Some(v))
                });
            if !matches {
                if r.dry_loss > 0 && self.exposure[i] > 0 {
                    self.exposure[i] = self.exposure[i].saturating_sub(r.dry_loss as u16);
                    if self.exposure[i] > 0 {
                        self.chunks.wake(x, y)
                    }
                }
                continue;
            }
            {
                if let Some(limit) = r.contact_ticks {
                    self.exposure[i] = self.exposure[i].saturating_add(1);
                    if self.exposure[i] < limit {
                        self.chunks.wake(x, y);
                        continue;
                    }
                }
                self.transform(i, Some(r.output));
                self.thermal[i][0] = 0;
                return true;
            }
        }
        if temp > 0 || fuel > 0 {
            self.chunks.wake(x, y)
        }
        if fuel > 0 {
            if fuel == 1 {
                self.transform(i, m.expires);
                return true;
            }
            self.thermal[i][1] -= 1;
            if let Some(out) = m.emits {
                if y > 0 && self.tick.is_multiple_of(4) && self.cells[i - self.w] == Air {
                    self.install(i - self.w, self.element(out));
                    self.moved[i - self.w] = true
                }
            }
        }
        false
    }
    // Visit each row from below, with independent scan and tie-breaking directions.
    // Sideways water is stamped so it cannot travel across a row in one step.
    pub fn step(&mut self, area: std::ops::Range<usize>) {
        self.chunks.start(area.start, area.end);
        for (c, &on) in self.chunks.work.iter().enumerate() {
            if !on {
                continue;
            }
            let x = (c % self.chunks.cols) * CW;
            let y = (c / self.chunks.cols) * CH;
            for k in y..(y + CH).min(self.h) {
                let a = k * self.w;
                self.moved[a + x..a + (x + CW).min(self.w)].fill(false)
            }
        }
        for y in (0..self.h - 1).rev() {
            let rev = self.random(2) == 0;
            for n in 0..self.chunks.cols {
                let col = if rev { self.chunks.cols - 1 - n } else { n };
                if !self.chunks.work[y / CH * self.chunks.cols + col] {
                    continue;
                }
                let start = col * CW;
                let end = (start + CW).min(self.w);
                'cells: for j in start..end {
                    let x = if rev { end - 1 - (j - start) } else { j };
                    let i = y * self.w + x;
                    let c = self.cells[i];
                    if matches!(c, Air | Rock) || self.moved[i] {
                        continue;
                    }
                    if let Body(id) | Gas(id) | Sand(id) = c {
                        if (!matches!(c, Sand(_)) || self.reactions.iter().any(|r| r.input == id))
                            && self.react(i, id)
                        {
                            continue;
                        }
                        if matches!(c, Body(_)) {
                            continue;
                        }
                        if matches!(c, Gas(_)) {
                            if y == 0 {
                                self.install(i, Air);
                                continue;
                            }
                            let shift = if self.wind || self.random(2) == 0 {
                                1
                            } else {
                                -1
                            };
                            for dx in [shift, 0, -shift] {
                                let dest = x as i32 + dx;
                                if dest < 0 || dest >= self.w as i32 {
                                    continue;
                                }
                                let j = (y - 1) * self.w + dest as usize;
                                if self.cells[j] == Air {
                                    self.swap(i, j);
                                    self.moved[j] = true;
                                    break;
                                }
                            }
                            continue;
                        }
                    }
                    let down = i + self.w;
                    if c == Water && self.cells[down] == Air && x > 0 && x + 1 < self.w {
                        if let Some(erosion) = self.erosion {
                            let r = chunks::hash(
                                self.seed ^ (self.tick as u32).wrapping_mul(337) ^ y as u32,
                                self.origin + x as u64,
                            );
                            if r % 100 < erosion {
                                for j in if r & 256 == 0 {
                                    [i - 1, i + 1]
                                } else {
                                    [i + 1, i - 1]
                                } {
                                    if matches!(self.cells[j], Sand(_))
                                        && !self.moved[j]
                                        && self.cells[j + self.w].solid()
                                        && (y == 0 || matches!(self.cells[j - self.w], Air | Water))
                                    {
                                        self.swap(i, j);
                                        self.moved[j] = true;
                                        *self.eroded += 1;
                                        continue 'cells;
                                    }
                                }
                            }
                        }
                    }
                    let sinks = matches!(c,Sand(id) if self.materials[id as usize].density>self.materials[self.water as usize].density);
                    let can = |other| other == Air || (sinks && other == Water);
                    if can(self.cells[down]) {
                        self.swap(i, down);
                        continue;
                    }
                    if c == Seed {
                        if self.cells[down] == Water {
                            let to = if self.wind || self.random(2) == 0 {
                                x.saturating_add(1).min(self.w - 1)
                            } else {
                                x.saturating_sub(1)
                            };
                            if self.cells[y * self.w + to] == Air {
                                self.swap(i, y * self.w + to);
                                self.moved[y * self.w + to] = true;
                                *self.floated += 1
                            } else {
                                self.chunks.wake(x, y)
                            }
                        }
                        continue;
                    }
                    let left = self.random(2) == 0;
                    let mut lateral = None;
                    for go_left in [left, !left] {
                        if (go_left && x == 0) || (!go_left && x + 1 == self.w) {
                            continue;
                        }
                        let side = if go_left { i - 1 } else { i + 1 };
                        if matches!(self.cells[side], Rock | Body(_)) {
                            continue;
                        }
                        if can(self.cells[side + self.w]) {
                            self.swap(i, side + self.w);
                            lateral = None;
                            break;
                        }
                        if c == Water && self.cells[side] == Air && lateral.is_none() {
                            lateral = Some(side)
                        }
                    }
                    if let Some(to) = lateral {
                        self.swap(i, to);
                        self.moved[to] = true
                    }
                }
            }
        }
    }
}
