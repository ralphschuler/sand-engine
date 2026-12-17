//! Local civil time and rendering of explicitly configured annual pixel events.
use serde::Deserialize;
use std::io;

#[derive(Clone, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Festival {
    month: u8,
    day: u8,
    minute: usize,
    bursts: u32,
    rays: u32,
    spacing: u32,
    colors: Vec<u32>,
}
impl Festival {
    pub(crate) fn parse(bytes: &[u8]) -> io::Result<Self> {
        let f: Self = serde_json::from_slice(bytes)?;
        if !(1..=12).contains(&f.month)
            || f.day == 0
            || f.day > [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][f.month as usize - 1]
            || f.minute >= 1440
            || !(1..=32).contains(&f.bursts)
            || !(4..=96).contains(&f.rays)
            || !(8..=100).contains(&f.spacing)
            || !(1..=8).contains(&f.colors.len())
            || f.colors.iter().any(|c| *c > 0xffffff)
        {
            return Err(io::Error::other("invalid annual pixel event"));
        }
        Ok(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Civil {
    year: i32,
    month: u8,
    day: u8,
    pub minute: usize,
}
impl Civil {
    pub fn ordinal(self) -> u16 {
        let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
        [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][self.month as usize - 1]
            + self.day as u16
            + u16::from(leap && self.month > 2)
    }
}
pub fn system() -> Civil {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut d = std::mem::zeroed();
        #[cfg(unix)]
        let ok = !libc::localtime_r(&t, &mut d).is_null();
        #[cfg(windows)]
        let ok = libc::localtime_s(&mut d, &t) == 0;
        if !ok {
            return preview(0);
        }
        Civil {
            year: 1900 + d.tm_year,
            month: (1 + d.tm_mon) as u8,
            day: d.tm_mday as u8,
            minute: (d.tm_hour * 60 + d.tm_min) as usize,
        }
    }
}
pub fn preview(t: u64) -> Civil {
    if t < 100 {
        Civil {
            year: 2026,
            month: 12,
            day: 31,
            minute: 1439,
        }
    } else {
        Civil {
            year: 2027,
            month: 1,
            day: 1,
            minute: 0,
        }
    }
}
#[derive(Default)]
pub struct Show {
    pub preset: Option<Festival>,
    pub enabled: bool,
    year: Option<i32>,
    start: Option<u64>,
}
impl Show {
    pub fn update(&mut self, t: u64, clock: impl FnOnce() -> Civil) {
        if !self.enabled {
            self.start = None;
            return;
        }
        if let Some(f) = &self.preset {
            let d = clock();
            if (d.month, d.day, d.minute) == (f.month, f.day, f.minute)
                && self.year.is_none_or(|y| y < d.year)
            {
                self.year = Some(d.year);
                self.start = Some(t);
                eprintln!("Annual pixel event {}", d.year)
            }
        }
    }
    pub fn render(&self, img: &mut [u32], w: usize, t: u64) {
        let (Some(s), Some(f)) = (self.start, &self.preset) else {
            return;
        };
        if !self.enabled {
            return;
        }
        let h = img.len() / w;
        for i in 0..f.bursts {
            let Some(age) = t
                .checked_sub(s + (i * f.spacing) as u64)
                .filter(|v| *v < 94)
            else {
                continue;
            };
            let key = crate::chunks::hash(513, i as u64);
            let x = w / 8 + key as usize % (w * 3 / 4);
            let y = h / 7 + (key >> 12) as usize % (h / 5);
            let c = f.colors[i as usize % f.colors.len()];
            for r in 0..f.rays {
                let angle = r as f32 * std::f32::consts::TAU / f.rays as f32;
                for tail in 0..6 {
                    let a = age.saturating_sub(tail) as f32;
                    let radius = a * (1.9 - a * 0.011) * (0.65 + 0.14 * (r % 4) as f32);
                    let u = x as i32 + (radius * angle.cos()) as i32;
                    let v = y as i32 + (radius * angle.sin() + 0.006 * a * a) as i32;
                    if u >= 0 && v >= 0 && (u as usize) < w && (v as usize) < h {
                        for i in 0..2 {
                            for j in 0..2 {
                                if u as usize + i < w && v as usize + j < h {
                                    let p = &mut img[(v as usize + j) * w + u as usize + i];
                                    *p = crate::dunes::mix(
                                        *p,
                                        c,
                                        ((94 - age) * 256 / 94 * 3 / (tail + 3)) as u32,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_midnight() {
        let mut s = Show {
            preset: Some(
                Festival::parse(include_bytes!("../testdata/packages/festival.json")).unwrap(),
            ),
            enabled: true,
            ..Default::default()
        };
        s.update(99, || preview(99));
        assert_eq!(s.start, None);
        s.update(100, || preview(100));
        s.update(101, || preview(100));
        assert_eq!(s.start, Some(100));
        s.update(102, || preview(0));
        s.update(103, || preview(100));
        assert_eq!(s.start, Some(100));
        s.update(104, || Civil {
            year: 2028,
            ..preview(100)
        });
        assert_eq!(s.start, Some(104));
        let mut a = vec![0; 1280 * 400];
        let mut b = a.clone();
        s.render(&mut a, 1280, 144);
        s.render(&mut b, 1280, 144);
        assert_eq!(a, b);
        assert!(a.iter().any(|p| *p > 0));
    }
}
