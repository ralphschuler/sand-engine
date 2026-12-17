pub const CW: usize = 64;
pub const CH: usize = 16;
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Chunks {
    pub cols: usize,
    pub rows: usize,
    pub awake: Vec<bool>,
    pub work: Vec<bool>,
    pub dirty: Vec<bool>,
    pub columns: Vec<bool>,
    pub active: usize,
    pub skipped: usize,
    pub changed: usize,
}
impl Chunks {
    pub fn new(w: usize, h: usize) -> Self {
        let cols = w.div_ceil(CW);
        let rows = h.div_ceil(CH);
        Self {
            cols,
            rows,
            awake: vec![true; cols * rows],
            work: vec![false; cols * rows],
            dirty: vec![false; cols * rows],
            columns: vec![true; w],
            active: 0,
            skipped: 0,
            changed: 0,
        }
    }
    pub fn wake(&mut self, x: usize, y: usize) {
        let c = y / CH * self.cols + x / CW;
        self.columns[x] = true;
        if !self.dirty[c] {
            self.changed += 1;
            self.dirty[c] = true
        }
        for row in y.saturating_sub(1) / CH..=((y + 1) / CH).min(self.rows - 1) {
            for col in x.saturating_sub(1) / CW..=((x + 1) / CW).min(self.cols - 1) {
                self.awake[row * self.cols + col] = true
            }
        }
    }
    pub fn start(&mut self, lo: usize, hi: usize) {
        self.active = 0;
        self.skipped = 0;
        self.changed = 0;
        self.dirty.fill(false);
        for i in 0..self.work.len() {
            let x = i % self.cols * CW;
            if x + CW <= lo || x >= hi {
                self.skipped += 1;
                self.work[i] = false;
                continue;
            }
            self.work[i] = std::mem::take(&mut self.awake[i]);
            self.active += usize::from(self.work[i])
        }
    }
    pub fn shift(&mut self) {
        for row in self.awake.chunks_mut(self.cols) {
            row.copy_within(1.., 0);
            row[self.cols - 1] = true;
            row[self.cols - 2] = true;
        }
        self.columns.copy_within(CW.., 0);
        let w = self.columns.len();
        self.columns[w - CW..].fill(true)
    }
}
// Interpolate seed-keyed control points at integer world coordinates.
pub fn hash(seed: u32, x: u64) -> u32 {
    let mut n = x.wrapping_add(seed as u64).wrapping_mul(0x9e3779b97f4a7c15);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    (n ^ (n >> 27)) as u32
}
pub fn noise(seed: u32, x: u64, period: u64, range: u32) -> i32 {
    let i = x / period;
    let r = x % period;
    let a = (hash(seed, i) % range) as u64;
    let b = (hash(seed, i + 1) % range) as u64;
    ((a * (period - r) + b * r) / period) as i32 - range as i32 / 2
}
