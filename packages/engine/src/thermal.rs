//! Optional, sparse thermal state for a data-defined material grid.
//! All transfers in this module stay inside the occupied cells of a closed world.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

type Point = (usize, usize);
const MIN_C: f64 = -273.15;
const MAX_C: f64 = 20_000.0;
const MAX_RANGE: usize = 32;
pub(crate) const DENSITY_RANGE: std::ops::RangeInclusive<f64> = 0.01..=100_000.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThermalCatalog {
    version: u8,
    ambient_c: f64,
    tick_seconds: f64,
    cell_volume_m3: f64,
    materials: BTreeMap<String, ThermalMaterial>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThermalMaterial {
    density_kg_per_m3: f64,
    specific_heat_j_per_kg_k: f64,
    #[serde(rename = "conductivityWPerMK")]
    conductivity_w_per_mk: f64,
    #[serde(default)]
    blocks_radiation: bool,
    radiation: Option<Radiation>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Radiation {
    min_temperature_c: f64,
    range_cells: usize,
    power_w: f64,
}

fn bad(detail: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail.into())
}

fn within(value: f64, range: std::ops::RangeInclusive<f64>) -> bool {
    value.is_finite() && range.contains(&value)
}

impl ThermalCatalog {
    pub fn from_json(json: &[u8]) -> io::Result<Self> {
        Self::from_named_json("thermal.json", json)
    }

    pub fn from_named_json(path: &str, json: &[u8]) -> io::Result<Self> {
        (|| {
            if json.len() > 262_144 {
                return Err(bad("thermal catalog exceeds 256 KiB"));
            }
            // Validate each material separately so schema errors include its ID.
            let mut raw = serde_json::from_slice::<serde_json::Value>(json)?;
            let raw_materials = raw
                .get_mut("materials")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| bad("materials must be an object"))?;
            if !within(raw_materials.len() as f64, 1.0..=512.0) {
                return Err(bad("materials: expected 1–512 definitions"));
            }
            let mut entries = BTreeMap::new();
            for (id, value) in std::mem::take(raw_materials) {
                let material = serde_json::from_value::<ThermalMaterial>(value)
                    .map_err(|e| bad(format!("materials.{id}: {e}")))?;
                material.validate(&id)?;
                entries.insert(id, material);
            }
            let mut result = serde_json::from_value::<Self>(raw)?;
            if result.version != 2
                || !within(result.ambient_c, MIN_C..=MAX_C)
                || !within(result.tick_seconds, 0.0001..=1.0)
                || !within(result.cell_volume_m3, 1e-12..=1.0)
            {
                return Err(bad(
                    "expected version 2 and valid ambientC, tickSeconds and cellVolumeM3",
                ));
            }
            result.materials = entries;
            Ok(result)
        })()
        .map_err(|e: io::Error| bad(format!("{path}: {e}")))
    }
}

impl ThermalMaterial {
    fn validate(&self, id: &str) -> io::Result<()> {
        let slug = |s: &str| {
            !s.is_empty()
                && s.len() <= 48
                && s.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
                })
        };
        if !id.split_once(':').is_some_and(|(a, b)| slug(a) && slug(b)) {
            return Err(bad(format!("materials.{id}: expected namespace:name")));
        }
        let numbers = [
            ("densityKgPerM3", self.density_kg_per_m3, DENSITY_RANGE),
            (
                "specificHeatJPerKgK",
                self.specific_heat_j_per_kg_k,
                1.0..=30_000.0,
            ),
            (
                "conductivityWPerMK",
                self.conductivity_w_per_mk,
                0.0..=10_000.0,
            ),
        ];
        for (field, value, range) in numbers {
            if !within(value, range) {
                return Err(bad(format!("materials.{id}.{field} out of range")));
            }
        }
        if let Some(r) = &self.radiation {
            if !(1..=MAX_RANGE).contains(&r.range_cells) {
                return Err(bad(format!(
                    "materials.{id}.radiation.rangeCells out of range (1–{MAX_RANGE})"
                )));
            }
            if !within(r.min_temperature_c, MIN_C..=MAX_C) || !within(r.power_w, 0.0..=1e6) {
                return Err(bad(format!(
                    "materials.{id}.radiation: invalid minTemperatureC or powerW"
                )));
            }
        }
        Ok(())
    }
}

