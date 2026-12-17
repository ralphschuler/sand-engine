#[derive(Clone, Copy)]
pub struct Layout {
    pub width: usize,
    pub height: usize,
}
impl Layout {
    pub const WIDE: Self = Self {
        width: 320,
        height: 100,
    };
    pub const TALL: Self = Self {
        width: 100,
        height: 320,
    };
    pub fn panel(self) -> (usize, usize) {
        (self.width * 4, self.height * 4)
    }
    pub fn bounds(self, w: usize, h: usize) -> (usize, usize, usize, usize) {
        let a = w.min(h * self.width / self.height);
        let b = h.min(w * self.height / self.width);
        ((w - a) / 2, (h - b) / 2, a, b)
    }
    pub fn map(self, w: usize, h: usize, x: f64, y: f64) -> Option<(usize, usize)> {
        let (left, top, a, b) = self.bounds(w, h);
        if !(left as f64..(left + a) as f64).contains(&x)
            || !(top as f64..(top + b) as f64).contains(&y)
        {
            return None;
        }
        Some((
            (x as usize - left) * self.width / a,
            (y as usize - top) * self.height / b,
        ))
    }
    pub fn scale(self, src: &[u32], dst: &mut [u32], w: usize, h: usize) {
        let (left, top, a, b) = self.bounds(w, h);
        if a == 0 || b == 0 {
            dst.fill(0);
            return;
        }
        // Write the letterbox only. Avoid clearing the 3440-wide image twice.
        dst[..top * w].fill(0);
        dst[(top + b) * w..].fill(0);
        let source_x: Vec<_> = (0..a).map(|x| x * self.width / a).collect();
        for y in 0..b {
            let offset = (top + y) * w + left;
            dst[offset - left..offset].fill(0);
            dst[offset + a..offset - left + w].fill(0);
            if y > 0 && y * self.height / b == (y - 1) * self.height / b {
                dst.copy_within(offset - w..offset - w + a, offset);
                continue;
            }
            let row = y * self.height / b * self.width;
            let line = &src[row..row + self.width];
            for (target, &u) in dst[offset..offset + a].iter_mut().zip(&source_x) {
                *target = line[u]
            }
        }
    }
}
#[test]
fn matching_input_and_pixels() {
    for l in [Layout::WIDE, Layout::TALL] {
        for (w, h) in [l.panel(), (1366, 768), (800, 600), (1, 1)] {
            let mut dst = vec![0; w * h];
            let src: Vec<u32> = (1..=32000).collect();
            l.scale(&src, &mut dst, w, h);
            for (i, p) in dst.iter().enumerate().step_by(97) {
                assert_eq!(
                    *p,
                    l.map(w, h, (i % w) as f64, (i / w) as f64)
                        .map_or(0, |(x, y)| src[x + y * l.width])
                )
            }
            assert_eq!(l.map(w, h, w as f64, 0.), None);
            assert_eq!(l.map(w, h, -0.1, 0.), None);
        }
    }
    assert_eq!(Layout::WIDE.map(1280, 400, 1279.9, 399.9), Some((319, 99)));
    assert_eq!(Layout::WIDE.map(1920, 1080, 960., 100.), None)
}
#[test]
fn landscape_exact_panel() {
    let w = crate::World::new();
    let mut panel = vec![0; 1280 * 400];
    for mode in 0..6 {
        let scene = crate::art::draw(Layout::WIDE, &w, 720, 0, mode);
        Layout::WIDE.scale(&scene, &mut panel, 1280, 400);
        for (y, row) in panel.as_chunks::<1280>().0.iter().enumerate() {
            for (x, p) in row.iter().enumerate() {
                assert_eq!(*p, scene[y / 4 * 320 + x / 4])
            }
        }
        assert_eq!(panel[11 * 4 * 1280 + 16 * 4], 0xfff5dc);
        assert_ne!(panel[0], panel[399 * 1280]);
    }
}

impl Layout {
    // Rasterise the infinite source lattice on the output pixel grid. The
    // integer shift is rounded once in absolute coordinates, never per tile.
    fn columns(self, b: &crate::sand::Basin, span: usize) -> Vec<usize> {
        let w = self.width as u64;
        let span = span as u64;
        let rem = ((b.origin + b.camera as u64) % w) * span % w;
        let delta = (rem * 1_000_000_000 + b.phase * span) / (w * 1_000_000_000);
        let offset = if span >= w {
            span + delta * w - rem
        } else {
            span
        };
        (0..span)
            .map(|x| ((x * w + offset) / span) as usize)
            .collect()
    }
    pub fn project(
        self,
        world: &crate::sand::Basin,
        mask: &[u32],
        src: &[u32],
        dst: &mut [u32],
        w: usize,
        h: usize,
    ) {
        let (left, top, a, b) = self.bounds(w, h);
        if a == 0 || b == 0 {
            dst.fill(0);
            return;
        }
        let columns = self.columns(world, a);
        dst[..top * w].fill(0);
        dst[(top + b) * w..].fill(0);
        let icons: Vec<_> = (0..a).map(|x| x * self.width / a / 4).collect();
        for y in 0..b {
            let out = (top + y) * w + left;
            dst[out - left..out].fill(0);
            dst[out + a..out - left + w].fill(0);
            let row = y * self.height / b;
            if y > 0 && row == (y - 1) * self.height / b {
                dst.copy_within(out - w..out - w + a, out);
                continue;
            }
            let stride = self.width + 2;
            let line = &src[row * stride..(row + 1) * stride];
            let m = self.width / 4;
            let ui = &mask[(row / 4) * m..(row / 4 + 1) * m];
            let output = &mut dst[out..out + a];
            if ui.iter().all(|&p| p == u32::MAX) {
                for (p, &x) in output.iter_mut().zip(&columns) {
                    *p = line[x]
                }
            } else {
                for ((p, &x), &i) in output.iter_mut().zip(&columns).zip(&icons) {
                    *p = if ui[i] == u32::MAX { line[x] } else { ui[i] }
                }
            }
        }
    }
}
#[test]
fn integer_motion() {
    let mut b = crate::sand::Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    let l = Layout {
        width: 1280,
        height: 400,
    };
    for span in [1280, 1920, 3440, 3840] {
        let mut prev = Vec::<u64>::new();
        for n in 0..2700 {
            b.origin = (n / 640) * 64;
            b.camera = 192 + (n as usize / 10) % 64;
            b.phase = n % 10 * 100_000_000;
            let c: Vec<_> = l
                .columns(&b, span)
                .iter()
                .map(|&u| b.origin + (b.camera + u) as u64)
                .collect();
            if !prev.is_empty() {
                assert!(prev == c || prev[1..] == c[..span - 1])
            }
            prev = c
        }
    }
}
