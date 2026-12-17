//! Material data and stable serialized cell representations.
use serde::Deserialize;
use std::io;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    Grain,
    Liquid,
    Solid,
    Gas,
}
#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub id: u8,
    pub name: String,
    pub motion: Motion,
    pub density: u8,
    pub palette: Vec<u32>,
    #[serde(default)]
    pub heat: u8,
    #[serde(default)]
    pub fuel: u8,
    pub expires: Option<u8>,
    pub emits: Option<u8>,
}
#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub input: u8,
    pub contact: Option<u8>,
    #[serde(default)]
    pub contact_ticks: Option<u16>,
    #[serde(default)]
    pub dry_loss: u8,
    pub threshold: Option<u8>,
    pub output: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Cell {
    Air,
    Rock,
    Sand(u8),
    Body(u8),
    Gas(u8),
    Water,
    Seed,
}
use Cell::*;
impl Cell {
    pub fn solid(self) -> bool {
        matches!(self, Rock | Sand(_) | Body(_))
    }
}
pub fn valid_name(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_uppercase())
}
pub fn element(material: &Material) -> Cell {
    match material.motion {
        Motion::Grain => Sand(material.id),
        Motion::Gas => Gas(material.id),
        Motion::Solid => Body(material.id),
        Motion::Liquid => Water,
    }
}

pub fn material(cell: Cell, water: u8) -> Option<u8> {
    match cell {
        Sand(id) | Body(id) | Gas(id) => Some(id),
        Water => Some(water),
        _ => None,
    }
}

pub fn validate_catalog(m: &[Material], reactions: &[Rule], water: u8) -> io::Result<()> {
    let bad = || {
        io::Error::other(
            "invalid material catalog: check IDs, ratios, references and reaction limits",
        )
    };
    let has = |id: u8| (id as usize) < m.len();
    if !(2..=32).contains(&m.len())
        || !has(water)
        || m[water as usize].motion != Motion::Liquid
        || m[0].motion != Motion::Grain
        || reactions.len() > 64
    {
        return Err(bad());
    }
    for (i, a) in m.iter().enumerate() {
        if i != a.id as usize
            || !valid_name(&a.name)
            || m[..i].iter().any(|b| b.name == a.name)
            || a.density == 0
            || !(1..=16).contains(&a.palette.len())
            || a.palette.iter().any(|&v| v > 0xffffff)
            || a.expires
                .is_some_and(|id| !has(id) || id == water || a.fuel == 0)
            || a.emits
                .is_some_and(|id| !has(id) || m[id as usize].motion != Motion::Gas || a.fuel == 0)
            || a.motion == Motion::Gas && a.fuel == 0
            || a.motion == Motion::Liquid && a.id != water
        {
            return Err(bad());
        }
    }
    for r in reactions {
        if r.dry_loss > 0 && r.contact_ticks.is_none()
            || r.contact_ticks.is_some_and(|t| {
                !(2..=3000).contains(&t)
                    || r.contact.is_none()
                    || reactions
                        .iter()
                        .filter(|v| v.input == r.input && v.contact_ticks.is_some())
                        .count()
                        != 1
            })
            || !has(r.input)
            || !has(r.output)
            || r.input == water
            || r.output == water
            || r.contact.is_some_and(|v| !has(v))
            || r.contact.is_some() == r.threshold.is_some()
            || r.threshold == Some(0)
            || r.input == r.output
        {
            return Err(bad());
        }
    }
    Ok(())
}