struct Sample {
    material: usize,
    temperature_c: f64,
    // Zero denotes the material's default positive heat capacity.
    capacity_override: f64,
}

pub struct ThermalWorld {
    size: Point,
    cell_edge_m: f64,
    ambient_c: f64,
    tick_seconds: f64,
    ids: BTreeMap<String, usize>,
    materials: Vec<ThermalMaterial>,
    capacity_j_per_k: Vec<f64>,
    cells: BTreeMap<Point, Sample>,
    active: BTreeSet<Point>,
    emitters: BTreeSet<Point>,
}

impl ThermalWorld {
    pub fn new(width: usize, height: usize, catalog: ThermalCatalog) -> io::Result<Self> {
        if width == 0 || height == 0 || width > 1_000_000 || height > 1_000_000 {
            return Err(bad("each world dimension must be 1–1000000 cells"));
        }
        let mut ids = BTreeMap::new();
        let mut materials = Vec::new();
        let mut capacity = Vec::new();
        for (name, material) in catalog.materials {
            ids.insert(name, materials.len());
            capacity.push(
                material.density_kg_per_m3
                    * catalog.cell_volume_m3
                    * material.specific_heat_j_per_kg_k,
            );
            materials.push(material);
        }
        Ok(Self {
            size: (width, height),
            cell_edge_m: catalog.cell_volume_m3.cbrt(),
            ambient_c: catalog.ambient_c,
            tick_seconds: catalog.tick_seconds,
            ids,
            materials,
            capacity_j_per_k: capacity,
            cells: BTreeMap::new(),
            active: BTreeSet::new(),
            emitters: BTreeSet::new(),
        })
    }

    pub fn occupied_cells(&self) -> usize {
        self.cells.len()
    }

    pub fn temperature_c(&self, x: usize, y: usize) -> Option<f64> {
        self.cells.get(&(x, y)).map(|cell| cell.temperature_c)
    }

    fn inside(&self, p: Point) -> bool {
        p.0 < self.size.0 && p.1 < self.size.1
    }

    pub fn place(&mut self, x: usize, y: usize, id: &str, temperature_c: f64) -> io::Result<()> {
        let p = (x, y);
        let material = *self
            .ids
            .get(id)
            .ok_or_else(|| bad(format!("unknown material {id}")))?;
        if !self.inside(p) || self.cells.contains_key(&p) || !within(temperature_c, MIN_C..=MAX_C) {
            return Err(bad("invalid position, occupied cell or temperature"));
        }
        self.cells.insert(
            p,
            Sample {
                material,
                temperature_c,
                capacity_override: 0.0,
            },
        );
        if self.materials[material].radiation.is_some() {
            self.emitters.insert(p);
        }
        self.active.insert(p);
        Ok(())
    }

    pub fn move_cell(&mut self, from: Point, to: Point) -> io::Result<()> {
        if !self.inside(to) || self.cells.contains_key(&to) {
            return Err(bad("invalid or occupied destination"));
        }
        let sample = self
            .cells
            .remove(&from)
            .ok_or_else(|| bad("empty origin"))?;
        self.cells.insert(to, sample);
        self.active.remove(&from);
        self.active.insert(to);
        if self.emitters.remove(&from) {
            self.emitters.insert(to);
        }
        Ok(())
    }

