// Test-only optical probe on the outgoing window buffer. No screen access.
// Match the full-resolution scanline profile to the first presented frame.
use crate::{sand::Basin, Layout};
#[derive(Default)]
pub struct Probe {
    base: Vec<f64>,
    offset: f64,
    residual: f64,
    paused: bool,
}
impl Probe {
    pub fn observe(&mut self, buf: &[u32], w: usize, h: usize, l: Layout, paused: bool) {
        let span = w.min(h * l.width / l.height);
        let height = h.min(w * l.height / l.width);
        if span < l.width || l.width < 1000 {
            return;
        }
        let stride = span;
        let mut line = vec![0.; stride];
        for dy in [9, 15, 21, 27] {
            let y = (h - height) / 2 + (l.height - dy) * height / l.height;
            for (x, p) in line.iter_mut().enumerate() {
                let u = (w - span) / 2 + (2 * x + 1) * span / (2 * stride);
                let rgb = buf[y * w + u];
                *p += ((rgb & 255) + ((rgb >> 8) & 255) + ((rgb >> 16) & 255)) as f64;
            }
        }
        self.paused = paused;

        if self.base.is_empty() {
            self.base = line;
            return;
        }
        let center = self.offset.floor() as usize;
        let mut best = f64::INFINITY;
        for k in center.saturating_sub(2)..=(center + 3).min(stride / 2) {
            let loss = line[40..7 * stride / 16]
                .iter()
                .enumerate()
                .map(|(x, p)| (p - self.base[x + 40 + k]).abs())
                .sum::<f64>();
            if loss < best {
                best = loss;
                self.offset = k as f64;
                self.residual = loss
            }
        }
    }
    pub fn record(&self, b: &Basin, n: usize, us: u128) {
        eprintln!(
            "present,{},{},{},{:.6},{:.6},{},{},{},{}",
            n,
            us,
            b.origin + b.camera as u64,
            b.phase as f64 / 1e9,
            self.offset,
            b.origin,
            b.pending,
            self.paused,
            self.residual
        )
    }
}
pub fn fields(b: &Basin) {
    print!("x,temperature,moisture,elevation,ground_y,surface_y,soil_depth,water,soil_wetness,plant_density,habitat,predator_percent,plant,animal");
    for bio in &b.pack.biomes {
        print!(",{}", bio.id)
    }
    println!();
    for x in b.camera..b.camera + b.view {
        let s = &b.sites[x];
        print!(
            "{},{:.2},{:.2},{:.2},{},{},{},{},{},{},{},{},{},{}",
            b.origin + x as u64,
            s.fields[0] as f64 / 100.,
            s.fields[1] as f64 / 100.,
            s.fields[2] as f64 / 100.,
            b.pack.ground(s, b.h),
            b.floor[x],
            s.depth,
            b.depth[x],
            b.moisture[x],
            s.plants,
            s.habitat,
            s.predators,
            b.plants[x],
            b.animals.iter().filter(|a| a.x == x).count()
        );
        for &weight in &s.weights[..b.pack.biomes.len()] {
            print!(",{:.7}", weight as f64 / 65535.)
        }
        println!()
    }
}
