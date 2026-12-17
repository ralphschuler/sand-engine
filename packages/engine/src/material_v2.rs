//! Strict data catalog plus deterministic stateful contact rules for v2.
use crate::{
    motion_v2::{self, Kinematics, MotionSettings, Particle},
    thermal::DENSITY_RANGE,
    ThermalCatalog, ThermalWorld,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

type Point = (usize, usize);
type FieldMap = BTreeMap<String, Value>;
type Contact = (Point, Point, usize);
type ContactScript<'a> = dyn FnMut(&str, Value) -> Option<Value> + 'a;
const MAX_SCRIPTED_CONTACTS_PER_TICK: usize = 16;
const TEMPERATURE: &str = "core:temperatureC";
const CARDINALS: [(isize, isize); 4] = [(-1, 0), (0, -1), (0, 1), (1, 0)];

fn bad(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}

fn name_ok(id: &str) -> bool {
    id.split_once(':').is_some_and(|(a, b)| {
        [a, b].into_iter().all(|s| {
            !s.is_empty()
                && s.len() <= 48
                && s.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-')
                })
        })
    })
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Behavior {
    Solid,
    Powder,
    Liquid,
    Gas,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Observers {
    moved: Option<String>,
    temperature_changed: Option<String>,
}

impl Observers {
    fn names(&self) -> impl Iterator<Item = &str> {
        self.moved.as_deref().into_iter().chain(self.temperature_changed.as_deref())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Paint {
    color: [u8; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElementV2 {
    #[serde(default)]
    observe: Observers,
    pub behavior: Behavior,
    pub appearance: Option<AppearanceV2>,
    pub physics: PhysicsV2,
    pub thermal: Value,
    #[serde(default)]
    pub optics: OpticsV2,
    #[serde(default)]
    pub fields: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpticsV2 {
    #[serde(default)]
    pub opaque: bool,
    pub emission: Option<EmissionV2>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmissionV2 {
    pub color: [u8; 3],
    pub intensity: u8,
    pub radius: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct VisualCellV2 {
    pub position: (usize, usize),
    pub color: [u8; 3],
    pub optics: OpticsV2,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppearanceV2 {
    pub color_range: [String; 2],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhysicsV2 {
    pub density_kg_per_m3: f64,
    pub friction: f64,
    pub porosity: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Field {
    Number {
        default: f64,
        min: f64,
        max: f64,
        unit: String,
    },
    Boolean {
        default: bool,
    },
}

impl Field {
    fn default_value(&self) -> Value {
        match self {
            Self::Number { default, .. } => json!(default),
            Self::Boolean { default } => json!(default),
        }
    }

    fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Number { min, max, .. } => value
                .as_f64()
                .is_some_and(|x| x.is_finite() && (*min..=*max).contains(&x)),
            Self::Boolean { .. } => value.is_boolean(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Condition {
    min: Option<f64>,
    max: Option<f64>,
    equals: Option<Value>,
}

impl Condition {
    fn matches(&self, value: &Value) -> bool {
        if let Some(exact) = &self.equals {
            return match (exact.as_f64(), value.as_f64()) {
                (Some(a), Some(b)) => a == b,
                _ => exact == value,
            };
        }
        value.as_f64().is_some_and(|x| {
            self.min.is_none_or(|min| x >= min) && self.max.is_none_or(|max| x <= max)
        })
    }

    fn valid(&self, number: bool, accepted: impl Fn(&Value) -> bool) -> bool {
        if let Some(v) = &self.equals {
            return self.min.is_none() && self.max.is_none() && accepted(v);
        }
        number
            && (self.min.is_some() || self.max.is_some())
            && self.min.zip(self.max).is_none_or(|(a, b)| a <= b)
            && self
                .min
                .into_iter()
                .chain(self.max)
                .all(|bound| accepted(&json!(bound)))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Event {
    Contact,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "camelCase")]
enum PixelEdit {
    Color,
    MassKg,
    Friction,
    Phase,
    Fields,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ContactDecision {
    outcome: Option<String>,
    color: Option<[u8; 3]>,
    mass_kg: Option<f64>,
    friction: Option<f64>,
    phase: Option<Behavior>,
    #[serde(default)]
    fields: FieldMap,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MotionPatch {
    phase: Option<Behavior>,
    density_kg_per_m3: Option<f64>,
    friction: Option<f64>,
}

impl MotionPatch {
    fn is_empty(self) -> bool {
        self.phase.is_none() && self.density_kg_per_m3.is_none() && self.friction.is_none()
    }

    fn valid(self) -> bool {
        self.density_kg_per_m3.is_none_or(|d| DENSITY_RANGE.contains(&d))
            && self.friction.is_none_or(|f| (0.0..=1.0).contains(&f))
    }
}

#[derive(Default)]
struct PixelOverrides {
    color: Option<[u8; 3]>,
    motion: MotionPatch,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rule {
    id: String,
    #[serde(rename = "on")]
    _on: Event,
    target: String,
    neighbor: String,
    #[serde(default)]
    when: BTreeMap<String, Condition>,
    after_seconds: f64,
    #[serde(default)]
    priority: i16,
    result: Option<Effect>,
    script_event: Option<String>,
    #[serde(default)]
    outcomes: BTreeMap<String, Effect>,
    #[serde(default)]
    pixel_edits: BTreeSet<PixelEdit>,
}

impl Rule {
    fn effect(&self, outcome: Option<&str>) -> Option<&Effect> {
        match outcome {
            Some(name) => self.outcomes.get(name),
            None => self.result.as_ref(),
        }
    }

    fn wins_over(&self, old: &Self) -> bool {
        self.priority > old.priority || (self.priority == old.priority && self.id < old.id)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Effect {
    replace_target_with: Option<String>,
    set_motion: Option<MotionPatch>,
    #[serde(default)]
    set_fields: FieldMap,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Package {
    version: u8,
    ambient_c: f64,
    tick_seconds: f64,
    cell_volume_m3: f64,
    #[serde(default = "air_density")]
    ambient_density_kg_per_m3: f64,
    motion: Option<MotionSettings>,
    #[serde(default)]
    fields: BTreeMap<String, Field>,
    elements: BTreeMap<String, ElementV2>,
    #[serde(default)]
    reactions: Vec<Rule>,
}

fn air_density() -> f64 {
    1.225
}

pub struct MaterialCatalogV2 {
    package: Package,
    thermal: ThermalCatalog,
}

impl MaterialCatalogV2 {
    pub fn from_json(path: &str, data: &[u8]) -> io::Result<Self> {
        (|| {
            if data.len() > 262_144 {
                return Err(bad("package exceeds 256 KiB"));
            }
            let package = serde_json::from_slice::<Package>(data)?;
            if package.version != 2 || package.fields.len() > 256 || package.reactions.len() > 1024
            {
                return Err(bad(
                    "expected version 2, no more than 256 fields and 1024 rules",
                ));
            }
            if package.motion.is_some_and(|settings| !settings.valid()) {
                return Err(bad("motion: gravity and drag must be 0–50, maxCellsPerTick 1–4"));
            }
            if !(0.0..=100_000.0).contains(&package.ambient_density_kg_per_m3) {
                return Err(bad("ambientDensityKgPerM3: expected 0–100000"));
            }
            for (id, field) in &package.fields {
                let known_unit = match field {
                    Field::Number { unit, .. } => !unit.trim().is_empty() && unit.len() <= 48,
                    Field::Boolean { .. } => true,
                };
                if !name_ok(id)
                    || id.starts_with("core:")
                    || !known_unit
                    || !field.accepts(&field.default_value())
                {
                    return Err(bad(format!(
                        "fields.{id}: invalid name, defaults, bounds or unit"
                    )));
                }
            }
            let mut thermal = serde_json::Map::new();
            for (id, element) in &package.elements {
                let fields: BTreeSet<_> = element.fields.iter().collect();
                let frac = |f: f64| (0.0..=1.0).contains(&f);
                if !name_ok(id)
                    || !frac(element.physics.friction)
                    || !element.physics.porosity.is_none_or(frac)
                    || fields.len() != element.fields.len()
                    || fields.iter().any(|id| !package.fields.contains_key(*id))
                {
                    return Err(bad(format!(
                        "elements.{id}: invalid identifier, physics or field binding"
                    )));
                }
                for event in element.observe.names() {
                    if event.len() > 120 || event.starts_with("contact.") || !event.contains('.')
                        || !event.split('.').all(|part| name_ok(&format!("event:{part}")))
                    {
                        return Err(bad(format!("elements.{id}.observe: invalid event {event}")));
                    }
                }
                if let Some(a) = &element.appearance {
                    if !a.color_range.iter().all(|s| {
                        s.len() == 7
                            && s.starts_with('#')
                            && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                    }) {
                        return Err(bad(format!(
                            "elements.{id}.appearance.colorRange: expected two #RRGGBB colors"
                        )));
                    }
                }
                if element
                    .optics
                    .emission
                    .is_some_and(|e| !(1..=64).contains(&e.radius))
                {
                    return Err(bad(format!(
                        "elements.{id}.optics.emission.radius: expected 1–64"
                    )));
                }
                let mut properties = element
                    .thermal
                    .as_object()
                    .cloned()
                    .ok_or_else(|| bad(format!("elements.{id}.thermal: expected object")))?;
                if properties
                    .insert(
                        "densityKgPerM3".into(),
                        json!(element.physics.density_kg_per_m3),
                    )
                    .is_some()
                {
                    return Err(bad(format!(
                        "elements.{id}.thermal: density belongs in physics only"
                    )));
                }
                thermal.insert(id.clone(), Value::Object(properties));
            }
            let mut identifiers = BTreeSet::new();
            for rule in &package.reactions {
                let key = |reason: &str| bad(format!("reactions.{}: {reason}", rule.id));
                if !name_ok(&rule.id)
                    || !identifiers.insert(&rule.id)
                    || !(0.0..=86_400.0).contains(&rule.after_seconds)
                {
                    return Err(key("invalid or duplicate ID or afterSeconds"));
                }
                let target = package
                    .elements
                    .get(&rule.target)
                    .ok_or_else(|| key("unknown target element"))?;
                if !package.elements.contains_key(&rule.neighbor) {
                    return Err(key("unknown neighbor"));
                }
                let static_rule =
                    rule.result.is_some() && rule.script_event.is_none() && rule.outcomes.is_empty() && rule.pixel_edits.is_empty();
                let scripted_rule = rule.result.is_none()
                    && rule.script_event.as_deref().is_some_and(|event| {
                        event.starts_with("contact.")
                            && event.len() <= 120
                            && event.split('.').all(|part| name_ok(&format!("event:{part}")))
                    })
                    && rule.outcomes.len() <= 16
                    && (!rule.outcomes.is_empty() || !rule.pixel_edits.is_empty())
                    && rule.outcomes.keys().all(|id| name_ok(&format!("outcome:{id}")));
                if !static_rule && !scripted_rule {
                    return Err(key("expected result or scriptEvent with named outcomes or pixelEdits"));
                }
                for (id, cond) in &rule.when {
                    let ok = if id == TEMPERATURE {
                        cond.valid(true, |v| {
                            v.as_f64()
                                .is_some_and(|n| (-273.15..=20_000.0).contains(&n))
                        })
                    } else if let Some(def) = package
                        .fields
                        .get(id)
                        .filter(|_| target.fields.contains(id))
                    {
                        cond.valid(matches!(def, Field::Number { .. }), |v| def.accepts(v))
                    } else {
                        false
                    };
                    if !ok {
                        return Err(key(&format!("invalid condition on {id}")));
                    }
                }
                for effect in rule.result.iter().chain(rule.outcomes.values()) {
                    let post = if let Some(id) = &effect.replace_target_with {
                        package.elements.get(id).ok_or_else(|| key("unknown replacement element"))?
                    } else {
                        target
                    };
                    if effect.set_motion.is_some_and(|patch| patch.is_empty() || !patch.valid()) {
                        return Err(key("setMotion: expected phase, positive in-range density or friction 0–1"));
                    }
                    if effect.replace_target_with.is_none()
                        && effect.set_fields.is_empty()
                        && effect.set_motion.is_none()
                    {
                        return Err(key("missing outcome"));
                    }
                    for (id, value) in &effect.set_fields {
                        if !package
                            .fields
                            .get(id)
                            .is_some_and(|f| post.fields.contains(id) && f.accepts(value))
                        {
                            return Err(key(&format!("invalid result field {id}")));
                        }
                    }
                }
            }
            let config = json!({
                "version": 2, "ambientC":package.ambient_c, "tickSeconds":package.tick_seconds,
                "cellVolumeM3":package.cell_volume_m3, "materials":thermal
            });
            let thermal =
                ThermalCatalog::from_named_json("thermal", &serde_json::to_vec(&config)?)?;
            Ok(Self { package, thermal })
        })()
        .map_err(|e: io::Error| bad(format!("{path}: {e}")))
    }

    pub fn ambient_c(&self) -> f64 {
        self.package.ambient_c
    }
    pub fn tick_seconds(&self) -> f64 {
        self.package.tick_seconds
    }

    pub fn observer_events(&self) -> impl Iterator<Item = &str> {
        self.package.elements.values().flat_map(|e| e.observe.names())
    }

    pub fn contact_script_events(&self) -> impl Iterator<Item = &str> + '_ {
        self.package.reactions.iter().filter_map(|rule| rule.script_event.as_deref())
    }

    pub fn element(&self, id: &str) -> Option<&ElementV2> {
        self.package.elements.get(id)
    }
}

struct CellState {
    previous: Option<Box<(Point, f64)>>,
    element: usize,
    /// Only non-default values take per-cell space.
    overrides: Option<Box<FieldMap>>,
    pixel: Option<Box<PixelOverrides>>,
    slip_credit: f64,
    kinematics: Kinematics,
    shade: u8,
}

impl CellState {
    fn particle(&self, material: &ElementV2) -> Particle {
        let changes = self.pixel.as_ref().map_or_else(MotionPatch::default, |p| p.motion);
        Particle {
            behavior: changes.phase.unwrap_or(material.behavior),
            density: changes.density_kg_per_m3.unwrap_or(material.physics.density_kg_per_m3),
            friction: changes.friction.unwrap_or(material.physics.friction),
        }
    }

    fn stop_motion(&mut self) {
        self.kinematics = Kinematics::default();
    }
}

pub struct MaterialWorld {
    thermal: ThermalWorld,
    elements: Vec<(String, ElementV2)>,
    ids: BTreeMap<String, usize>,
    fields: BTreeMap<String, Field>,
    cells: BTreeMap<Point, CellState>,
    rules: Vec<Rule>,
    pairs: BTreeMap<(usize, usize), Vec<usize>>,
    exposure: BTreeMap<Contact, u64>,
    observer_cursor: Option<Point>,
    script_cursor: Option<Contact>,
    tick_seconds: f64,
    size: Point,
    ambient_density: f64,
    cell_volume_m3: f64,
    cell_edge_m: f64,
    motion: Option<MotionSettings>,
    tick: u64,
}

impl MaterialWorld {
    pub fn new(width: usize, height: usize, catalog: MaterialCatalogV2) -> io::Result<Self> {
        let Package {
            elements,
            fields,
            reactions,
            tick_seconds,
            cell_volume_m3,
            ambient_density_kg_per_m3,
            motion,
            ..
        } = catalog.package;
        let elements: Vec<_> = elements.into_iter().collect();
        let ids: BTreeMap<_, _> = elements
            .iter()
            .enumerate()
            .map(|(i, (name, _))| (name.clone(), i))
            .collect();
        let mut pairs = BTreeMap::<_, Vec<_>>::new();
        for (i, rule) in reactions.iter().enumerate() {
            pairs
                .entry((ids[&rule.target], ids[&rule.neighbor]))
                .or_default()
                .push(i);
        }
        Ok(Self {
            thermal: ThermalWorld::new(width, height, catalog.thermal)?,
            elements,
            ids,
            fields,
            cells: BTreeMap::new(),
            rules: reactions,
            pairs,
            exposure: BTreeMap::new(),
            observer_cursor: None,
            script_cursor: None,
            tick_seconds,
            size: (width, height),
            ambient_density: ambient_density_kg_per_m3,
            cell_volume_m3,
            cell_edge_m: cell_volume_m3.cbrt(),
            motion,
            tick: 0,
        })
    }

    pub fn place(&mut self, x: usize, y: usize, id: &str, temperature_c: f64) -> io::Result<()> {
        self.thermal.place(x, y, id, temperature_c)?;
        let mut shade_seed =
            (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b) ^ 0xa53c91d7;
        self.cells.insert(
            (x, y),
            CellState {
                previous: None,
                element: self.ids[id],
                overrides: None,
                pixel: None,
                slip_credit: 0.0,
                kinematics: Kinematics::default(),
                shade: crate::random_index(&mut shade_seed, 256) as u8,
            },
        );
        Ok(())
    }

    pub fn move_cell(&mut self, from: Point, to: Point) -> io::Result<()> {
        self.thermal.move_cell(from, to)?;
        let state = self
            .cells
            .remove(&from)
            .expect("thermal grid and material grid agree");
        self.cells.insert(to, state);
        self.exposure
            .retain(|(a, b, _), _| *a != from && *b != from && *a != to && *b != to);
        Ok(())
    }

    pub fn material(&self, x: usize, y: usize) -> Option<&str> {
        self.cells
            .get(&(x, y))
            .map(|c| self.elements[c.element].0.as_str())
    }

    pub fn field(&self, x: usize, y: usize, id: &str) -> Option<Value> {
        if id == TEMPERATURE {
            return self.thermal.temperature_c(x, y).map(|t| json!(t));
        }
        let cell = self.cells.get(&(x, y))?;
        let def = self.fields.get(id).filter(|_| {
            self.elements[cell.element]
                .1
                .fields
                .iter()
                .any(|key| key == id)
        })?;
        Some(
            cell.overrides
                .as_ref()
                .and_then(|m| m.get(id))
                .cloned()
                .unwrap_or_else(|| def.default_value()),
        )
    }

    fn set(&mut self, pos: Point, id: &str, value: Value) {
        let cell = self.cells.get_mut(&pos).expect("existing reaction target");
        if value == self.fields[id].default_value() {
            if let Some(map) = cell.overrides.as_mut() {
                map.remove(id);
                if map.is_empty() {
                    cell.overrides = None;
                }
            }
        } else {
            cell.overrides
                .get_or_insert_with(Default::default)
                .insert(id.into(), value);
        }
    }

    pub fn visual_cells(&self) -> impl Iterator<Item = VisualCellV2> + '_ {
        self.cells.iter().map(|(&position, cell)| {
            let e = &self.elements[cell.element].1;
            let color = cell.pixel.as_ref().and_then(|pixel| pixel.color).unwrap_or_else(|| e.appearance.as_ref().map_or([180, 180, 180], |appearance| {
                let rgb = |s: &str| u32::from_str_radix(&s[1..], 16).expect("appearance validated");
                let (low, high) = (
                    rgb(&appearance.color_range[0]),
                    rgb(&appearance.color_range[1]),
                );
                [16, 8, 0].map(|shift| {
                    let a = (low >> shift) & 255;
                    let b = (high >> shift) & 255;
                    ((a * (255 - u32::from(cell.shade)) + b * u32::from(cell.shade) + 127) / 255)
                        as u8
                })
            }));
            VisualCellV2 {
                position,
                color,
                optics: e.optics,
            }
        })
    }

    pub fn mass_kg(&self, x: usize, y: usize) -> Option<f64> {
        self.particle((x, y))
            .map(|p| p.density * self.cell_volume_m3)
    }

    /// Downward velocity in m/s; available only for opt-in kinematics.
    pub fn vertical_velocity_m_per_s(&self, x: usize, y: usize) -> Option<f64> {
        self.motion?;
        Some(self.cells.get(&(x, y))?.kinematics.velocity_y_m_per_s)
    }

    fn particle(&self, pos: Point) -> Option<Particle> {
        let cell = self.cells.get(&pos)?;
        Some(cell.particle(&self.elements[cell.element].1))
    }

    fn offset(&self, p: Point, dx: isize, dy: isize) -> Option<Point> {
        let shifted = (p.0.checked_add_signed(dx)?, p.1.checked_add_signed(dy)?);
        (shifted.0 < self.size.0 && shifted.1 < self.size.1).then_some(shifted)
    }

    fn eligible_motion(
        &self,
        target: Point,
        moving: Particle,
        dy: isize,
        moved: &BTreeSet<Point>,
    ) -> bool {
        !moved.contains(&target)
            && self
                .particle(target)
                .is_none_or(|other| motion_v2::displaces(moving, other, dy))
    }

    fn relocate(&mut self, a: Point, b: Point) {
        let Some(from) = self.cells.remove(&a) else {
            return;
        };
        let to = self.cells.remove(&b);
        self.cells.insert(b, from);
        if let Some(to) = to {
            self.cells.insert(a, to);
            self.thermal.swap_occupied(a, b);
        } else {
            self.thermal
                .move_cell(a, b)
                .expect("movement bounds and occupancy validated");
        }
    }

    /// Advance material motion, heat and contact reactions in a fixed order.
    /// The v1 grid and contact-only step remain independent.
    pub fn step_physics(&mut self) {
        self.advance_motion();
        self.step();
    }

    /// Like `step_physics`, with optional named outcomes from a script host.
    /// Hosts get a read-only contact snapshot, never a mutable world handle.
    pub fn step_physics_with_contact_scripts(
        &mut self,
        mut choose: impl FnMut(&str, Value) -> Option<Value>,
    ) {
        self.step_with_events(&mut choose, |_, _| None);
    }

    /// Observers run after all native changes. Only a local RGB proposal is legal.
    pub fn step_with_events(
        &mut self,
        mut choose: impl FnMut(&str, Value) -> Option<Value>,
        mut observe: impl FnMut(&str, Value) -> Option<Value>,
    ) {
        let enabled = self.elements.iter().any(|(_, e)| e.observe.names().next().is_some());
        if enabled {
            for (&p, cell) in &mut self.cells {
                if self.elements[cell.element].1.observe.names().next().is_some() {
                    let temperature = self.thermal.temperature_c(p.0, p.1).unwrap();
                    **cell.previous.get_or_insert_with(Default::default) = (p, temperature);
                }
            }
        }
        self.advance_motion();
        self.step_contacts(Some(&mut choose));
        if !enabled {
            return;
        }

        // Rotate across occupied positions. Reserve both events for each selected cell.
        use std::ops::Bound::{Excluded, Unbounded};
        let start = self.observer_cursor;
        let mut paints = Vec::new();
        let mut budget = 16;
        let tail = self.cells.range((start.map_or(Unbounded, Excluded), Unbounded));
        for (&p, cell) in tail.chain(self.cells.iter().take_while(|(p, _)| Some(**p) <= start)) {
            let Some(&(from, previous)) = cell.previous.as_deref() else { continue };
            let hooks = &self.elements[cell.element].1.observe;
            let changed = self.thermal.temperature_c(p.0, p.1) != Some(previous);
            for (trigger, event) in [
                ("moved", hooks.moved.as_deref().filter(|_| from != p)),
                ("temperatureChanged", hooks.temperature_changed.as_deref().filter(|_| changed)),
            ] {
                let Some(event) = event else { continue };
                budget -= 1;
                self.observer_cursor = Some(p);
                let input = json!({"trigger":trigger,"from":from,"previousC":previous,
                    "cell":self.contact_snapshot(p)});
                if let Some(paint) = observe(event, input)
                    .and_then(|v| serde_json::from_value::<Paint>(v).ok())
                {
                    paints.push((p, paint.color));
                }
            }
            if budget < 2 { break; }
        }
        for (p, color) in paints {
            let cell = self.cells.get_mut(&p).unwrap();
            cell.pixel.get_or_insert_with(Default::default).color = Some(color);
        }
    }

    fn advance_motion(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let reverse = self.tick & 1 == 0;
        let settings = self.motion;
        let mut candidates = Vec::new();
        for (&pos, cell) in &mut self.cells {
            let p = cell.particle(&self.elements[cell.element].1);
            let steps = if let Some(settings) = settings {
                cell.kinematics.advance(
                    p,
                    self.ambient_density,
                    self.tick_seconds,
                    self.cell_edge_m,
                    settings,
                )
            } else {
                motion_v2::direction(p, self.ambient_density)
            };
            let dy = if steps != 0 {
                steps.signum()
            } else if cell.kinematics.velocity_y_m_per_s > 0.0 {
                1
            } else if cell.kinematics.velocity_y_m_per_s < 0.0 {
                -1
            } else {
                0
            };
            if dy != 0 {
                candidates.push((pos, dy, steps.unsigned_abs()));
            }
        }
        candidates.sort_unstable_by_key(|&(p, dy, _)| {
            (
                dy,
                if dy > 0 { self.size.1 - p.1 } else { p.1 },
                if reverse { self.size.0 - p.0 } else { p.0 },
            )
        });
        let mut moved = BTreeSet::new();
        for (mut src, dy, steps) in candidates {
            if moved.contains(&src) {
                continue;
            }
            // Every counted substep tries the adjacent cell. Fast particles
            // cannot teleport across a wall; slips end this traversal.
            // A subcell attempt still checks for an immediate support contact.
            for _ in 0..steps.max(1) {
                let Some(p) = self.particle(src) else {
                    break;
                };
                let vertical = self.offset(src, 0, dy);
                let mut destination =
                    vertical.filter(|&pos| self.eligible_motion(pos, p, dy, &moved));
                let slipped = destination.is_none();
                if steps == 0 && !slipped {
                    break;
                }
                if slipped {
                    if settings.is_some() {
                        self.cells.get_mut(&src).expect("candidate exists").stop_motion();
                    }
                    destination = self.try_slip(src, p, dy, vertical, reverse, &moved);
                }
                let Some(dst) = destination else {
                    break;
                };
                let swapped = settings.is_some() && self.cells.contains_key(&dst);
                self.relocate(src, dst);
                if swapped {
                    self.cells.get_mut(&src).expect("displaced cell").stop_motion();
                }
                moved.extend([src, dst]);
                src = dst;
                if slipped {
                    break;
                }
            }
        }
        if !moved.is_empty() {
            self.exposure
                .retain(|(a, b, _), _| !moved.contains(a) && !moved.contains(b));
        }
    }

    fn try_slip(
        &mut self,
        src: Point,
        p: Particle,
        dy: isize,
        support: Option<Point>,
        reverse: bool,
        moved: &BTreeSet<Point>,
    ) -> Option<Point> {
        let rate = motion_v2::slip_rate(p, support.and_then(|pos| self.particle(pos)));
        let cell = self.cells.get_mut(&src).expect("candidate exists");
        // A fully static contact consumes any residual slide credit.
        cell.slip_credit = if rate == 0.0 { 0.0 } else { (cell.slip_credit + rate).min(1.0) };
        if cell.slip_credit < 1.0 {
            return None;
        }
        let directions = if reverse { [1, -1] } else { [-1, 1] };
        let slide = |vertical| {
            directions.into_iter().find_map(|dx| {
                self.offset(src, dx, vertical)
                    .filter(|&pos| self.eligible_motion(pos, p, vertical, moved))
            })
        };
        let destination = slide(dy).or_else(|| {
            if matches!(p.behavior, Behavior::Liquid | Behavior::Gas) {
                slide(0)
            } else {
                None
            }
        });
        if destination.is_some() {
            self.cells.get_mut(&src).expect("candidate exists").slip_credit = 0.0;
        }
        destination
    }

    /// Advance thermal fields, then evaluate declarative contacts against a snapshot.
    pub fn step(&mut self) {
        self.step_contacts(None);
    }

    fn contact_snapshot(&self, p: Point) -> Value {
        let cell = &self.cells[&p];
        let (id, element) = &self.elements[cell.element];
        let fields: FieldMap = element
            .fields
            .iter()
            .filter_map(|key| self.field(p.0, p.1, key).map(|value| (key.clone(), value)))
            .collect();
        json!({
            "position": p,
            "element": id,
            "temperatureC": self.thermal.temperature_c(p.0, p.1),
            "massKg": self.mass_kg(p.0, p.1),
            "friction": self.particle(p).map(|p| p.friction),
            "phase": self.particle(p).map(|p| p.behavior),
            "velocityYMetresPerSecond": self.vertical_velocity_m_per_s(p.0, p.1),
            "fields": fields,
        })
    }

    fn validate_decision(&self, rule: &Rule, p: Point, raw: Value) -> Option<ContactDecision> {
        let decision: ContactDecision = match raw {
            Value::String(outcome) => ContactDecision { outcome: Some(outcome), ..Default::default() },
            value => serde_json::from_value(value).ok()?,
        };
        let effect = match decision.outcome.as_deref() {
            Some(name) => Some(rule.outcomes.get(name)?),
            None => None,
        };
        let mut element = self.cells.get(&p)?.element;
        if let Some(replacement) = effect.and_then(|e| e.replace_target_with.as_ref()) {
            element = *self.ids.get(replacement)?;
        }
        let material = &self.elements.get(element)?.1;
        let edits = &rule.pixel_edits;
        let has_patch = decision.color.is_some() || decision.mass_kg.is_some()
            || decision.friction.is_some() || decision.phase.is_some() || !decision.fields.is_empty();
        if (effect.is_none() && !has_patch)
            || (decision.color.is_some() && !edits.contains(&PixelEdit::Color))
            || (decision.phase.is_some() && !edits.contains(&PixelEdit::Phase))
            || decision.mass_kg.is_some_and(|mass| {
                !edits.contains(&PixelEdit::MassKg)
                    || !DENSITY_RANGE.contains(&(mass / self.cell_volume_m3))
            })
            || decision.friction.is_some_and(|friction| {
                !edits.contains(&PixelEdit::Friction) || !(0.0..=1.0).contains(&friction)
            })
            || (!decision.fields.is_empty() && !edits.contains(&PixelEdit::Fields))
            || decision.fields.iter().any(|(id, value)| {
                !material.fields.contains(id)
                    || !self.fields.get(id).is_some_and(|field| field.accepts(value))
            })
        {
            return None;
        }
        Some(decision)
    }

    fn apply_motion_patch(&mut self, p: Point, patch: MotionPatch) {
        if patch.is_empty() {
            return;
        }
        let previous = self.particle(p).expect("existing reaction target");
        let cell = self.cells.get_mut(&p).expect("existing reaction target");
        if patch.phase.is_some_and(|phase| phase != previous.behavior) {
            cell.stop_motion();
            cell.slip_credit = 0.0;
        }
        let motion = &mut cell.pixel.get_or_insert_with(Default::default).motion;
        motion.phase = patch.phase.or(motion.phase);
        motion.density_kg_per_m3 = patch.density_kg_per_m3.or(motion.density_kg_per_m3);
        motion.friction = patch.friction.or(motion.friction);
        if let Some(density) = patch.density_kg_per_m3.filter(|&d| d != previous.density) {
            self.thermal.set_mass_kg(p, density * self.cell_volume_m3);
        }
    }

    fn apply_pixel(&mut self, p: Point, decision: ContactDecision) {
        self.apply_motion_patch(p, MotionPatch {
            phase: decision.phase,
            density_kg_per_m3: decision.mass_kg.map(|mass| mass / self.cell_volume_m3),
            friction: decision.friction,
        });
        if let Some(color) = decision.color {
            let cell = self.cells.get_mut(&p).expect("existing reaction target");
            cell.pixel.get_or_insert_with(Default::default).color = Some(color);
        }
        for (id, value) in decision.fields {
            self.set(p, &id, value);
        }
    }

    fn step_contacts(&mut self, choose: Option<&mut ContactScript<'_>>) {
        self.thermal.step();
        let mut elapsed = std::mem::take(&mut self.exposure);
        let mut eligible = BTreeMap::<Point, (usize, Option<ContactDecision>)>::new();
        // Keep only the next call budget and a prefix to wrap to. The cursor
        // advances across ticks even when a script vetoes every contact.
        let mut after_cursor = Vec::new();
        let mut before_cursor = Vec::new();
        for (&p, cell) in &self.cells {
            for (dx, dy) in CARDINALS {
                let (Some(x), Some(y)) = (p.0.checked_add_signed(dx), p.1.checked_add_signed(dy))
                else {
                    continue;
                };
                let q = (x, y);
                let Some(neighbor) = self.cells.get(&q) else {
                    continue;
                };
                let Some(rules) = self.pairs.get(&(cell.element, neighbor.element)) else {
                    continue;
                };
                for &i in rules {
                    let rule = &self.rules[i];
                    if !rule.when.iter().all(|(id, cond)| {
                        self.field(p.0, p.1, id)
                            .is_some_and(|value| cond.matches(&value))
                    }) {
                        continue;
                    }
                    let key = (p, q, i);
                    let ticks = elapsed.remove(&key).unwrap_or(0).saturating_add(1);
                    self.exposure.insert(key, ticks);
                    let minimum = (rule.after_seconds / self.tick_seconds - 1e-9)
                        .ceil()
                        .max(1.0) as u64;
                    if ticks < minimum {
                        continue;
                    }
                    if rule.script_event.is_some() {
                        if choose.is_some() {
                            let queue = if self.script_cursor.is_none_or(|cursor| key > cursor) {
                                &mut after_cursor
                            } else {
                                &mut before_cursor
                            };
                            if queue.len() < MAX_SCRIPTED_CONTACTS_PER_TICK {
                                queue.push(key);
                            }
                        }
                    } else if eligible.get(&p).is_none_or(|(old, _)| rule.wins_over(&self.rules[*old])) {
                        eligible.insert(p, (i, None));
                    }
                }
            }
        }
        if let Some(choose) = choose {
            for (p, q, i) in after_cursor
                .into_iter()
                .chain(before_cursor)
                .take(MAX_SCRIPTED_CONTACTS_PER_TICK)
            {
                self.script_cursor = Some((p, q, i));
                let rule = &self.rules[i];
                if eligible.get(&p).is_some_and(|(old, _)| !rule.wins_over(&self.rules[*old])) {
                    continue;
                }
                let event = rule.script_event.as_deref().expect("scripted contact queued");
                let input = json!({
                    "id": rule.id,
                    "elapsedSeconds": self.exposure[&(p, q, i)] as f64 * self.tick_seconds,
                    "target": self.contact_snapshot(p),
                    "neighbor": self.contact_snapshot(q),
                });
                if let Some(decision) =
                    choose(event, input).and_then(|raw| self.validate_decision(rule, p, raw))
                {
                    eligible.insert(p, (i, Some(decision)));
                }
            }
        }
        for (p, (winner, decision)) in eligible {
            let rule = &self.rules[winner];
            let effect = rule.effect(decision.as_ref().and_then(|d| d.outcome.as_deref()));
            let after = effect.map(|effect| effect.set_fields.clone()).unwrap_or_default();
            let patch = effect.and_then(|effect| effect.set_motion);
            if let Some(id) = effect.and_then(|effect| effect.replace_target_with.as_ref()) {
                let element = self.ids[id];
                let cell = self.cells.get_mut(&p).expect("existing reaction target");
                if cell.element != element {
                    self.thermal.replace_material(p, id);
                    cell.previous = None;
                    cell.element = element;
                    cell.pixel = None;
                    cell.stop_motion();
                    cell.slip_credit = 0.0;
                    let keep = &self.elements[element].1.fields;
                    if let Some(fields) = cell.overrides.as_mut() {
                        fields.retain(|k, _| keep.contains(k));
                        if fields.is_empty() {
                            cell.overrides = None;
                        }
                    }
                    self.exposure.retain(|(a, b, _), _| *a != p && *b != p);
                }
            }
            for (id, value) in after {
                self.set(p, &id, value);
            }
            if let Some(patch) = patch {
                self.apply_motion_patch(p, patch);
            }
            if let Some(decision) = decision {
                self.apply_pixel(p, decision);
            }
        }
    }
}
