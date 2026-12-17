//! Deterministic direct light on a bounded cell grid.
//!
//! RGB values are additive, saturating byte-channel intensities, not a
//! calibrated photometric model. There is no bounce, scattering or thermal
//! coupling; callers decide opacity independently of material/thermal data.
use std::collections::BTreeMap;
use std::io;

pub const MAX_LIGHT_RADIUS: u16 = 64;
pub const MAX_LIGHT_EMITTERS: usize = 1024;
const MAX_LIGHT_CELLS: usize = 8_388_608;
const MAX_RAY_CELL_VISITS: u64 = 32 * 1024 * 1024;
const BIN_SIDE: usize = 64;

/// Point emitter. Intensity and each color channel are in 0..=255.
/// Radius is inclusive (1..=64 cells).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LightEmitter {
    pub x: usize,
    pub y: usize,
    pub color: [u8; 3],
    pub intensity: u8,
    pub radius: u16,
}

#[derive(Clone, Copy, Debug)]
struct Footprint {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Footprint {
    fn new(source: LightEmitter, width: usize, height: usize) -> Self {
        let r = usize::from(source.radius);
        Self {
            x0: source.x.saturating_sub(r),
            y0: source.y.saturating_sub(r),
            x1: (source.x + r).min(width - 1),
            y1: (source.y + r).min(height - 1),
        }
    }

    fn cells(self) -> u64 {
        ((self.x1 + 1 - self.x0) * (self.y1 + 1 - self.y0)) as u64
    }
}

/// A snapshot of lighting geometry, independent of world contents.
/// Rebuild when ambient light or point emitters change.
#[derive(Debug)]
pub struct LightField {
    width: usize,
    height: usize,
    ambient: u8,
    emitters: Vec<(LightEmitter, Footprint)>,
    // Each emitter is appended only to bins intersecting its clipped footprint.
    // The full-frame renderer instead visits the footprints directly.
    bins: BTreeMap<(usize, usize), Vec<usize>>,
}

impl LightField {
    pub fn new(
        width: usize,
        height: usize,
        ambient: u8,
        emitters: impl IntoIterator<Item = LightEmitter>,
    ) -> io::Result<Self> {
        if width == 0
            || height == 0
            || width
                .checked_mul(height)
                .is_none_or(|n| n > MAX_LIGHT_CELLS)
        {
            return Err(invalid("lighting grid must contain 1..=8388608 cells"));
        }

        let mut field = Self {
            width,
            height,
            ambient,
            emitters: Vec::new(),
            bins: BTreeMap::new(),
        };
        let mut visits = 0;
        for (i, source) in emitters.into_iter().enumerate() {
            if i >= MAX_LIGHT_EMITTERS {
                return Err(invalid("lighting emitter count exceeds 1024"));
            }
            if source.x >= width
                || source.y >= height
                || !(1..=MAX_LIGHT_RADIUS).contains(&source.radius)
            {
                return Err(invalid(
                    "lighting emitter coordinate or radius out of bounds",
                ));
            }
            if source.intensity == 0 || source.color == [0; 3] {
                continue;
            }

            let bounds = Footprint::new(source, width, height);
            // A supercover ray with both endpoint differences <= radius
            // examines at most three cells per diagonal step, otherwise one.
            visits += bounds.cells() * (3 * u64::from(source.radius) + 1);
            if visits > MAX_RAY_CELL_VISITS {
                return Err(invalid(
                    "lighting visibility work exceeds the per-frame budget",
                ));
            }

            let index = field.emitters.len();
            field.emitters.push((source, bounds));
            for by in bounds.y0 / BIN_SIDE..=bounds.y1 / BIN_SIDE {
                for bx in bounds.x0 / BIN_SIDE..=bounds.x1 / BIN_SIDE {
                    field.bins.entry((bx, by)).or_default().push(index);
                }
            }
        }
        Ok(field)
    }

