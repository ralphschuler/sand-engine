//! Owned, bounds-checked entry point for applications that don't have their own raster.
use crate::{chunks::Chunks, validate_catalog, Cell, Material, ParticleField, Rule};
use serde::Deserialize;
use std::io;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub(crate) version: u8,
    pub(crate) water: u8,
    pub(crate) materials: Vec<Material>,
    #[serde(default)]
    pub(crate) reactions: Vec<Rule>,
}

impl Catalog {
    pub fn from_json(data: &[u8]) -> io::Result<Self> {
        if data.len() > 65536 {
            return Err(io::Error::other("catalog JSON exceeds 64 KiB"));
        }
        let catalog: Self = serde_json::from_slice(data)?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub(crate) fn validate(&self) -> io::Result<()> {
        if self.version != 1 {
            return Err(io::Error::other(
                "expected standalone material catalog version 1",
            ));
        }
        validate_catalog(&self.materials, &self.reactions, self.water)
    }

    pub fn materials(&self) -> &[Material] {
        &self.materials
    }
}

pub struct Grid {
    w: usize,
    h: usize,
    cells: Vec<Cell>,
    shade: Vec<u8>,
    thermal: Vec<[u8; 2]>,
    exposure: Vec<u16>,
    moved: Vec<bool>,
    chunks: Chunks,
    seed: u32,
    rng: u32,
    tick: u64,
    sand_in: u64,
    sand_out: u64,
    eroded: u64,
    floated: u64,
    catalog: Catalog,
    wind: bool,
}

impl Grid {
    pub fn new(w: usize, h: usize, seed: u32, catalog: Catalog) -> io::Result<Self> {
        catalog.validate()?;
        let n = w
            .checked_mul(h)
            .filter(|&n| w > 0 && h >= 2 && n <= 8_388_608)
            .ok_or_else(|| {
                io::Error::other("grid must be nonempty and use at most 8388608 cells")
            })?;
        Ok(Self {
            w,
            h,
            seed,
            rng: seed,
            catalog,
            cells: vec![Cell::Air; n],
            shade: vec![0; n],
            thermal: vec![[0, 0]; n],
            exposure: vec![0; n],
            moved: vec![false; n],
            chunks: Chunks::new(w, h),
            tick: 0,
            sand_in: 0,
            sand_out: 0,
            eroded: 0,
            floated: 0,
            wind: false,
        })
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn cell(&self, x: usize, y: usize) -> Option<Cell> {
        (x < self.w && y < self.h).then(|| self.cells[y * self.w + x])
    }

    /// Place one valid cell in an unoccupied position. Returns false if rejected.
    pub fn place(&mut self, x: usize, y: usize, cell: Cell) -> bool {
        if self.cell(x, y) != Some(Cell::Air) {
            return false;
        }
        if let Some(id) = crate::material(cell, self.catalog.water) {
            let Some(mat) = self.catalog.materials.get(id as usize) else {
                return false;
            };
            if crate::element(mat) != cell {
                return false;
            }
        }
        let i = y * self.w + x;
        self.field().install(i, cell);
        true
    }

    pub fn set_wind(&mut self, enabled: bool) {
        self.wind = enabled;
    }

    /// Advance exactly one logical tick, independent of wall clock.
    pub fn step(&mut self) {
        self.tick += 1;
        let width = self.w;
        self.field().step(0..width);
    }

    fn field(&mut self) -> ParticleField<'_> {
        ParticleField {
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
            floated: &mut self.floated,
            materials: &self.catalog.materials,
            reactions: &self.catalog.reactions,
            water: self.catalog.water,
            seed: self.seed,
            origin: 0,
            tick: self.tick,
            wind: self.wind,
            erosion: None,
        }
    }
}
