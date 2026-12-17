// Fixed-point, open moisture model. Each cell represents a 2x2 pixel parcel.
// Two buffers prevent row order from changing the flow.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sky {
    w: usize,
    h: usize,
    humidity: Vec<u16>,
    next: Vec<u16>,
    cloud: Vec<u16>,
    rng: u32,
}
impl Sky {
    pub fn new(width: usize, height: usize, seed: u32) -> Self {
        let w = width.div_ceil(2);
        let h = (height / 5).max(5);
        let mut sky = Self {
            w,
            h,
            humidity: vec![0; w * h],
            next: vec![0; w * h],
            cloud: vec![0; w * h],
            rng: seed ^ 0x7d35_38af,
        };
        for _ in 0..(w / 20).max(1) {
            let x = sky.random(w);
            let y = h / 3 + sky.random((h / 3).max(1));
            sky.plume(x, y, 3000)
        }
        sky
    }
    fn random(&mut self, n: usize) -> usize {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng >> 8) as usize % n
    }
    fn plume(&mut self, x: usize, y: usize, strength: u16) {
        for dy in -3i32..=3 {
            for dx in -7i32..=7 {
                let d = dx * dx + dy * dy * 5;
                if d >= 50 {
                    continue;
                }
                let i = (y as i32 + dy).clamp(0, self.h as i32 - 1) as usize * self.w
                    + (x as i32 + dx).rem_euclid(self.w as i32) as usize;
                self.humidity[i] = self.humidity[i]
                    .saturating_add((strength as i32 * (50 - d) / 50) as u16)
                    .min(6000)
            }
        }
    }
    pub fn step(&mut self, tick: u64, mode: usize, soil: &[u8], depth: &[usize], scale: usize) {
        let wet = matches!(mode, 1 | 3 | 4);
        let wind = match mode {
            2 => 165,
            4 => 115,
            _ => 48,
        };
        let w = self.w;
        if tick.is_multiple_of(if wet { 25 } else { 60 }) {
            let x = self.random(w);
            let y = self.h / 3 + self.random((self.h / 2).max(1));
            self.plume(x, y, if wet { 2800 } else { 2100 });
        }
        for y in 0..self.h {
            for x in 0..w {
                let i = y * w + x;
                let here = self.humidity[i] as i32;
                let left = self.humidity[y * w + (x + w - 1) % w] as i32;
                let right = self.humidity[y * w + (x + 1) % w] as i32;
                let up = self.humidity[i.saturating_sub(w).max(x)] as i32;
                let below = self.humidity[(y + 1).min(self.h - 1) * w + x] as i32;
                // Horizontal advection with shear, buoyant ascent and diffusion.
                let drift = wind + ((self.h - y) * 18 / self.h) as i32;
                let lift = if y > self.h / 3 { 12 + below / 220 } else { 3 };
                let diffusion = 5 * (left + right + up + below - 4 * here);
                let mut vapor =
                    here + (drift * (left - here) + lift * (below - here) + diffusion) / 256;
                if y == self.h - 1 {
                    vapor +=
                        soil[x * 2 * scale] as i32 / 10 + depth[x * 2 * scale].min(6) as i32 * 28
                }
                vapor -= vapor / if y == 0 { 7 } else { 105 };
                let saturation = if wet { 240 } else { 490 } + (y as i32 * 370 / self.h as i32);
                self.next[i] = vapor.clamp(0, 6000) as u16;
                self.cloud[i] = (vapor - saturation).max(0) as u16;
            }
        }
        std::mem::swap(&mut self.humidity, &mut self.next)
    }
    pub fn density(&self, x: usize, y: usize) -> u16 {
        if y / 2 >= self.h {
            return 0;
        }
        self.cloud[y / 2 * self.w + x / 2]
    }
    pub fn rain_origin(&mut self) -> Option<(usize, usize)> {
        // Sample a bounded number of parcels and precipitate from a dense one.
        let mut best = self.random(self.cloud.len());
        for _ in 0..20 {
            let i = self.random(self.cloud.len());
            if self.cloud[i] > self.cloud[best] {
                best = i
            }
        }
        if self.cloud[best] < 80 {
            return None;
        }
        self.humidity[best] = self.humidity[best].saturating_sub(95);
        self.cloud[best] = self.cloud[best].saturating_sub(95);
        Some((best % self.w * 2 + self.random(2), best / self.w * 2 + 2))
    }
}
#[test]
fn transport_and_condensation() {
    let mut a = Sky::new(320, 100, 42);
    a.humidity.fill(0);
    a.plume(50, 14, 3500);
    let mut b = Sky::new(320, 100, 42);
    b.humidity.clone_from(&a.humidity);
    for t in 1..16 {
        a.step(t, 0, &[0; 320], &[0; 320], 1);
        b.step(t, 2, &[0; 320], &[0; 320], 1)
    }
    let center = |s: &Sky| {
        let mut mass = 0u64;
        let mut pos = 0;
        for (i, v) in s.cloud.iter().enumerate() {
            mass += *v as u64;
            pos += *v as u64 * (i % s.w) as u64
        }
        pos / mass
    };
    assert!(center(&b) > center(&a));
    assert!(center(&a) > 50);
    assert!(a.humidity.iter().any(|&v| v > 0));
}
impl Sky {
    pub fn vapor(&mut self, x: usize) {
        let i = (self.h - 1) * self.w + x.min(self.w - 1);
        self.humidity[i] = self.humidity[i].saturating_add(60).min(6000)
    }
}
impl Sky {
    pub fn fits(&self, other: &Self) -> bool {
        let n = other.w * other.h;
        (self.w, self.h) == (other.w, other.h)
            && self.humidity.len() == n
            && self.next.len() == n
            && self.cloud.len() == n
            && self.humidity.iter().all(|&v| v <= 6000)
    }
}
impl Sky {
    pub fn force(&mut self, tick: u64, cloud: u32, humidity: u32) {
        if tick % 10 == 1 && cloud > 0 {
            let x = self.random(self.w);
            let y = self.h / 3 + self.random((self.h / 3).max(1));
            self.plume(x, y, (cloud * 26) as u16);
        }
        for v in self.humidity.iter_mut().step_by(5) {
            *v = v.saturating_add((humidity / 10) as u16).min(6000)
        }
    }
}