    /// Apply a caller-accounted energy transfer atomically. Rejects any transfer
    /// that would exceed the supported temperature range.
    pub fn add_energy_j(&mut self, x: usize, y: usize, joules: f64) -> io::Result<()> {
        let p = (x, y);
        let cell = self.cells.get(&p).ok_or_else(|| bad("energy target is empty"))?;
        let temperature = cell.temperature_c + joules / self.capacity(cell);
        if !joules.is_finite() || !within(temperature, MIN_C..=MAX_C) {
            return Err(bad("energy transfer exceeds temperature bounds"));
        }
        self.cells.get_mut(&p).expect("checked cell").temperature_c = temperature;
        self.active.insert(p);
        Ok(())
    }

    /// Atomically apply several caller-accounted energy transfers. Duplicate
    /// positions are combined before validating the final temperature.
    pub fn add_energy_batch(&mut self, transfers: &[(usize, usize, f64)]) -> io::Result<()> {
        let mut totals = BTreeMap::<Point, f64>::new();
        for &(x, y, energy) in transfers {
            if !energy.is_finite() { return Err(bad("energy must be finite")); }
            *totals.entry((x, y)).or_default() += energy;
        }
        let mut temperatures = Vec::with_capacity(totals.len());
        for (p, energy) in totals {
            let cell = self.cells.get(&p).ok_or_else(|| bad("energy target is empty"))?;
            let temperature = cell.temperature_c + energy / self.capacity(cell);
            if !energy.is_finite() || !within(temperature, MIN_C..=MAX_C) {
                return Err(bad("energy transfer exceeds temperature bounds"));
            }
            temperatures.push((p, temperature));
        }
        for (p, temperature) in temperatures {
            self.cells.get_mut(&p).expect("validated cell").temperature_c = temperature;
            self.active.insert(p);
        }
        Ok(())
    }

    pub(crate) fn swap_occupied(&mut self, from: Point, to: Point) {
        let a = self.cells.remove(&from).expect("checked origin");
        let b = self.cells.remove(&to).expect("checked destination");
        self.cells.insert(from, b);
        self.cells.insert(to, a);
        let a_lights = self.emitters.remove(&from);
        let b_lights = self.emitters.remove(&to);
        if a_lights {
            self.emitters.insert(to);
        }
        if b_lights {
            self.emitters.insert(from);
        }
        self.active.extend([from, to]);
    }

    pub(crate) fn replace_material(&mut self, pos: Point, id: &str) {
        let idx = self.ids[id];
        let cell = self.cells.get_mut(&pos).expect("checked reaction position");
        cell.material = idx;
        cell.capacity_override = 0.0;
        if self.materials[idx].radiation.is_some() {
            self.emitters.insert(pos);
        } else {
            self.emitters.remove(&pos);
        }
        self.active.insert(pos);
    }

    pub(crate) fn set_mass_kg(&mut self, pos: Point, mass: f64) {
        let cell = self.cells.get_mut(&pos).expect("checked reaction position");
        cell.capacity_override = mass * self.materials[cell.material].specific_heat_j_per_kg_k;
        self.active.insert(pos);
    }

    fn capacity(&self, cell: &Sample) -> f64 {
        if cell.capacity_override > 0.0 {
            cell.capacity_override
        } else {
            self.capacity_j_per_k[cell.material]
        }
    }

    /// Thermal energy relative to the ambient baseline, not total system energy.
    pub fn energy_j(&self) -> f64 {
        self.cells
            .values()
            .map(|c| (c.temperature_c - self.ambient_c) * self.capacity(c))
            .sum()
    }

    fn conductive_pairs(&self) -> BTreeSet<(Point, Point)> {
        let mut pairs = BTreeSet::new();
        for &(x, y) in &self.active {
            let from = (x, y);
            let neighbors = [
                x.checked_sub(1).map(|a| (a, y)),
                y.checked_sub(1).map(|b| (x, b)),
                Some((x + 1, y)),
                Some((x, y + 1)),
            ];
            for to in neighbors
                .into_iter()
                .flatten()
                .filter(|to| self.cells.contains_key(to))
            {
                if from < to {
                    pairs.insert((from, to));
                } else {
                    pairs.insert((to, from));
                }
            }
        }
        pairs
    }

