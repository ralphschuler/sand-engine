//! Cellular motion rules shared by all material packages.
use crate::Behavior;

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
