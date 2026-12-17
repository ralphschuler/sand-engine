//! Optional JSON pack linker. Names are resolved once; the hot loop sees only compact slots.
use crate::{Catalog, Material, Motion, Rule};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    version: u8,
    id: String,
    #[serde(default)]
    materials: Vec<NamedMaterial>,
    #[serde(default)]
    reactions: Vec<NamedRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedMaterial {
    key: String,
    motion: Motion,
    density: u8,
    palette: Vec<u32>,
    #[serde(default)]
    heat: u8,
    #[serde(default)]
    fuel: u8,
    expires: Option<String>,
    emits: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedRule {
    input: String,
    contact: Option<String>,
    #[serde(default)]
    contact_ticks: Option<u16>,
    #[serde(default)]
    dry_loss: u8,
    threshold: Option<u8>,
    output: String,
}

pub struct LinkedCatalog {
    catalog: Catalog,
    names: Vec<String>,
    by_name: BTreeMap<String, u8>,
}

impl LinkedCatalog {
    pub fn slot(&self, name: &str) -> Option<u8> {
        self.by_name.get(name).copied()
    }

    pub fn slot_names(&self) -> &[String] {
        &self.names
    }

    /// Reject a snapshot with different meanings for any numeric slot.
    /// This does not migrate or validate a snapshot's other data.
    pub fn verify_slots(&self, expected: &[String]) -> io::Result<()> {
        if self.names == expected {
            Ok(())
        } else {
            Err(io::Error::other(
                "material slot mapping changed; use a fresh grid or explicitly migrate the save",
            ))
        }
    }

    pub fn into_catalog(self) -> Catalog {
        self.catalog
    }
}

fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'_')
}

/// Link up to 16 independently authored version-1 JSON packages against a base catalog.
/// References are local keys or `package:key`; the legacy base is named `base`.
/// Discovery order does not change physical slots. Adding packages can change slots,
/// which is why an embedding app should persist and verify the complete mapping.
pub fn link_packages(base: &Catalog, documents: &[&[u8]]) -> io::Result<LinkedCatalog> {
    base.validate()?;
    if documents.len() > 16 {
        return Err(io::Error::other("at most 16 material packages"));
    }
    let mut packages = BTreeMap::new();
    for doc in documents {
        if doc.len() > 65536 {
            return Err(io::Error::other("package JSON exceeds 64 KiB"));
        }
        let pack: Package = serde_json::from_slice(doc)?;
        if pack.version != 1
            || !label(&pack.id)
            || pack.id == "base"
            || packages.contains_key(&pack.id)
        {
            return Err(io::Error::other(format!(
                "invalid or duplicate package ID {}",
                pack.id
            )));
        }
        packages.insert(pack.id.clone(), pack);
    }

    let mut additions = BTreeMap::new();
    for (id, p) in &packages {
        for m in &p.materials {
            if !label(&m.key) || additions.insert((id.as_str(), m.key.as_str()), m).is_some() {
                return Err(io::Error::other(format!(
                    "invalid or duplicate material {id}:{}",
                    m.key
                )));
            }
        }
    }
    if base.materials.len() + additions.len() > 32 {
        return Err(io::Error::other(
            "linked material catalog exceeds 32 entries",
        ));
    }
    let names: Vec<_> = base
        .materials
        .iter()
        .map(|m| format!("base:{}", m.name.to_ascii_lowercase()))
        .chain(additions.keys().map(|(ns, key)| format!("{ns}:{key}")))
        .collect();
    let by_name: BTreeMap<String, u8> = names
        .iter()
        .enumerate()
        .map(|(slot, n)| (n.clone(), slot as u8))
        .collect();
    let resolve = |ns: &str, reference: &str| {
        let q = if reference.contains(':') {
            reference.to_owned()
        } else {
            format!("{ns}:{reference}")
        };
        by_name
            .get(&q)
            .copied()
            .ok_or_else(|| io::Error::other(format!("unknown material {q}")))
    };
    let mut catalog = base.clone();
    // Legacy rendering labels are uppercase and short. Public names stay in the
    // slot map; the aliases keep the numeric-core format stable and collision-free.
    let mut names_used: BTreeSet<_> = base.materials.iter().map(|m| m.name.clone()).collect();
    let mut aliases = (0..676).map(|k| {
        format!(
            "MOD{}{}",
            char::from(b'A' + (k / 26) as u8),
            char::from(b'A' + (k % 26) as u8)
        )
    });
    for ((ns, key), m) in additions {
        let id = resolve(ns, key)?;
        let name = aliases
            .find(|alias| names_used.insert(alias.clone()))
            .ok_or_else(|| io::Error::other("no internal material name available"))?;
        catalog.materials.push(Material {
            id,
            name,
            motion: m.motion,
            density: m.density,
            palette: m.palette.clone(),
            heat: m.heat,
            fuel: m.fuel,
            expires: m.expires.as_deref().map(|q| resolve(ns, q)).transpose()?,
            emits: m.emits.as_deref().map(|q| resolve(ns, q)).transpose()?,
        });
    }
    let mut seen: BTreeSet<_> = catalog
        .reactions
        .iter()
        .map(|r| (r.input, r.contact, r.threshold))
        .collect();
    for (ns, pack) in packages {
        for r in pack.reactions {
            let rule = Rule {
                input: resolve(&ns, &r.input)?,
                contact: r.contact.as_deref().map(|q| resolve(&ns, q)).transpose()?,
                output: resolve(&ns, &r.output)?,
                contact_ticks: r.contact_ticks,
                dry_loss: r.dry_loss,
                threshold: r.threshold,
            };
            if !seen.insert((rule.input, rule.contact, rule.threshold)) {
                return Err(io::Error::other(format!(
                    "duplicate reaction trigger in {ns}"
                )));
            }
            catalog.reactions.push(rule);
        }
    }
    catalog.validate()?;
    Ok(LinkedCatalog {
        catalog,
        names,
        by_name,
    })
}