    fn blocks(&self, p: (isize, isize), target: Point) -> bool {
        let q = (p.0 as usize, p.1 as usize);
        q != target
            && self
                .cells
                .get(&q)
                .is_some_and(|c| self.materials[c.material].blocks_radiation)
    }

    fn visible(&self, from: Point, to: Point) -> bool {
        let (mut x, mut y) = (from.0 as isize, from.1 as isize);
        let (tx, ty) = (to.0 as isize, to.1 as isize);
        let (dx, dy) = ((tx - x).abs(), (ty - y).abs());
        let (sx, sy) = ((tx - x).signum(), (ty - y).signum());
        let (mut ix, mut iy) = (0, 0);
        while (x, y) != (tx, ty) {
            let a = (2 * ix + 1) * dy;
            let b = (2 * iy + 1) * dx;
            if a == b {
                if self.blocks((x + sx, y), to) || self.blocks((x, y + sy), to) {
                    return false;
                }
                x += sx;
                y += sy;
                ix += 1;
                iy += 1;
            } else if a < b {
                x += sx;
                ix += 1;
            } else {
                y += sy;
                iy += 1;
            }
            if self.blocks((x, y), to) {
                return false;
            }
        }
        true
    }

    fn radiative_targets(&self, src: Point, radius: usize) -> Vec<(Point, f64)> {
        let mut targets = Vec::new();
        let radius_sq = radius * radius;
        let temp = self.cells[&src].temperature_c;
        for x in src.0.saturating_sub(radius)..=(src.0 + radius).min(self.size.0 - 1) {
            for y in src.1.saturating_sub(radius)..=(src.1 + radius).min(self.size.1 - 1) {
                let (dx, dy) = (x.abs_diff(src.0), y.abs_diff(src.1));
                let dist_sq = dx * dx + dy * dy;
                let dst = (x, y);
                if dist_sq > 0
                    && dist_sq <= radius_sq
                    && self.cells.get(&dst).is_some_and(|c| c.temperature_c < temp)
                    && self.visible(src, dst)
                {
                    targets.push((dst, 1.0 / dist_sq as f64));
                }
            }
        }
        targets
    }

