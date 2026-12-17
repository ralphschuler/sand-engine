// Fixed 20 ms samples. The system clock is an independent input to the HUD.
use crate::{packages::Seasons, sand::Basin};
use serde::{Deserialize, Serialize};
use std::io;
const DAY: u64 = 86_400_000;
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Time {
    pub millis: u64,
    pub rate: u16,
}
impl Time {
    pub fn valid(self) -> bool {
        self.millis < 365 * DAY && matches!(self.rate, 0 | 1 | 60 | 720 | 4320)
    }
    pub fn minute(self, local: usize) -> usize {
        if self.rate == 0 {
            local
        } else {
            (self.millis % DAY / 60000) as usize
        }
    }
    pub fn day(self, local: u16) -> u16 {
        if self.rate == 0 {
            local
        } else {
            1 + (self.millis / DAY) as u16
        }
    }
    pub fn jump(&mut self, minutes: u64) {
        if self.rate == 0 {
            self.rate = 60
        }
        self.millis = (self.millis + minutes * 60_000) % (DAY * 365)
    }
    pub fn advance(&mut self) {
        self.millis = (self.millis + 20 * self.rate as u64) % (DAY * 365)
    }
}
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Event {
    tick: u64,
    mode: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    version: u8,
    day: u16,
    minute: u16,
    rate: u16,
    period: u64,
    weather: Vec<Event>,
}
impl Session {
    pub fn load(root: Option<&crate::package_source::Home>) -> io::Result<Self> {
        if let Some(bytes) = root
            .map(|h| h.optional("core", "session.json"))
            .transpose()?
            .flatten()
        {
            Self::parse(&bytes)
        } else {
            Ok(Self::default())
        }
    }
    fn parse(bytes: &[u8]) -> io::Result<Self> {
        let s: Self = serde_json::from_slice(bytes)
            .map_err(|e| io::Error::other(format!("core/session.json – {e}")))?;
        if s.version != 1 || !(1..=365).contains(&s.day) || s.minute >= 1440 || !s.time().valid() {
            return Err(io::Error::other(
                "core/session.json – version 1, day 1–365, minute 0–1439, rate 0/1/60/720/4320",
            ));
        }
        if !(1..=4_320_000).contains(&s.period)
            || s.weather.len() > 128
            || s.weather.first().is_some_and(|e| e.tick != 0)
            || s.weather.iter().any(|e| e.tick >= s.period || e.mode > 5)
            || s.weather.windows(2).any(|p| p[1].tick <= p[0].tick)
        {
            return Err(io::Error::other("core/session.json – up to 128 weather entries, ordered from tick 0 to period minus one, mode 0–5, period 1–4320000"));
        }
        Ok(s)
    }
    pub fn time(&self) -> Time {
        Time {
            millis: (self.day.saturating_sub(1) as u64 * DAY) + self.minute as u64 * 60000,
            rate: self.rate,
        }
    }
    pub fn mode(&self, tick: u64) -> Option<usize> {
        let t = tick % self.period;
        let i = self.weather.partition_point(|e| e.tick <= t);
        i.checked_sub(1).map(|j| self.weather[j].mode as usize)
    }
}
impl Default for Session {
    fn default() -> Self {
        Self {
            version: 1,
            day: 172,
            minute: 600,
            rate: 0,
            period: 3000,
            weather: vec![],
        }
    }
}
pub fn illuminate(b: &mut Basin, minute: usize, day: u16, year: Option<Seasons>) {
    b.season = year.map_or(0, |s| s.effect(b.time.day(day)));
    b.sun = (((720 - b.time.minute(minute).abs_diff(720)).saturating_sub(300) * 2).min(255) as u8)
        .saturating_add_signed(b.season * 2);
}
#[test]
fn rollover() {
    let mut t = Time {
        rate: 4320,
        millis: 365 * DAY - 60000,
    };
    t.advance();
    assert_eq!((t.minute(901), t.day(44)), (0, 1));
    t.rate = 0;
    assert_eq!((t.minute(901), t.day(44)), (901, 44));
    assert!(Session::parse(
        br#"{"version":1,"day":3,"minute":0,"rate":60,"period":3,"weather":[{"tick":1,"mode":1}]}"#
    )
    .is_err())
}
#[test]
fn whole_trace() {
    let host =
        crate::packages::Host::home(std::path::Path::new("testdata/reference-home")).unwrap();
    let p = Session::parse(include_bytes!("../testdata/examples/replay.json")).unwrap();
    let run = |outside| {
        let mut b = Basin::native(crate::Layout::WIDE, 42, host.world.clone());
        b.time = p.time();
        let mut sun = [false; 2];
        let mut rain = false;
        for _ in 0..1100 {
            illuminate(&mut b, outside, 25, host.seasons);
            sun[usize::from(b.sun > 120)] = true;
            let m = p.mode(b.tick).unwrap();
            rain |= m == 1;
            b.step(m)
        }
        assert!(rain && sun == [true, true]);
        b
    };
    let a = run(0);
    let b = run(1200);
    assert!(a == b);
    assert_eq!(p.mode(1000), p.mode(0))
}
