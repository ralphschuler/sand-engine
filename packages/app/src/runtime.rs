//! Shared simulation tick; frontends only supply the clock, sample and cadence.
use crate::{
    calendar::{self, Civil},
    packages::Seasons,
    sand::{self, Basin},
    timeline::{self, Session},
    tools::{self, Controls},
    Layout,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Driver {
    Fixed,
    Window,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scenario {
    World,
    Pond { rain_at: Option<u64> },
    Showcase,
    Growth,
    Contact,
    Annual,
    Exhibit,
}
#[derive(Clone, Copy)]
pub(crate) struct Weather {
    pub automatic: bool,
    pub live: bool,
    pub manual: Option<usize>,
    pub replay: Option<usize>,
    pub sample: usize,
}
impl Weather {
    fn select(self, seed: u32, tick: u64) -> (usize, u32) {
        if let Some(mode) = self.manual.or(self.replay) {
            (mode, 0)
        } else if self.automatic || !self.live {
            (sand::climate(seed, tick), 0)
        } else {
            let sample = crate::weather::resolved(self.sample, seed, tick);
            (sample & 255, sample as u32)
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub minute: usize,
    pub day: u16,
    pub year: Option<Seasons>,
    pub civil: Option<Civil>,
}
impl Clock {
    pub(crate) fn illuminate(self, basin: &mut Basin) {
        timeline::illuminate(basin, self.minute, self.day, self.year);
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Runtime<'a> {
    pub scenario: Scenario,
    pub driver: Driver,
    pub layout: Layout,
    pub session: &'a Session,
    pub automatic: bool,
}
impl Runtime<'_> {
    pub(crate) fn sync_controls(basin: &mut Basin, ui: &Controls) {
        basin.drift = ui.drift && !ui.drawing();
        basin.speed = ui.speed;
    }

    pub(crate) fn tick(
        self,
        basin: &mut Basin,
        ui: &mut Controls,
        clock: Clock,
        sample: usize,
    ) -> Result<(usize, Duration), String> {
        let tick = basin.tick;
        match (self.driver, self.scenario) {
            (_, Scenario::Annual) => {
                if self.driver == Driver::Fixed {
                    basin.sun = 0;
                }
                ui.show.update(tick, || calendar::preview(tick));
            }
            (Driver::Window, _) => {
                if let Some(civil) = clock.civil {
                    ui.show.update(tick, || civil);
                }
            }
            _ => {}
        }

        let (mode, forcing) = match self.scenario {
            Scenario::World => {
                clock.illuminate(basin);
                Weather {
                    automatic: self.automatic,
                    live: ui.live,
                    manual: ui.weather,
                    replay: self.session.mode(tick),
                    sample,
                }
                .select(basin.seed, tick)
            }
            Scenario::Pond { rain_at } => (usize::from(rain_at.is_some_and(|at| tick >= at)), 0),
            Scenario::Showcase => {
                basin.showcase();
                (
                    if (590..780).contains(&tick) {
                        1
                    } else if tick > 850 {
                        2
                    } else {
                        0
                    },
                    0,
                )
            }
            Scenario::Growth => {
                if tick == 0 {
                    for x in basin.camera..basin.camera + basin.view {
                        basin.plants[x] = basin.plants[x].min(4);
                    }
                }
                (usize::from(tick < 700), 0)
            }
            Scenario::Contact => {
                basin.contact_lab()?;
                (0, 0)
            }
            Scenario::Annual => (self.window_weather(ui, 0), 0),
            Scenario::Exhibit => {
                if self.driver == Driver::Fixed {
                    tools::trace(ui, self.layout, basin);
                }
                (self.window_weather(ui, sand::demo_weather(tick)), 0)
            }
        };
        basin.forcing = forcing;
        Self::sync_controls(basin, ui);
        let start = Instant::now();
        match self.driver {
            Driver::Fixed => basin.step(mode),
            Driver::Window => basin.physics_tick(mode),
        }
        Ok((mode, start.elapsed()))
    }

    fn window_weather(self, ui: &Controls, default: usize) -> usize {
        match self.driver {
            Driver::Fixed => default,
            Driver::Window => ui.weather.unwrap_or(default),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_priority_and_provider_bits() {
        let sample = 4 | (63 << 8) | (52 << 16);
        let input = Weather {
            automatic: false,
            live: true,
            manual: Some(5),
            replay: Some(3),
            sample,
        };
        assert_eq!(input.select(42, 0), (5, 0));
        let input = Weather {
            manual: None,
            ..input
        };
        assert_eq!(input.select(42, 0), (3, 0));
        let input = Weather {
            replay: None,
            ..input
        };
        assert_eq!(input.select(42, 0), (4, sample as u32));
        assert_eq!(
            Weather {
                live: false,
                ..input
            }
            .select(42, 0),
            (sand::climate(42, 0), 0)
        );
    }
    #[test]
    fn both_drivers_share_physics_when_camera_is_still() {
        let pack = crate::content::Pack::embedded();
        let session = Session::default();
        let play = |driver| {
            let mut basin = Basin::native(Layout::WIDE, 42, pack.clone());
            let mut controls = Controls::default();
            controls.weather = Some(2);
            let runtime = Runtime {
                scenario: Scenario::World,
                driver,
                layout: Layout::WIDE,
                session: &session,
                automatic: true,
            };
            let clock = Clock {
                minute: 700,
                day: 172,
                year: None,
                civil: None,
            };
            for _ in 0..30 {
                let mode = runtime.tick(&mut basin, &mut controls, clock, 0).unwrap().0;
                assert_eq!(mode, 2);
            }
            (
                basin.tick,
                basin.sun,
                basin.time,
                basin.cells,
                basin.forcing,
                basin.counts.drinks,
            )
        };
        assert_eq!(play(Driver::Fixed), play(Driver::Window));
    }
}
