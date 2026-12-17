// Horizontal world coordinates only. Nothing here depends on viewport or generation order.
use crate::{
    chunks::{hash, noise},
    content::{Motion, Pack, Site},
    sand::Cell::{self, *},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Geology {
    version: u8,
    relief: Relief,
    strata: Vec<Layer>,
    caves: Caves,
    sediment: Sediment,
    water: WaterRule,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Relief {
    valley_y: i32,
    ridge_spacing: u64,
    peak_height: i32,
    altitude_gain: i32,
    pass_width: i32,
    roughness: i32,
    transition: i32,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Layer {
    thickness: usize,
    color: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Caves {
    spacing: u64,
    radius: i32,
    height: i32,
    tunnel_height: i32,
    entrance_width: i32,
    entrance_every: u64,
    connector_every: u64,
    lower_offset: i32,
    wet_bonus: i32,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Sediment {
    surface_depth: i32,
    floor_depth: i32,
    material: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct WaterRule {
    spring_depth: i32,
    pool_depth: i32,
    erosion_percent: u32,
    #[serde(default)]
    seep_percent: u32,
    #[serde(default)]
    delay_ticks: Option<u16>,
}

// Interpret only the fixed schema subset used by this capability. Never resolve a URL.
fn validate(schema: &Value, v: &Value, path: &str) -> io::Result<()> {
    let err = |what: &str| io::Error::other(format!("{path} – {what}"));
    if let Some(k) = schema.get("const") {
        if v != k {
            return Err(err("expected version 1"));
        }
        return Ok(());
    }
    match schema["type"].as_str() {
        Some("object") => {
            let o = v.as_object().ok_or_else(|| err("expected JSON object"))?;
            let props = schema["properties"].as_object().unwrap();
            for key in o.keys() {
                if !props.contains_key(key) {
                    return Err(err(&format!("unknown field {key}")));
                }
            }
            for (key, s) in props {
                if !o.contains_key(key)
                    && !schema["required"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|k| k == key)
                {
                    continue;
                }
                let sub = format!("{path}.{key}");
                let val = o
                    .get(key)
                    .ok_or_else(|| io::Error::other(format!("{sub} – missing field")))?;
                validate(s, val, &sub)?
            }
        }
        Some("integer") => {
            let lo = schema["minimum"].as_i64().unwrap();
            let hi = schema["maximum"].as_i64().unwrap();
            if !v.as_i64().is_some_and(|n| (lo..=hi).contains(&n)) {
                return Err(err(&format!("expected integer {lo}–{hi}")));
            }
        }
        Some("array") => {
            let arr = v.as_array().ok_or_else(|| err("expected list"))?;
            if !(schema["minItems"].as_u64().unwrap()..=schema["maxItems"].as_u64().unwrap())
                .contains(&(arr.len() as u64))
            {
                return Err(err("expected 2–8 layers"));
            }
            for (i, item) in arr.iter().enumerate() {
                validate(&schema["items"], item, &format!("{path}[{i}]"))?
            }
        }
        Some("string") => {
            let s = v.as_str().ok_or_else(|| err("expected text"))?;
            if path.ends_with(".color") {
                if s.len() != 7
                    || !s.starts_with('#')
                    || !s[1..].bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(err("use #RRGGBB"));
                }
            } else if !(1..=8).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err(err("use 1–8 uppercase letters"));
            }
        }
        _ => return Err(err("unknown schema type")),
    }
    Ok(())
}

pub struct Section {
    line: i32,
    cap: i32,
    upper: (i32, i32),
    lower: (i32, i32),
    mouth: i32,
    window: i32,
    branch: i32,
    bend: i32,
    neck: i32,
    lip: i32,
    water: i32,
    pond: i32,
    talus: i32,
    grain: u8,
    spring: i32,
    lower_water: i32,
}
impl Geology {
    pub fn parse(name: &str, bytes: &[u8], pack: &Pack) -> io::Result<Self> {
        let schema: Value =
            serde_json::from_str(include_str!("../schemas/geology.schema.json"))?;
        let v: Value =
            serde_json::from_slice(bytes).map_err(|e| io::Error::other(format!("{name} – {e}")))?;
        validate(&schema, &v, name)?;
        let g: Self = serde_json::from_value(v)?;
        let c = &g.caves;
        if c.radius * 2 >= c.spacing as i32 {
            return Err(io::Error::other(format!(
                "{name}.caves.radius – diameter must be smaller than spacing"
            )));
        }
        if !pack
            .materials
            .iter()
            .any(|m| m.name == g.sediment.material && m.motion == Motion::Grain)
        {
            return Err(io::Error::other(format!(
                "{name}.sediment.material – {} must name an existing grain",
                g.sediment.material
            )));
        }
        Ok(g)
    }
    pub fn seep(&self) -> (u32, u16) {
        (
            self.water.seep_percent,
            self.water.delay_ticks.unwrap_or(50),
        )
    }
    pub fn erosion(&self) -> u32 {
        self.water.erosion_percent
    }
    pub fn palette(&self) -> Vec<u32> {
        let mut v = vec![];
        for l in &self.strata {
            v.extend(std::iter::repeat_n(
                u32::from_str_radix(&l.color[1..], 16).unwrap(),
                l.thickness,
            ))
        }
        v
    }
    // Irregular successive passes bound each massif. Integrate both flanks at their shared low point.
    fn pass(&self, seed: u32, i: u64) -> i64 {
        let p = self.relief.ridge_spacing as i64;
        (i as i64) * p + ((hash(seed ^ 0xb224, i) as i64 % (p / 3)) - p / 6)
    }
    fn segment(&self, seed: u32, x: u64) -> (u64, i64, i64) {
        let mut i = x / self.relief.ridge_spacing;
        if self.pass(seed, i) > x as i64 {
            i = i.saturating_sub(1)
        }
        if self.pass(seed, i + 1) <= x as i64 {
            i += 1
        }
        (i, self.pass(seed, i), self.pass(seed, i + 1))
    }
    pub fn surface(&self, seed: u32, x: u64, f: [f64; 3]) -> u16 {
        let r = &self.relief;
        let (i, a, b) = self.segment(seed, x);
        let key = hash(seed ^ 0x919a, i);
        let apex = a + (b - a) * (36 + (key % 29) as i64) / 100;
        let xx = x as i64;
        let (dist, span) = if xx < apex {
            (xx - a, apex - a)
        } else {
            (b - xx, b - apex)
        };
        let pass = r.pass_width as f64 / 2.;
        let t = ((dist as f64 - pass) / (span as f64 - pass).max(1.)).clamp(0., 1.);
        let k = r.transition as f64 / 100.;
        let flank = t * (1. - k) + t * t * (3. - 2. * t) * k;
        let gain = (0.31 + ((key >> 8) % 76) as f64 / 100. + f[2] * 0.0035 - f[1] * 0.0007)
            .clamp(0.41, 1.29);
        // Secondary spurs fade at both the pass and the crest.
        let shoulder = (1. - ((t - 0.49) * 3.1).abs()).max(0.);
        let flank = flank
            + shoulder * shoulder * (0.05 + ((key >> 18) % 30) as f64 / 100.) * r.roughness as f64
                / 14.;
        let texture = (noise(seed ^ 912, x, 49, 26)
            + noise(seed ^ 173, x, 19, 12)
            + noise(seed ^ 127, x, 7, 5)) as f64
            * r.roughness as f64
            / 14.;
        let baseline =
            r.valley_y as f64 + (50. - f[2]) * r.altitude_gain as f64 / 100. + (f[1] - f[0]) * 0.09;
        (baseline - flank * gain * r.peak_height as f64 + texture)
            .round()
            .clamp(59., 259.) as u16
    }
    pub fn section(&self, pack: &Pack, seed: u32, x: u64, s: &Site) -> Section {
        let c = &self.caves;
        let line = s.rockline as i32;
        let wet = s.fields[1] as i32;
        let cool = 10000 - s.fields[0] as i32;
        let (i, a, b) = self.segment(seed, x);
        let side = |j: u64| {
            j % c.entrance_every
                == u64::from(hash(seed ^ 0x34b3, j / c.entrance_every)) % c.entrance_every
        };
        let nearest = if (x as i64 - a) < (b - x as i64) {
            i
        } else {
            i + 1
        };
        let mouth = if side(nearest) {
            (x as i64 - self.pass(seed, nearest)) as i32
        } else {
            999
        };
        let cut = c.entrance_width / 2;
        let channel = |salt: u32, center: i32, lower: bool| {
            let spacing = c.spacing;
            let mut extent = 0;
            for band in (x / spacing).saturating_sub(1)..=x / spacing + 1 {
                let key = hash(seed ^ salt, band);
                let at = band * spacing + spacing / 4 + u64::from(key) % (spacing / 2);
                let dx = x.abs_diff(at) as i32;
                let radius = c.radius * (73 + (key >> 12) % 37) as i32 / 100;
                if dx < radius {
                    let height = (c.height * (66 + (key >> 17) % 39) as i32 / 100
                        + c.wet_bonus * wet / 10000)
                        / 2;
                    extent = extent.max(
                        (height as f64 * (1. - (dx as f64 / radius as f64).powi(2)).sqrt()).round()
                            as i32,
                    )
                }
            }
            let tunnel = c.tunnel_height / 2 + noise(seed ^ salt ^ 71, x, 39, 7);
            let width = extent.max(tunnel.max(4));
            let roof = (center - width + noise(seed ^ salt ^ 127, x, 11, 7)).max(if lower {
                309
            } else {
                line + 10
            });
            let floor =
                (center + width * 3 / 4 + noise(seed ^ salt ^ 17, x, 31, 9)).clamp(roof + 5, 389);
            (roof, floor)
        };
        let top = (265
            + (line - 190) / 4
            + noise(seed ^ 0x731, x, 104, 28)
            + noise(seed ^ 0x317, x, 41, 12))
        .clamp(line + 19, 293);
        let bottom = (266
            + c.lower_offset
            + noise(seed ^ 0xd62, x, 127, 33)
            + noise(seed ^ 0xa3, x, 42, 12))
        .clamp(317, 370);
        let mut upper = channel(911, top, false);
        let mut lower = channel(528, bottom, true);
        // The piers between surface cuts are solid all the way down. Dividing walls have rough shoulders.
        let pier = a + (b - a) * (38 + u64::from(hash(seed ^ 432, i) % 25)) as i64 / 100;
        let distance = (x as i64 - pier).unsigned_abs() as i32;
        let wall = (22 + noise(seed ^ 15, x, 9, 6) - distance).max(0);
        upper.0 += wall * 4;
        lower.0 += wall * 4;
        let span = c.spacing * c.connector_every;
        let center = crate::trail::anchor(seed ^ 0x76a, x, span).0;
        let branch = if distance > 18 {
            (x as i64 - center as i64) as i32
        } else {
            999
        };
        let neck = 7 + noise(seed ^ 81, x, 25, 5);
        let water = self.water.pool_depth * (40 + wet / 125) / 100;
        let lip = self.relief.valley_y - 4 + (wet - 5000) / 425;
        let spring = self.water.spring_depth * (70 + wet / 175 + cool / 400) / 100;
        Section {
            line,
            cap: (self.sediment.surface_depth * (s.depth as i32 + 18) / 50)
                .clamp(2, self.sediment.surface_depth),
            upper,
            lower,
            mouth,
            window: cut,
            branch,
            bend: (hash(seed ^ 444, center) % 9) as i32 - 4,
            neck,
            lip,
            water,
            pond: (self.relief.valley_y - line + noise(seed ^ 11, x, 59, 12))
                .min(0)
                .abs(),
            talus: (self.sediment.floor_depth + noise(seed ^ 169, x, 21, 6))
                .clamp(1, self.sediment.floor_depth),
            grain: pack
                .materials
                .iter()
                .find(|m| m.name == self.sediment.material)
                .unwrap()
                .id,
            spring,
            lower_water: (wet - 5200).max(0) * self.water.pool_depth / 4800,
        }
    }
}
impl Section {
    pub fn entrance(&self) -> bool {
        self.mouth.abs() < self.window
    }
    pub fn at(&self, y: i32, soil: impl FnOnce(bool) -> Cell) -> Cell {
        let d = y - self.line;
        let open = y <= self.upper.1 && (self.mouth - (d.max(0) / 4).min(15)).abs() < self.window;
        if d < 0 {
            if self.entrance() && d >= -self.spring && self.mouth.abs() < self.window - 2 {
                return Water;
            }
            if !self.entrance() && y >= self.lip && d >= -self.water.min(self.pond) {
                return Water;
            }
            return Air;
        }
        let shaft = y >= self.upper.0
            && y < self.lower.1
            && (self.branch - self.bend * (y - 300) / 8 - ((y - 300).abs() % 32 - 16).abs() / 2)
                .abs()
                <= self.neck;
        if open || shaft {
            return Air;
        }
        for (i, (a, b)) in [self.upper, self.lower].into_iter().enumerate() {
            if (a..b).contains(&y) {
                let sediment = self.talus.min((b - a - 4).max(0));
                if y >= b - sediment {
                    return Sand(self.grain);
                }
                if i == 1 && y >= b - sediment - self.lower_water && y > 366 {
                    return Water;
                }
                return Air;
            }
        }
        if d < self.cap {
            soil(d * 3 < self.cap)
        } else {
            Rock
        }
    }
}