    /// Probe one in-bounds point, searching only emitters in its spatial bin.
    /// The opacity predicate must represent a fixed occupancy snapshot.
    pub fn sample(
        &self,
        x: usize,
        y: usize,
        mut is_opaque: impl FnMut(usize, usize) -> bool,
    ) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let mut result = [self.ambient; 3];
        if let Some(indices) = self.bins.get(&(x / BIN_SIDE, y / BIN_SIDE)) {
            for &i in indices {
                add_direct(&mut result, self.emitters[i].0, x, y, &mut is_opaque);
            }
        }
        Some(result)
    }

    /// Compute row-major RGB values. Only emitter footprints trace rays; the
    /// rest of the world incurs one linear ambient fill, no occupancy queries.
    pub fn frame(&self, mut is_opaque: impl FnMut(usize, usize) -> bool) -> Vec<[u8; 3]> {
        let mut pixels = vec![[self.ambient; 3]; self.width * self.height];
        for &(source, bounds) in &self.emitters {
            for y in bounds.y0..=bounds.y1 {
                let row = y * self.width;
                for x in bounds.x0..=bounds.x1 {
                    add_direct(&mut pixels[row + x], source, x, y, &mut is_opaque);
                }
            }
        }
        pixels
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn add_direct(
    result: &mut [u8; 3],
    source: LightEmitter,
    x: usize,
    y: usize,
    is_opaque: &mut impl FnMut(usize, usize) -> bool,
) {
    if *result == [255; 3] {
        return;
    }
    let r = usize::from(source.radius);
    let dx = x.abs_diff(source.x);
    let dy = y.abs_diff(source.y);
    // A bin lookup can include distant coordinates; clamp before squaring.
    if dx > r || dy > r {
        return;
    }
    let dist2 = dx * dx + dy * dy;
    let extent = r * r + 1;
    if dist2 >= extent {
        return;
    }
    // One division per channel avoids a second rounding for colored sources.
    let numerator = u32::from(source.intensity) * (extent - dist2) as u32;
    let denominator = 255 * extent as u32;
    let added = source
        .color
        .map(|c| (u32::from(c) * numerator / denominator) as u8);
    if added == [0; 3] || !visible((source.x, source.y), (x, y), is_opaque) {
        return;
    }

    for (out, light) in result.iter_mut().zip(added) {
        *out = out.saturating_add(light);
    }
}

/// Integer supercover line test. The emitter cell and the receiving surface
/// itself never obscure the ray. Both sides of a corner crossing are tested,
/// so diagonal rays cannot pass through a blocked corner or leak across bins.
fn visible(
    from: (usize, usize),
    to: (usize, usize),
    is_opaque: &mut impl FnMut(usize, usize) -> bool,
) -> bool {
    let (mut x, mut y) = (from.0 as i32, from.1 as i32);
    let (tx, ty) = (to.0 as i32, to.1 as i32);
    let (dx, dy) = ((tx - x).abs(), (ty - y).abs());
    let (sx, sy) = ((tx - x).signum(), (ty - y).signum());
    let (mut ix, mut iy) = (0, 0);
    let mut blocked = |x: i32, y: i32| (x, y) != (tx, ty) && is_opaque(x as usize, y as usize);
    while (x, y) != (tx, ty) {
        let a = (2 * ix + 1) * dy;
        let b = (2 * iy + 1) * dx;
        match a.cmp(&b) {
            std::cmp::Ordering::Equal => {
                if blocked(x + sx, y) || blocked(x, y + sy) {
                    return false;
                }
                x += sx;
                y += sy;
                ix += 1;
                iy += 1;
            }
            std::cmp::Ordering::Less => {
                x += sx;
                ix += 1;
            }
            std::cmp::Ordering::Greater => {
                y += sy;
                iy += 1;
            }
        }
        if blocked(x, y) {
            return false;
        }
    }
    true
}
