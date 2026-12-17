//! Strict data catalog plus deterministic stateful contact rules for v2.
use crate::{ThermalCatalog, ThermalWorld};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

type Point = (usize, usize);
type FieldMap = BTreeMap<String, Value>;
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

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Behavior {
    Solid,
    Powder,
    Liquid,
    Gas,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElementV2 {
    pub behavior: Behavior,
    pub appearance: Option<AppearanceV2>,
    pub physics: PhysicsV2,
    pub thermal: Value,
    #[serde(default)]
    pub fields: Vec<String>,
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
    result: Effect,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Effect {
    replace_target_with: Option<String>,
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
    #[serde(default)]
    fields: BTreeMap<String, Field>,
    elements: BTreeMap<String, ElementV2>,
    #[serde(default)]
    reactions: Vec<Rule>,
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
                let post = if let Some(id) = &rule.result.replace_target_with {
                    package
                        .elements
                        .get(id)
                        .ok_or_else(|| key("unknown replacement element"))?
                } else {
                    target
                };
                if rule.result.replace_target_with.is_none() && rule.result.set_fields.is_empty() {
                    return Err(key("missing outcome"));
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
                for (id, value) in &rule.result.set_fields {
                    if !package
                        .fields
                        .get(id)
                        .is_some_and(|f| post.fields.contains(id) && f.accepts(value))
                    {
                        return Err(key(&format!("invalid result field {id}")));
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

    pub fn element(&self, id: &str) -> Option<&ElementV2> {
        self.package.elements.get(id)
    }
}

struct CellState {
    element: usize,
    /// Only non-default values take per-cell space.
    overrides: Option<Box<FieldMap>>,
}

pub struct MaterialWorld {
    thermal: ThermalWorld,
    elements: Vec<(String, ElementV2)>,
    ids: BTreeMap<String, usize>,
    fields: BTreeMap<String, Field>,
    cells: BTreeMap<Point, CellState>,
    rules: Vec<Rule>,
    pairs: BTreeMap<(usize, usize), Vec<usize>>,
    exposure: BTreeMap<(Point, Point, usize), u64>,
    tick_seconds: f64,
}

impl MaterialWorld {
    pub fn new(width: usize, height: usize, catalog: MaterialCatalogV2) -> io::Result<Self> {
        let Package {
            elements,
            fields,
            reactions,
            tick_seconds,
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
            tick_seconds,
        })
    }

    pub fn place(&mut self, x: usize, y: usize, id: &str, temperature_c: f64) -> io::Result<()> {
        self.thermal.place(x, y, id, temperature_c)?;
        self.cells.insert(
            (x, y),
            CellState {
                element: self.ids[id],
                overrides: None,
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

    /// Advance thermal fields, then evaluate contacts against a snapshot.
    pub fn step(&mut self) {
        self.thermal.step();
        let mut elapsed = std::mem::take(&mut self.exposure);
        let mut eligible = BTreeMap::<Point, usize>::new();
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
                    if ticks >= minimum {
                        eligible
                            .entry(p)
                            .and_modify(|winner| {
                                let old = &self.rules[*winner];
                                if rule.priority > old.priority
                                    || (rule.priority == old.priority && rule.id < old.id)
                                {
                                    *winner = i;
                                }
                            })
                            .or_insert(i);
                    }
                }
            }
        }
        for (p, winner) in eligible {
            let rule = &self.rules[winner];
            let after = rule.result.set_fields.clone();
            if let Some(id) = &rule.result.replace_target_with {
                let element = self.ids[id];
                let cell = self.cells.get_mut(&p).expect("existing reaction target");
                if cell.element != element {
                    self.thermal.replace_material(p, id);
                    cell.element = element;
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
        }
    }
}
