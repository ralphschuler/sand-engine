//! Bounded lumped-element electrical transport. No circuit is connected to the
//! material world implicitly. Each node represents capacitance and charge.
use std::{collections::BTreeMap, io};

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[derive(Clone, Copy, Debug)]
pub struct ElectricalNode {
    capacitance: f64,
    charge: f64,
}
impl ElectricalNode {
    /// A finite capacitor with capacitance in farads and initial voltage in volts.
    pub fn new(capacitance: f64, voltage: f64) -> io::Result<Self> {
        if !capacitance.is_finite()
            || !(1e-6..=1e6).contains(&capacitance)
            || !voltage.is_finite()
            || !(-1e6..=1e6).contains(&voltage)
        {
            return Err(invalid("capacitance or voltage is outside supported range"));
        }
        Ok(Self {
            capacitance,
            charge: capacitance * voltage,
        })
    }
}

/// Dissipation assigned to a connection for one tick, in joules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectricalHeat {
    pub a: usize,
    pub b: usize,
    pub joules: f64,
}

/// Passive resistive connections between capacitors. Each step reads a voltage
/// snapshot, transfers charge simultaneously and records dissipated joules.
#[derive(Clone)]
pub struct ElectricalNetwork {
    dt: f64,
    nodes: Vec<ElectricalNode>,
    edges: BTreeMap<(usize, usize), (f64, f64)>,
    heat: f64,
}
impl ElectricalNetwork {
    pub fn new(dt: f64) -> io::Result<Self> {
        if !dt.is_finite() || !(1e-6..=1.0).contains(&dt) {
            return Err(invalid("invalid tick duration"));
        }
        Ok(Self {
            dt,
            nodes: Vec::new(),
            edges: BTreeMap::new(),
            heat: 0.0,
        })
    }
    pub fn add_node(&mut self, node: ElectricalNode) -> io::Result<usize> {
        if self.nodes.len() >= 65536 {
            return Err(invalid("node limit reached"));
        }
        let id = self.nodes.len();
        self.nodes.push(node);
        Ok(id)
    }
    pub fn connect(&mut self, a: usize, b: usize, resistance: f64) -> io::Result<()> {
        self.connect_breakdown(a, b, resistance, 0.0)
    }
    /// A gap conducts for this tick when the absolute voltage difference
    /// reaches its breakdown voltage. Plasma lifetime is not modeled here.
    pub fn connect_breakdown(
        &mut self,
        a: usize,
        b: usize,
        resistance: f64,
        breakdown_v: f64,
    ) -> io::Result<()> {
        let key = (a.min(b), a.max(b));
        if a == b
            || b >= self.nodes.len()
            || a >= self.nodes.len()
            || !resistance.is_finite()
            || !(1e-6..=1e12).contains(&resistance)
            || !breakdown_v.is_finite()
            || !(0.0..=2e6).contains(&breakdown_v)
            || self.edges.contains_key(&key)
            || self.edges.len() >= 262144
        {
            return Err(invalid("invalid or duplicate connection"));
        }
        self.edges.insert(key, (resistance, breakdown_v));
        Ok(())
    }
    pub fn disconnect(&mut self, a: usize, b: usize) -> bool {
        self.edges.remove(&(a.min(b), a.max(b))).is_some()
    }
    pub fn voltage(&self, id: usize) -> Option<f64> {
        self.nodes.get(id).map(|n| n.charge / n.capacitance)
    }
    pub fn charge_c(&self, id: usize) -> Option<f64> {
        self.nodes.get(id).map(|n| n.charge)
    }
    pub fn stored_energy_j(&self) -> f64 {
        self.nodes
            .iter()
            .map(|n| n.charge * n.charge / (2.0 * n.capacitance))
            .sum()
    }
    pub fn heat_j(&self) -> f64 {
        self.heat
    }
    /// Compute one step and deposit each connection's heat equally into its
    /// endpoint cells. Electrical state and all deposits commit together.
    /// Node positions are provided explicitly and may share a material cell.
    pub fn step_into_material(
        &mut self,
        world: &mut crate::MaterialWorld,
        positions: &[(usize, usize)],
    ) -> io::Result<()> {
        if positions.len() != self.nodes.len() {
            return Err(invalid("one position per electrical node is required"));
        }
        let mut candidate = self.clone();
        let heat = candidate.step_with_heat();
        let mut deposits = Vec::with_capacity(heat.len() * 2);
        for item in heat {
            let (ax, ay) = positions[item.a];
            let (bx, by) = positions[item.b];
            deposits.push((ax, ay, item.joules * 0.5));
            deposits.push((bx, by, item.joules * 0.5));
        }
        world.add_thermal_energy_batch(&deposits)?;
        *self = candidate;
        Ok(())
    }

    pub fn step(&mut self) {
        self.step_with_heat();
    }
    /// Returns per-connection heat apportioned by pre-step I²R. Allocation is
    /// conservative across the tick, but is a discrete network approximation.
    pub fn step_with_heat(&mut self) -> Vec<ElectricalHeat> {
        let mut conductance = vec![0.0; self.nodes.len()];
        for (&(a, b), &(r, threshold)) in &self.edges {
            if (self.voltage(a).unwrap() - self.voltage(b).unwrap()).abs() < threshold {
                continue;
            }
            conductance[a] += 1.0 / r;
            conductance[b] += 1.0 / r;
        }
        // Each endpoint limits its incident transfers to half its charge
        // capacity per tick. Unconnected circuits do not affect one another.
        let scales: Vec<f64> = self
            .nodes
            .iter()
            .zip(&conductance)
            .map(|(n, g)| {
                if *g > 0.0 {
                    1.0_f64.min(n.capacitance / (2.0 * self.dt * g))
                } else {
                    1.0
                }
            })
            .collect();
        let before = self.stored_energy_j();
        let mut delta = vec![0.0; self.nodes.len()];
        let mut weights = Vec::new();
        for (&(a, b), &(r, threshold)) in &self.edges {
            if (self.voltage(a).unwrap() - self.voltage(b).unwrap()).abs() < threshold {
                continue;
            }
            let q = (self.voltage(a).unwrap() - self.voltage(b).unwrap()) / r
                * self.dt
                * scales[a].min(scales[b]);
            let weight = q * (self.voltage(a).unwrap() - self.voltage(b).unwrap());
            if weight > 0.0 {
                weights.push((a, b, weight));
            }
            delta[a] -= q;
            delta[b] += q;
        }
        for (n, d) in self.nodes.iter_mut().zip(delta) {
            n.charge += d;
        }
        let dissipated = (before - self.stored_energy_j()).max(0.0);
        self.heat += dissipated;
        let total: f64 = weights.iter().map(|(_, _, weight)| weight).sum();
        if total == 0.0 {
            return Vec::new();
        }
        weights
            .into_iter()
            .map(|(a, b, weight)| ElectricalHeat {
                a,
                b,
                joules: dissipated * (weight / total),
            })
            .collect()
    }
}
