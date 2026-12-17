// The host owns all I/O. Packages are bounded records, never executable code.
use crate::{
    calendar::Festival,
    content::Pack,
    package_source::{entries, read},
    palette::PalettePatch,
};
use serde::Deserialize;
#[cfg(test)]
use std::fs;
use std::{collections::BTreeSet, io, path::Path};
fn bad() -> io::Error {
    io::Error::other("Invalid package, dependency, capability or resource")
}
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd)]
#[serde(rename_all = "snake_case")]
enum Cap {
    World,
    LocalTime,
    OpenMeteo,
    AnnualPixels,
    TerrainDepth,
    Geology,
    Plants,
    Seasons,
    TouchMenu,
    Palette,
    Materials,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    id: String,
    capability: Cap,
    enabled: bool,
    data: Option<String>,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    optional: Vec<String>,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Seasons {
    version: u8,
    peak_day: u16,
    amplitude: u8,
}
impl Seasons {
    pub fn effect(self, day: u16) -> i8 {
        (self.amplitude as f64
            * ((day as f64 - self.peak_day as f64) * std::f64::consts::TAU / 365.25).cos())
        .round() as i8
    }
}
pub struct Host {
    pub menu: Option<Vec<u8>>,
    pub(crate) stage: Option<crate::materials::Stage>,
    pub seasons: Option<Seasons>,
    pub world: Pack,
    pub clock: Option<bool>,
    pub weather: Option<bool>,
    pub festival: Option<Festival>,
    pub enabled: bool,
    pub order: Vec<String>,
}

fn id(s: &str) -> bool {
    s.len() <= 48
        && s.contains('.')
        && s.split('.').all(|t| {
            !t.is_empty()
                && t.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
}
#[cfg(test)]
fn bundled() -> Vec<Vec<u8>> {
    vec![
        include_bytes!("../testdata/packages/core.plugin.json").to_vec(),
        include_bytes!("../testdata/packages/weather.plugin.json").to_vec(),
        include_bytes!("../testdata/packages/clock.plugin.json").to_vec(),
        include_bytes!("../testdata/packages/newyear.plugin.json").to_vec(),
    ]
}
impl Host {
    #[cfg(test)]
    pub fn home(root: &Path) -> io::Result<Self> {
        Self::installed(&crate::package_source::Home::new(root, None)?)
    }

    pub fn installed(home: &crate::package_source::Home) -> io::Result<Self> {
        let mut files = std::collections::BTreeMap::new();
        let mut list = vec![];
        for dir in ["core", "modules"] {
            for name in home.names(dir)? {
                if name.ends_with(".plugin.json") {
                    let bytes = home.resource(dir, &name)?;
                    let manifest: Manifest = serde_json::from_slice(&bytes)
                        .map_err(|e| io::Error::other(format!("{dir}/{name} – {e}")))?;
                    if matches!(manifest.capability, Cap::World | Cap::TouchMenu) != (dir == "core")
                        && !matches!(manifest.capability, Cap::LocalTime)
                    {
                        return Err(bad());
                    }
                    if let Some(file) = manifest.data {
                        if files
                            .insert(file.clone(), home.resource(dir, &file)?)
                            .is_some()
                        {
                            return Err(bad());
                        }
                    }
                    list.push(bytes)
                }
            }
        }
        let h = Self::parse(list, |file| files.get(file).cloned().ok_or_else(bad))
            .map_err(|e| io::Error::other(format!("mod content – {e}")))?;
        if h.menu.is_none() {
            return Err(io::Error::other("core – enable one touch_menu manifest"));
        }
        Ok(h)
    }
    pub fn load() -> io::Result<Self> {
        if let Some(root) = std::env::var_os("SANDCLOCK_PACKAGES") {
            let dir = Path::new(&root);
            let mut list = vec![];
            for name in entries(dir)? {
                if name.ends_with(".plugin.json") {
                    list.push(read(dir, &name)?)
                }
            }
            Self::parse(list, |name| read(dir, name))
        } else {
            let h = Self {
                world: Pack::load()?,
                menu: None,
                stage: None,
                seasons: None,
                clock: None,
                weather: None,
                festival: None,
                enabled: false,
                order: vec![],
            };
            Ok(h)
        }
    }
    fn parse(list: Vec<Vec<u8>>, data: impl Fn(&str) -> io::Result<Vec<u8>>) -> io::Result<Self> {
        let mut manifests = vec![];
        let mut ids = BTreeSet::new();
        let mut caps = BTreeSet::new();
        for bytes in list {
            if bytes.len() > 4096 {
                return Err(bad());
            }
            let m: Manifest = serde_json::from_slice(&bytes)?;
            if m.version != 1
                || !id(&m.id)
                || !ids.insert(m.id.clone())
                || !caps.insert(m.capability)
                || m.requires.len() + m.optional.len() > 8
            {
                return Err(bad());
            }
            manifests.push(m)
        }
        manifests.sort_by(|a, b| a.id.cmp(&b.id));
        let mut order = vec![];
        let mut world = None;
        let mut menu = None;
        let mut plants = None;
        let mut seasons = None;
        let mut geology = None;
        let mut palette = None;
        let mut materials = None;
        let mut trail = None;
        let mut clock = None;
        let mut weather = None;
        let mut festival = None;
        let mut enabled = false;
        for m in &manifests {
            let mut seen = BTreeSet::new();
            if m.requires
                .iter()
                .chain(&m.optional)
                .any(|s| !id(s) || !seen.insert(s))
                || m.requires.iter().any(|d| !ids.contains(d))
            {
                return Err(bad());
            }
        }
        while !manifests.is_empty() {
            let i = manifests
                .iter()
                .position(|m| {
                    m.requires
                        .iter()
                        .chain(&m.optional)
                        .all(|d| !ids.contains(d) || order.contains(d))
                })
                .ok_or_else(bad)?;
            let m = manifests.remove(i);
            order.push(m.id);
            let resource = || data(m.data.as_deref().ok_or_else(bad)?);
            match m.capability {
                Cap::Materials => {
                    let name = m.data.clone().ok_or_else(bad)?;
                    materials = Some((name, resource()?, m.enabled));
                }
                Cap::Palette => {
                    let name = m.data.clone().ok_or_else(bad)?;
                    let bytes = resource()?;
                    palette = Some((name, bytes, m.enabled));
                }
                Cap::Geology => {
                    geology = Some((m.data.clone().ok_or_else(bad)?, resource()?, m.enabled))
                }
                Cap::World if m.enabled => {
                    world = Some(
                        Pack::parse(&resource()?)
                            .map_err(|e| io::Error::other(format!("World JSON – {e}")))?,
                    )
                }
                Cap::LocalTime if m.data.is_none() => clock = Some(m.enabled),
                Cap::OpenMeteo if m.data.is_none() => weather = Some(m.enabled),
                Cap::TouchMenu if m.enabled => menu = Some(resource()?),
                Cap::Plants => {
                    let p: crate::growth::Plants = serde_json::from_slice(&resource()?)?;
                    if !p.valid() {
                        return Err(io::Error::other("Plant grammar invalid. Check bracket pairs, F tokens, angle 10–60, length 1–6, iterations 1–4."));
                    }
                    if m.enabled {
                        plants = Some(p)
                    }
                }
                Cap::Seasons => {
                    let s: Seasons = serde_json::from_slice(&resource()?)?;
                    if s.version != 1 || s.amplitude > 24 || !(1..=366).contains(&s.peak_day) {
                        return Err(bad());
                    }
                    if m.enabled {
                        seasons = Some(s)
                    }
                }
                Cap::TerrainDepth => {
                    let t: crate::trail::Trail = serde_json::from_slice(&resource()?)?;
                    if !t.valid() {
                        return Err(bad());
                    }
                    if m.enabled {
                        trail = Some(t)
                    }
                }
                Cap::AnnualPixels => {
                    let f = Festival::parse(&resource()?)?;
                    festival = Some(f);
                    enabled = m.enabled
                }
                _ => return Err(bad()),
            }
        }
        let mut w = world.ok_or_else(bad)?;
        let mut stage = None;
        if let Some((name, bytes, enabled)) = materials {
            let candidate = (|| -> io::Result<_> {
                let module = serde_json::from_slice::<crate::materials::Module>(&bytes)?;
                module.apply(w.clone())
            })()
            .map_err(|e| io::Error::other(format!("{name} – {e}")))?;
            if enabled {
                (w, stage) = candidate;
            }
        }
        Ok(Self {
            menu,
            stage,
            seasons,
            world: {
                w.trail = trail;
                if let Some((name, bytes, enabled)) = palette {
                    let colors = (|| -> io::Result<_> {
                        let patch = serde_json::from_slice::<PalettePatch>(&bytes)?;
                        patch.apply(&w.palette)
                    })()
                    .map_err(|e| io::Error::other(format!("{name} – {e}")))?;
                    if enabled {
                        w.palette = colors;
                    }
                }
                if let Some((name, data, on)) = geology {
                    let g = crate::geology::Geology::parse(&name, &data, &w)?;
                    if on {
                        w.geology = Some(g)
                    }
                }
                if plants.is_some() {
                    w.plants = plants;
                }
                w
            },
            clock,
            weather,
            festival,
            enabled,
            order,
        })
    }
}
#[cfg(test)]
fn embedded(name: &str) -> io::Result<Vec<u8>> {
    match name {
        "world.json" => Ok(include_bytes!("../testdata/packages/world.json").to_vec()),
        "festival.json" => Ok(include_bytes!("../testdata/packages/festival.json").to_vec()),
        _ => Err(bad()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loading() {
        let mut a = bundled();
        a.reverse();
        let h = Host::parse(a.clone(), embedded).unwrap();
        assert_eq!(h.order, Host::parse(bundled(), embedded).unwrap().order);
        a.push(a[0].clone());
        assert!(Host::parse(a, embedded).is_err());
        let mut a = bundled();
        a.remove(0);
        assert!(Host::parse(a, embedded).is_err());
        assert!(Host::parse(vec![b"bad".to_vec()], embedded).is_err());
        assert!(Host::parse(bundled(), |_| Err(bad())).is_err());
        assert!(read(Path::new("testdata/packages"), "../Cargo.json").is_err());
        let mut a = bundled();
        a.remove(2);
        assert!(Host::parse(a, embedded).unwrap().clock.is_none());
    }
}

#[test]
fn home_profiles() {
    let root = Path::new("testdata/reference-home");
    let h = Host::home(root).unwrap();
    assert!(h.world.plants.is_some());
    assert_eq!(h.weather, Some(false));
    let s = h.seasons.unwrap();
    assert_eq!(s.effect(172), 12);
    assert_eq!(s.effect(355), -12);
    assert_eq!(crate::calendar::preview(101).ordinal(), 1);
    assert!(read(root, "../plants.json").is_err());
    let dir = std::env::temp_dir().join(format!("sc-home-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let core = dir.join("core");
    fs::create_dir(&core).unwrap();
    for f in fs::read_dir(root.join("core")).unwrap() {
        let f = f.unwrap();
        fs::copy(f.path(), core.join(f.file_name())).unwrap();
    }
    let plain = Host::home(&dir).unwrap();
    assert!(plain.world.plants.is_none() && plain.weather.is_none());
    let modules = dir.join("modules");
    fs::create_dir(&modules).unwrap();
    for n in ["plants.plugin.json", "plants.json"] {
        fs::copy(root.join("modules").join(n), modules.join(n)).unwrap();
    }
    assert!(Host::home(&dir).unwrap().world.plants.is_some());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("plants.json", modules.join("evil.plugin.json")).unwrap();
        assert!(Host::home(&dir).is_err());
    }
    fs::remove_dir_all(dir).unwrap()
}