    /// One deterministic, fixed-duration transfer. No frame-rate-dependent time input.
    pub fn step(&mut self) {
        let mut requested = Vec::new();
        let mut add_transfer = |src: Point, dst: Point, energy: f64| {
            if energy > 1e-12 {
                requested.push((src, dst, energy));
            } else if energy < -1e-12 {
                requested.push((dst, src, -energy));
            }
        };
        for (a, b) in self.conductive_pairs() {
            let (left, right) = (&self.cells[&a], &self.cells[&b]);
            let (kl, kr) = (
                self.materials[left.material].conductivity_w_per_mk,
                self.materials[right.material].conductivity_w_per_mk,
            );
            if kl == 0.0 || kr == 0.0 {
                continue;
            }
            let shared = 2.0 * kl * kr / (kl + kr);
            let diff = left.temperature_c - right.temperature_c;
            let (cl, cr) = (self.capacity(left), self.capacity(right));
            let equilibrium_j = diff / (cl.recip() + cr.recip());
            let flux_j = diff * shared * self.cell_edge_m * self.tick_seconds;
            // Each cell has four edges; cap a transfer at one-eighth of pair equilibrium.
            add_transfer(
                a,
                b,
                equilibrium_j.signum() * flux_j.abs().min(equilibrium_j.abs() / 8.0),
            );
        }
        for &src in &self.emitters {
            let cell = &self.cells[&src];
            let Some(r) = &self.materials[cell.material].radiation else {
                continue;
            };
            let excess = cell.temperature_c - self.ambient_c.max(r.min_temperature_c);
            if excess <= 0.0 {
                continue;
            }
            let budget = (r.power_w * self.tick_seconds)
                .min(excess * self.capacity(cell) / 8.0);
            let targets = self.radiative_targets(src, r.range_cells);
            // Do not amplify the nearest distant target merely because it is the only one.
            let norm = targets
                .iter()
                .map(|(_, weight)| weight)
                .sum::<f64>()
                .max(1.0);
            for (dst, weight) in targets {
                add_transfer(src, dst, budget * weight / norm);
            }
        }
        // A very light cell can receive energy from many emitters. Bound the total
        // incoming and outgoing joules against snapshot extrema, not each edge alone.
        #[derive(Default)]
        struct Limit {
            received_j: f64,
            sent_j: f64,
            hottest_source: Option<f64>,
            coolest_target: Option<f64>,
        }
        let mut limits = BTreeMap::<Point, Limit>::new();
        for &(src, dst, joules) in &requested {
            let donor = limits.entry(src).or_default();
            donor.sent_j += joules;
            let target_c = self.cells[&dst].temperature_c;
            donor.coolest_target = Some(donor.coolest_target.map_or(target_c, |v| v.min(target_c)));
            let recipient = limits.entry(dst).or_default();
            recipient.received_j += joules;
            let source_c = self.cells[&src].temperature_c;
            recipient.hottest_source = Some(
                recipient
                    .hottest_source
                    .map_or(source_c, |v| v.max(source_c)),
            );
        }
        let mut transfers = BTreeMap::<Point, f64>::new();
        let mut next_active = BTreeSet::new();
        for (src, dst, joules) in requested {
            let donor = &limits[&src];
            let recipient = &limits[&dst];
            let src_cell = &self.cells[&src];
            let dst_cell = &self.cells[&dst];
            let donor_cap = (src_cell.temperature_c - donor.coolest_target.unwrap())
                * self.capacity(src_cell);
            let recipient_cap = (recipient.hottest_source.unwrap() - dst_cell.temperature_c)
                * self.capacity(dst_cell);
            let factor = 1.0_f64
                .min(donor_cap / donor.sent_j)
                .min(recipient_cap / recipient.received_j);
            let accepted = joules * factor;
            if accepted > 1e-12 {
                next_active.insert(src);
                next_active.insert(dst);
            }
            *transfers.entry(src).or_default() -= accepted;
            *transfers.entry(dst).or_default() += accepted;
        }
        self.active = next_active;
        for (p, energy) in transfers {
            if energy.abs() <= 1e-12 {
                continue;
            }
            if let Some(capacity) = self.cells.get(&p).map(|cell| self.capacity(cell)) {
                if let Some(cell) = self.cells.get_mut(&p) {
                    cell.temperature_c += energy / capacity;
                    self.active.insert(p);
                }
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_mass_changes_conductive_response_without_losing_heat() {
        let catalog = ThermalCatalog::from_named_json("capacity", br#"{
            "version":2, "ambientC":20, "tickSeconds":0.1, "cellVolumeM3":0.000001,
            "materials":{"core:sample":{"densityKgPerM3":1000,
                "specificHeatJPerKgK":1000,"conductivityWPerMK":1}}
        }"#).unwrap();
        let mut world = ThermalWorld::new(2, 1, catalog).unwrap();
        world.place(0, 0, "core:sample", 60.0).unwrap();
        world.place(1, 0, "core:sample", 20.0).unwrap();
        world.set_mass_kg((1, 0), 0.004);
        let before = world.energy_j();
        world.step();
        let cooling = 60.0 - world.temperature_c(0, 0).unwrap();
        let warming = world.temperature_c(1, 0).unwrap() - 20.0;
        assert!(warming > 0.0);
        assert!((cooling / warming - 4.0).abs() < 1e-6);
        assert!((world.energy_j() - before).abs() < 1e-8);
    }
}
