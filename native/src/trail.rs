// Branch graph in world coordinates. Two directed choices per fork.
// The high trail is an agent surface, not another cellular simulation.
use crate::{
    chunks,
    sand::{Animal, Basin},
};
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trail {
    pub height: usize,
    pub period: u64,
    pub forage: u8,
}
impl Trail {
    pub fn valid(self) -> bool {
        (86..=118).contains(&self.height)
            && (600..=850).contains(&self.period)
            && (20..=90).contains(&self.forage)
    }
    pub fn lift(self, seed: u32, g: u64) -> usize {
        let (center, spacing) = anchor(seed ^ 33, g, self.period);
        let dist = g.abs_diff(center) as usize;
        let length = (spacing / 2) as usize - 28;
        if dist >= length {
            return 0;
        }
        let height = self.height - (chunks::hash(seed ^ 33, center) % 14) as usize;
        // Rounded triangular ramp. Each component changes at most one cell per column.
        let n = (length - dist).min(height * 2);
        1 + (height - 1) * n * n * (6 * height - 2 * n) / (8 * height * height * height)
    }
}
pub fn anchor(seed: u32, g: u64, spacing: u64) -> (u64, u64) {
    let point = |i: u64| i * spacing + spacing / 3 + (chunks::hash(seed, i) as u64 % (spacing / 3));
    let band = g / spacing;
    let k = (band.saturating_sub(1)..=band + 1)
        .min_by_key(|&i| point(i).abs_diff(g))
        .unwrap();
    let mid = point(k);
    let gap = (point(k + 1) - mid).min(if k > 0 { mid - point(k - 1) } else { mid * 2 });
    (mid, gap)
}
impl Basin {
    pub fn trail(&self, x: usize) -> (usize, usize) {
        let d = self
            .pack
            .trail
            .unwrap()
            .lift(self.seed, self.origin + x as u64);
        let y = self.pack.ground(&self.sites[x], self.h);
        let d = d.min(y.saturating_sub(20));
        (y - d, d)
    }
    pub fn crossing_fixture(&mut self) {
        let t = self.pack.trail.unwrap();
        self.animals.clear();
        let x = (self.camera + 40..self.camera + self.view - 30)
            .find(|&x| t.lift(self.seed, x as u64) == 0 && t.lift(self.seed, x as u64 + 1) > 0)
            .unwrap()
            .saturating_sub(15);
        self.spawn(x, false);
        self.animals[0].food = 74;
    }
    pub(crate) fn follow(&self, a: &mut Animal, nx: usize) -> Option<usize> {
        let t = self.pack.trail?;
        let (y, d) = self.trail(nx);
        let entrance = d > 0 && t.lift(self.seed, self.origin + a.x as u64) == 0;
        if !a.rear
            && !(entrance
                && !a.fox
                && a.thirst < self.pack.guilds.grazer_thirst
                && a.food < 92
                && a.y.abs_diff(y) <= 2)
        {
            return None;
        }
        if d == 0 {
            if self.floor[nx].abs_diff(a.y) > 2 || self.depth[nx] > 1 {
                return Some(usize::MAX);
            }
            a.rear = false;
            return Some(self.floor[nx]);
        }
        a.rear = true;
        Some(y)
    }
}
#[test]
fn connected_routes() {
    let t: Trail = serde_json::from_slice(include_bytes!("../testdata/optional/trail.json")).unwrap();
    let p = crate::content::Pack::embedded();
    for seed in 0..40 {
        let mut last = None;
        for g in 0..t.period * 12 {
            let y = p.ground(&p.site(seed, g), 400) - t.lift(seed, g);
            if let Some(a) = last {
                assert!(y.abs_diff(a) <= 2, "seed {seed} x {g}")
            }
            last = Some(y);
        }
    }
}
#[test]
fn actual_return() {
    let mut p = crate::content::Pack::embedded();
    p.trail = Some(serde_json::from_slice(include_bytes!("../testdata/optional/trail.json")).unwrap());
    let mut b = Basin::native(crate::Layout::WIDE, 42, p);
    b.crossing_fixture();
    let mut seen = false;
    let mut back = false;
    for _ in 0..1950 {
        let old = &b.animals[0];
        let (x, y) = (old.x, old.y);
        b.step(0);
        let a = &b.animals[0];
        assert!(a.x.abs_diff(x) <= 3 && a.y.abs_diff(y) <= 6);
        seen |= a.rear;
        back |= seen && !a.rear;
    }
    assert!(back && b.grazed > 0)
}
