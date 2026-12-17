//! Cellular motion rules shared by all material packages.
use crate::Behavior;
use serde::Deserialize;

#[derive(Clone, Copy)]
pub(crate) struct Particle {
    pub(crate) behavior: Behavior,
    pub(crate) density: f64,
    pub(crate) friction: f64,
}

pub(crate) fn direction(particle: Particle, ambient_density: f64) -> isize {
    match particle.behavior {
        Behavior::Solid => 0,
        Behavior::Powder | Behavior::Liquid => 1,
        Behavior::Gas if particle.density < ambient_density => -1,
        Behavior::Gas if particle.density > ambient_density => 1,
        Behavior::Gas => 0,
    }
}

pub(crate) fn displaces(from: Particle, to: Particle, vertical: isize) -> bool {
    if !matches!(to.behavior, Behavior::Liquid | Behavior::Gas) {
        return false;
    }
    match vertical {
        1 => from.density > to.density,
        -1 => from.density < to.density,
        _ => false,
    }
}

/// A dimensionless per-tick lateral slip budget. Vertical fall is unaffected
/// by friction; a blocked surface combines the two material coefficients.
pub(crate) fn slip_rate(particle: Particle, support: Option<Particle>) -> f64 {
    let friction = support.map_or(particle.friction, |other| {
        (particle.friction + other.friction) / 2.0
    });
    1.0 - friction
}


/// Optional velocity model. The absence of this section in JSON preserves
/// the original one-cell-per-tick cellular rules.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MotionSettings {
    gravity_m_per_s2: f64,
    drag_per_second: f64,
    max_cells_per_tick: u8,
}

impl MotionSettings {
    pub(crate) fn valid(self) -> bool {
        (0.0..=50.0).contains(&self.gravity_m_per_s2)
            && (0.0..=50.0).contains(&self.drag_per_second)
            && (1..=4).contains(&self.max_cells_per_tick)
    }
}

#[derive(Default)]
pub(crate) struct Kinematics {
    /// Positive y is downward. The integrator never receives negative mass.
    pub(crate) velocity_y_m_per_s: f64,
    carry_cells: f64,
}

impl Kinematics {
    /// Integrate over a fixed tick, then quantize to signed cell steps.
    /// This is a cellular approximation, not a pressure/fluid solver.
    pub(crate) fn advance(
        &mut self,
        p: Particle,
        ambient_density: f64,
        dt: f64,
        cell_edge_m: f64,
        settings: MotionSettings,
    ) -> isize {
        if p.behavior == Behavior::Solid {
            *self = Self::default();
            return 0;
        }
        let gravity = settings.gravity_m_per_s2;
        let accel = match p.behavior {
            Behavior::Gas => gravity * (1.0 - ambient_density / p.density),
            _ => gravity,
        };
        let maximum = f64::from(settings.max_cells_per_tick);
        let limit_m_per_s = maximum * cell_edge_m / dt;
        self.velocity_y_m_per_s = ((self.velocity_y_m_per_s + accel * dt)
            / (1.0 + settings.drag_per_second * dt))
            .clamp(-limit_m_per_s, limit_m_per_s);
        let travelled = self.carry_cells + self.velocity_y_m_per_s * dt / cell_edge_m;
        let steps = travelled.trunc().clamp(-maximum, maximum);
        self.carry_cells = travelled - steps;
        steps as isize
    }
}
