use crate::chunks::hash;
use sand_engine::valid_name as name;
pub use sand_engine::{Material, Motion, Rule};
use serde::Deserialize;
use std::io::{self, Read};
#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Biome {
    horizon: Option<u32>,
    near: Option<u32>,
    far: Option<u32>,
    pub id: String,
    temperature: [i32; 2],
    moisture: [i32; 2],
    elevation: [i32; 2],
    weight: u32,
    top: u8,
    base: u8,
    depth: u8,
    wetness: u8,
    evaporation: u8,
    pools: u8,
    plants: u8,
    predators: u8,
    leaf: u32,
    flowers: u8,
    stature: u8,
    habitat: u8,
    climb: u8,
    permeability: u8,
    surface_fraction: u8,
    bloom: u32,
}
#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub scene: Scene,
    pub palette: Palette,
    #[serde(default)]
    pub geology: Option<crate::geology::Geology>,
    #[serde(default)]
    pub plants: Option<crate::growth::Plants>,
    #[serde(default)]
    pub trail: Option<crate::trail::Trail>,
    pub terrain: Terrain,
    pub climate: Climate,
    pub population: Population,
    pub sprites: [Sprite; 2],
    pub guilds: crate::life::Guilds,
    version: u8,
    pub materials: Vec<Material>,
    pub water: u8,
    pub reactions: Vec<Rule>,
    pub biomes: Vec<Biome>,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Site {
    pub rockline: u16,
    pub fields: [u16; 3],
    pub weights: [u16; 12],
    pub flower: bool,
    pub stature: u8,
    pub habitat: u8,
    pub climb: u8,
    pub permeability: u8,
    pub surface_fraction: u8,
    pub bloom: u32,
    pub tint: u32,
    pub horizon: u32,
    pub near: u32,
    pub far: u32,
    pub temperature: u8,
    pub top: u8,
    pub base: u8,
    pub depth: u8,
    pub wetness: u8,
    pub evaporation: u8,
    pub pools: u8,
    pub plants: u8,
    pub predators: u8,
    pub leaf: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub night: u32,
    pub rain_sky: u32,
    pub sky: u32,
    pub dusk: u32,
    pub rain_horizon: u32,
    pub horizon: u32,
    pub far_night: u32,
    pub near_night: u32,
    pub cave_dark: u32,
    pub cave_light: u32,
    pub shadow: u32,
    pub cavity: u32,
    pub stars: u32,
    pub sun: u32,
    pub storm_top: u32,
    pub cloud_night: u32,
    pub cloud_day: u32,
    pub storm_base: u32,
    pub cloud_shadow: u32,
    pub cloud_warm: u32,
    pub damp: u32,
    pub edge: u32,
    pub ceiling: u32,
    pub strata_a: u32,
    pub strata_b: u32,
    pub strata_c: u32,
    pub strata_d: u32,
    pub strata_e: u32,
    pub deep: u32,
    pub seed: u32,
    pub ripple: u32,
    pub foam: u32,
    pub drop: u32,
    pub meadow: u32,
    pub path: u32,
    pub cliff: u32,
    pub mist: u32,
    pub twilight: u32,
    pub shade: u32,
    pub straw: u32,
    pub autumn: u32,
    pub bark: u32,
    pub pollen: u32,
    pub petals: u32,
    pub bee_dark: u32,
    pub bee_gold: u32,
    pub wing: u32,
    pub distance: u32,
    pub fog: u32,
    pub leaf_shadow: u32,
    pub leaf_light: u32,
}
#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    version: u8,
    pub seed: u32,
    pub far_height: u8,
    pub near_height: u8,
    pub far_noise: Vec<[u32; 2]>,
    pub near_noise: Vec<[u32; 2]>,
    pub sun_radius: u8,
    pub stars_every: u32,
    pub bee: Vec<String>,
    pub bee_height: u8,
    pub light_min: u8,
    pub water_min: u8,
    pub temperature: [i32; 2],
    pub flood_depth: usize,
}
impl Pack {
    #[cfg(test)]
    pub fn embedded() -> Self {
        Self::parse(include_bytes!("../testdata/packages/world.json")).expect("bundled world pack")
    }
    pub fn load() -> io::Result<Self> {
        if let Some(path) = std::env::var_os("SANDCLOCK_PACK") {
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take(65537)
                .read_to_end(&mut bytes)?;
            Self::parse(&bytes)
        } else {
            Err(io::Error::other("Missing world JSON"))
        }
    }
    pub fn parse(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > 65536 {
            return Err(io::Error::other("world.json exceeds 65536 bytes"));
        }
        serde_json::from_slice::<Self>(bytes)?.validate()
    }
    pub(crate) fn validate(self) -> io::Result<Self> {
        let bad = || {
            io::Error::other(
                "Invalid world pack v2: check stable IDs, ranges, actions and references",
            )
        };
        let p = self;
        let s = &p.scene;
        if s.version != 1
            || s.far_height >= s.near_height
            || s.near_height > 100
            || s.sun_radius > 100
            || s.stars_every < 10
            || s.flood_depth == 0
            || s.flood_depth > 64
            || s.temperature[0] > s.temperature[1]
        {
            return Err(io::Error::other(
                "world.json scene: invalid version, heights, sun, stars or growth thresholds",
            ));
        }
        for bands in [&s.far_noise, &s.near_noise] {
            if bands.len() > 6
                || bands
                    .iter()
                    .any(|[a, b]| !(1..=4096).contains(a) || !(1..=200).contains(b))
            {
                return Err(io::Error::other(
                    "world.json scene noise: use up to 6 [period 1..4096, height 1..200] pairs",
                ));
            }
        }
        if s.bee.len() > 24
            || s.bee
                .iter()
                .any(|r| r.len() > 24 || !r.bytes().all(|v| matches!(v, b' ' | b'0'..=b'2')))
        {
            return Err(io::Error::other(
                "world.json scene.bee: use 24x24 or smaller with spaces and 0,1,2",
            ));
        }
        if serde_json::to_value(&p.palette)?
            .as_object()
            .unwrap()
            .values()
            .any(|v| v.as_u64().unwrap() > 0xffffff)
        {
            return Err(io::Error::other("palette requires RGB24 values"));
        }
        let m = &p.materials;
        let has = |id: u8| (id as usize) < m.len();
        if p.plants.as_ref().is_some_and(|p| !p.valid())
            || p.geology.is_some()
            || p.trail.is_some()
            || !(380..=1024).contains(&p.terrain.feature_spacing)
            || !(45..=96).contains(&p.terrain.rise)
            || !(96..=154).contains(&p.terrain.span)
            || p.terrain.prop_chance > 100
            || p.terrain.water > 18
            || !p.climate.valid()
            || !p.population.valid()
            || !(55..=77).contains(&p.terrain.datum)
            || !(40..=120).contains(&p.terrain.relief)
            || !(55..=86).contains(&p.terrain.waterline)
            || p.terrain.max_pool > 40
            || p.terrain.arch_chance as u16 + p.terrain.shelf_chance as u16 > 100
            || !(1..=8).contains(&p.terrain.spring_width)
            || !(1..=5).contains(&p.terrain.crust)
            || p.sprites.iter().any(|s| {
                !(2..=20).contains(&s.stride)
                    || s.palette.iter().any(|p| *p > 0xffffff)
                    || !(6..=32).contains(&s.rows.len())
                    || s.rows.iter().any(|r| {
                        r.len() > 36 || !r.bytes().all(|c| matches!(c, b' ' | b'0'..=b'4'))
                    })
            })
            || !p.guilds.valid()
            || p.version != 2
            || !(1..=12).contains(&p.biomes.len())
        {
            return Err(bad());
        }
        sand_engine::validate_catalog(m, &p.reactions, p.water)?;
        for (i, b) in p.biomes.iter().enumerate() {
            if !name(&b.id)
                || p.biomes[..i].iter().any(|a| a.id == b.id)
                || [b.temperature, b.moisture, b.elevation]
                    .iter()
                    .any(|r| r[0] < 0 || r[1] > 100 || r[0] > r[1])
                || !(1..=500).contains(&b.weight)
                || !(2..=48).contains(&b.depth)
                || !(1..=10).contains(&b.evaporation)
                || [b.horizon, b.near, b.far]
                    .into_iter()
                    .flatten()
                    .any(|c| c > 0xffffff)
                || b.leaf > 0xffffff
                || b.bloom > 0xffffff
                || b.flowers > 100
                || !(35..=150).contains(&b.stature)
                || b.habitat > 100
                || !(1..=2).contains(&b.climb)
                || b.permeability > 100
                || !(5..=90).contains(&b.surface_fraction)
                || b.plants > 100
                || b.pools > 100
                || b.predators > 100
                || [b.top, b.base]
                    .iter()
                    .any(|&v| !has(v) || m[v as usize].motion != Motion::Grain)
            {
                return Err(io::Error::other(format!("Biome {} – check unique uppercase ID, ordered 0–100 climate ranges, grain references, depth 2–48 and RGB colours",b.id)));
            }
        }
        Ok(p)
    }
    pub fn site(&self, seed: u32, x: u64) -> Site {
        let mut f = self.climate.fields(seed, x);
        let rockline = self.geology.as_ref().map_or(0, |g| g.surface(seed, x, f));
        if rockline != 0 {
            let lift = (215. - rockline as f64) / 5.;
            for (v, d) in f.iter_mut().zip([-lift * 0.7, -lift, lift * 1.6]) {
                *v = (*v + d).clamp(0., 100.)
            }
        }
        let mut weights = [0.; 12];
        let mut total = 0.;
        for (i, b) in self.biomes.iter().enumerate() {
            let mut distance = 0.;
            for (v, [lo, hi]) in f.into_iter().zip([b.temperature, b.moisture, b.elevation]) {
                let d = (v - v.clamp(lo as f64, hi as f64)) / self.climate.softness as f64;
                distance += d * d;
            }
            // C1 shoulder around the preferred interval. All biomes retain nonzero support.
            weights[i] = b.weight as f64 / (1. + distance).powi(2);
            total += weights[i]
        }
        let mut site = Site {
            rockline,
            fields: f.map(|v| (100. * v).round() as u16),
            temperature: f[0].round() as u8,
            ..Default::default()
        };
        let mut cumulative = 0.;
        let mut prev = 0;
        for (i, w) in weights[..self.biomes.len()].iter().enumerate() {
            cumulative += w / total;
            let c = (cumulative * 65535.).round() as u16;
            site.weights[i] = c - prev;
            prev = c;
        }
        let mean = |get: fn(&Biome) -> u8| -> u8 {
            let sum = self
                .biomes
                .iter()
                .zip(site.weights)
                .map(|(b, w)| get(b) as u32 * w as u32)
                .sum::<u32>();
            ((sum + 32767) / 65535) as u8
        };
        let rgb = |get: fn(&Biome) -> u32| {
            let mut c = 0;
            for shift in [0u32, 8, 16] {
                let sum = self
                    .biomes
                    .iter()
                    .zip(site.weights)
                    .map(|(b, w)| ((get(b) >> shift) & 255) * w as u32)
                    .sum::<u32>();
                c |= ((sum + 32767) / 65535) << shift;
            }
            c
        };
        let mut tint = 0;
        for shift in [0u32, 8, 16] {
            let sum = self
                .biomes
                .iter()
                .zip(site.weights)
                .map(|(b, w)| {
                    ((self.materials[b.top as usize].palette[0] >> shift) & 255) * w as u32
                })
                .sum::<u32>();
            tint |= ((sum + 32767) / 65535) << shift;
        }
        site.tint = tint;
        site.near = rgb(|b| b.near.unwrap_or(0x526576));
        site.far = rgb(|b| b.far.unwrap_or(0x90888c));
        site.horizon = rgb(|b| b.horizon.unwrap_or(0xffdeac));
        let flora = self.pick(&site, hash(seed ^ 0xf231, x / 15));
        site.top = flora.top;
        site.base = flora.base;
        site.bloom = rgb(|b| b.bloom);
        site.flower = hash(seed ^ 0x8723, x) % 100 < mean(|b| b.flowers) as u32;
        site.stature = mean(|b| b.stature);
        site.depth = mean(|b| b.depth);
        site.wetness = ((mean(|b| b.wetness) as f64 * 0.68 + f[1] * 0.72).round()) as u8;
        site.evaporation = mean(|b| b.evaporation);
        site.pools = mean(|b| b.pools);
        site.plants = mean(|b| b.plants);
        site.predators = mean(|b| b.predators);
        site.habitat = mean(|b| b.habitat);
        site.permeability = mean(|b| b.permeability);
        site.climb = mean(|b| b.climb);
        site.surface_fraction = mean(|b| b.surface_fraction);
        site.leaf = (mean(|b| (b.leaf >> 16) as u8) as u32) << 16
            | (mean(|b| (b.leaf >> 8) as u8) as u32) << 8
            | mean(|b| b.leaf as u8) as u32;
        site
    }
    fn pick(&self, s: &Site, key: u32) -> &Biome {
        let mut ticket = key % 65535;
        for (b, w) in self.biomes.iter().zip(s.weights) {
            if ticket < w as u32 {
                return b;
            }
            ticket -= w as u32;
        }
        &self.biomes[0]
    }
    pub fn soil(&self, s: &Site, seed: u32, g: u64, y: usize, surface: bool) -> u8 {
        // Warp short sediment lenses in global coordinates, independent of chunk order.
        let row = (y as i32 + crate::chunks::noise(seed ^ 0xd118, g, 21, 10) + 6) as u32 / 5;
        let salt = seed ^ row.wrapping_mul(0x7f4a7c15);
        let patch = (g + u64::from(hash(salt, 0) % 19)) / 19;
        let b = self.pick(s, hash(salt, patch));
        if surface {
            b.top
        } else {
            b.base
        }
    }
    pub fn ground(&self, s: &Site, h: usize) -> usize {
        if s.rockline > 0 {
            return s.rockline as usize * h / 400;
        }
        let t = self.terrain;
        let offset = (5000 - s.fields[2] as i32) * t.relief / 10000;
        (h as i32 * t.datum / 100 + offset).clamp(20, h as i32 - 10) as usize
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Terrain {
    pub feature_spacing: u64,
    pub datum: i32,
    pub relief: i32,
    pub waterline: usize,
    pub max_pool: usize,
    pub arch_chance: u8,
    pub shelf_chance: u8,
    pub spring_width: i32,
    pub crust: usize,
    pub rise: i32,
    pub span: i32,
    pub prop_chance: u32,
    pub water: usize,
}
#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sprite {
    pub palette: [u32; 5],
    pub stride: u64,
    pub rows: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Population {
    pub capacity: usize,
    pub residents: usize,
    pub spacing: usize,
    pub immigration_ticks: u64,
    pub search: usize,
    pub seed_chance: u32,
    pub nutrients: u8,
    pub species: crate::species::Species,
}
impl Population {
    fn valid(&self) -> bool {
        self.species.valid()
            && (1..=16).contains(&self.capacity)
            && self.residents <= self.capacity
            && (12..=200).contains(&self.spacing)
            && (50..=10000).contains(&self.immigration_ticks)
            && (40..=2048).contains(&self.search)
            && self.seed_chance <= 100
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Axis {
    salt: u32,
    wavelength: u64,
    center: i32,
    amplitude: u32,
}
impl Axis {
    fn sample(self, seed: u32, x: u64, detail: u32) -> f64 {
        let value = |salt, period| {
            let i = x / period;
            let u = (x % period) as f64 / period as f64;
            let s = u * u * (3. - 2. * u);
            let a = hash(seed ^ self.salt ^ salt, i) as f64;
            let b = hash(seed ^ self.salt ^ salt, i + 1) as f64;
            (a + (b - a) * s) * 2. / u32::MAX as f64 - 1.
        };
        let micro = detail as f64 / 100.;
        self.center as f64
            + self.amplitude as f64
                * ((1. - micro) * value(0, self.wavelength)
                    + micro * value(0x56172, self.wavelength / 3))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Climate {
    temperature: Axis,
    moisture: Axis,
    elevation: Axis,
    cooling: u32,
    basin_gain: u32,
    softness: u32,
    detail: u32,
}
impl Climate {
    fn valid(self) -> bool {
        let axes = [self.temperature, self.moisture, self.elevation];
        axes.iter().enumerate().all(|(i, a)| {
            axes[..i].iter().all(|b| b.salt != a.salt)
                && (260..=4096).contains(&a.wavelength)
                && (0..=100).contains(&a.center)
                && a.amplitude <= 50
        }) && (8..=60).contains(&self.softness)
            && self.detail <= 30
            && self.cooling <= 100
            && self.basin_gain <= 100
    }
    fn fields(self, seed: u32, x: u64) -> [f64; 3] {
        let read = |a: Axis| a.sample(seed, x, self.detail);
        let e = read(self.elevation).clamp(0., 100.);
        let t = read(self.temperature) - (e - 50.) * self.cooling as f64 / 100.;
        let m = read(self.moisture) + (50. - e) * self.basin_gain as f64 / 100.;
        [t.clamp(0., 100.), m.clamp(0., 100.), e]
    }
}
#[test]
fn independent_axes_and_blends() {
    let p = Pack::embedded();
    let patches = [
        include_bytes!("../testdata/examples/climate/temperature.json").as_slice(),
        include_bytes!("../testdata/examples/climate/moisture.json").as_slice(),
        include_bytes!("../testdata/examples/climate/elevation.json").as_slice(),
        include_bytes!("../testdata/examples/climate/heath.json").as_slice(),
    ];
    for (i, bytes) in patches.iter().enumerate() {
        let v = Pack::parse(bytes).unwrap();
        let mut changed = 0;
        let mut mixed = 0;
        for x in 192..1472 {
            let a = p.site(42, x);
            let b = v.site(42, x);
            if i < 2 {
                for j in 0..3 {
                    if j != i {
                        assert_eq!(a.fields[j], b.fields[j])
                    }
                }
            }
            if i == 2 {
                assert!(
                    b.fields[2] >= a.fields[2]
                        && b.fields[0] <= a.fields[0]
                        && b.fields[1] <= a.fields[1]
                )
            }
            if i == 3 {
                assert_eq!(a.fields, b.fields)
            }
            changed += usize::from(a.weights != b.weights && a.habitat != b.habitat);
            mixed += usize::from(b.weights.iter().filter(|&&w| w > 3000).count() > 1)
        }
        assert!(
            changed > 100 && mixed > 20,
            "axis {i}, {changed} affected, {mixed} mixed"
        )
    }
}
#[test]
fn exposure_limits_and_patches() {
    let json = include_bytes!("../testdata/packages/world.json");
    let mut v: serde_json::Value = serde_json::from_slice(json).unwrap();
    for i in [0, 1, 3001] {
        v["reactions"][3]["contact_ticks"] = i.into();
        assert!(Pack::parse(&serde_json::to_vec(&v).unwrap()).is_err())
    }
    let p = Pack::embedded();
    for seed in [42, 3, 985, 11] {
        let mut prev = None;
        let mut switches = 0;
        for x in 0..4096 {
            let site = p.site(seed, x);
            let mat = p.soil(&site, seed, x, 270, true);
            if prev.is_some_and(|v| mat != v) {
                switches += 1
            }
            prev = Some(mat)
        }
        assert!(switches > 0 && switches < 550);
    }
}
#[test]
fn morning_landscapes() {
    let p = Pack::parse(include_bytes!("../testdata/reference-home/core/world.json")).unwrap();
    let mut peak = [0u16; 6];
    for seed in [42, 3, 11, 985, 66, 2] {
        let mut prev = p.site(seed, 0);
        for x in 1..8192 {
            let s = p.site(seed, x);
            assert_eq!(s.weights.iter().map(|&w| w as u32).sum::<u32>(), 65535);
            for (i, v) in peak.iter_mut().enumerate() {
                *v = (*v).max(s.weights[i]);
                assert!(s.weights[i].abs_diff(prev.weights[i]) < 6000);
            }
            assert!(s.depth.abs_diff(prev.depth) <= 3 && s.plants.abs_diff(prev.plants) <= 3);
            if x % 64 == 0 {
                assert_eq!(s, p.site(seed, x));
            }
            prev = s;
        }
    }
    assert!(peak.iter().all(|v| *v > 33000), "{peak:?}");
}
