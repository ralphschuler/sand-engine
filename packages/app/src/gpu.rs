#[cfg(target_os = "macos")]
mod backend {
    use std::ffi::{c_char, c_void, CString};
    unsafe extern "C" {
        fn light_create(src: *const c_char, bytes: u32) -> *mut c_void;
        fn light_run(p: *mut c_void, pixels: *mut u32, w: u32, h: u32, tick: u32) -> f64;
        fn light_free(p: *mut c_void);
    }
    pub struct Device(*mut c_void);
    impl Device {
        pub fn new(w: usize, h: usize) -> Option<Self> {
            let src = CString::new(include_str!("light.metal")).ok()?;
            let p = unsafe { light_create(src.as_ptr(), (w * h * 4) as u32) };
            if p.is_null() {
                None
            } else {
                Some(Self(p))
            }
        }
        pub fn run(&self, p: &mut [u32], w: usize, h: usize, tick: u64) -> f64 {
            assert_eq!(p.len(), w * h);
            unsafe {
                light_run(
                    self.0,
                    p.as_mut_ptr(),
                    w as u32,
                    h as u32,
                    (tick % 60000) as u32,
                )
            }
        }
    }
    impl Drop for Device {
        fn drop(&mut self) {
            unsafe { light_free(self.0) }
        }
    }
}
#[cfg(target_os = "linux")]
#[path = "gles.rs"]
mod backend;
// Windows uses the existing CPU frame renderer and softbuffer presentation.
#[cfg(target_os = "windows")]
mod backend {
    pub enum Device {}

    impl Device {
        pub fn new(_w: usize, _h: usize) -> Option<Self> {
            None
        }

        pub fn run(&self, _pixels: &mut [u32], _w: usize, _h: usize, _tick: u64) -> f64 {
            match *self {}
        }
    }
}

pub use backend::Device;
#[derive(Default)]
pub struct Stats {
    pub scaled: bool,
    pub mask: Vec<u32>,
    pub cpu: Vec<f64>,
    pub gpu: Vec<f64>,
    pub render: Vec<f64>,
    pub tick: Vec<f64>,
    pub awake: Vec<f64>,
    pub dirty: Vec<f64>,
    pub off: Vec<f64>,
    pub handoff: Vec<f64>,
}
fn p95(a: &mut [f64]) -> f64 {
    if a.is_empty() {
        return f64::NAN;
    }
    a.sort_by(f64::total_cmp);
    a[(a.len() * 95).div_ceil(100) - 1]
}
impl Stats {
    pub fn report(&mut self, total: usize) {
        eprintln!("P95 ms step={:.3} CPU frame={:.3} GPU device={:.3} shader roundtrip={:.3} present={:.3} | tiles total={} awake={} dirty={} offscreen={} samples={}",p95(&mut self.tick),p95(&mut self.cpu),p95(&mut self.gpu),p95(&mut self.render),p95(&mut self.handoff),total,p95(&mut self.awake),p95(&mut self.dirty),p95(&mut self.off),self.cpu.len())
    }
    pub fn sample(&mut self, b: &crate::sand::Basin, elapsed: std::time::Duration) {
        if self.tick.len() < 8192 {
            self.tick.push(elapsed.as_secs_f64() * 1000.);
            self.awake.push(b.chunks.active as f64);
            self.dirty.push(b.chunks.changed as f64);
            self.off.push(b.chunks.skipped as f64)
        }
    }
}
pub fn frame(
    b: &crate::sand::Basin,
    ui: &crate::tools::Controls,
    l: crate::Layout,
    time: usize,
    mode: usize,
    device: &mut Option<Device>,
    stats: &mut Stats,
) -> Vec<u32> {
    use std::time::Instant;
    let start = Instant::now();
    let mut pixels = crate::dunes::native(b, b.time.minute(time), mode);
    let pre = start.elapsed();
    let gpu = Instant::now();
    let ms = device
        .as_ref()
        .map(|d| d.run(&mut pixels, b.view + 2, b.h, b.tick));
    if ms.is_some_and(|x| x < 0.) {
        eprintln!("Shader failed. Switching to CPU");
        *device = None
    }
    let rt = gpu.elapsed();
    let post = Instant::now();
    for p in &mut pixels {
        *p &= 0xffffff
    }
    if stats.scaled {
        stats.mask.resize(l.width * l.height, u32::MAX);
        stats.mask.fill(u32::MAX);
        ui.overlay(l, &mut stats.mask, time, mode);
        ui.show.render(&mut pixels, b.view + 2, b.tick);
    } else {
        for y in 0..b.h {
            let row = y * (b.view + 2) + 1;
            pixels.copy_within(row..row + b.view, y * b.view)
        }
        pixels.truncate(b.view * b.h);
        ui.show.render(&mut pixels, b.view, b.tick);
        ui.native_overlay(l, &mut pixels, time, mode);
    }
    if stats.cpu.len() < 4096 {
        stats.cpu.push((pre + post.elapsed()).as_secs_f64() * 1000.);
        if let Some(x) = ms {
            if x > 0. {
                stats.gpu.push(x)
            }
            stats.render.push(rt.as_secs_f64() * 1000.)
        }
    }
    pixels
}
