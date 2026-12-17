//! Versioned, data-only content overlays and bounded demonstration stamps.
use crate::{
    content::{Material, Pack, Rule},
    sand::Basin,
};
use serde::Deserialize;
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Module {
    version: u8,
    materials: Vec<Material>,
    reactions: Vec<Rule>,
    #[serde(default)]
    stage: Option<Stage>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stage {
    stamps: Vec<Stamp>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Stamp {
    material: u8,
    rect: [u16; 4],
}

impl Module {
    pub(crate) fn apply(self, mut pack: Pack) -> io::Result<(Pack, Option<Stage>)> {
        if self.version != 1
            || self.materials.is_empty() && self.reactions.is_empty()
            || pack.materials.len() + self.materials.len() > 32
            || pack.reactions.len() + self.reactions.len() > 64
        {
            return Err(io::Error::other(
                "expected materials v1 and at most 32 materials/64 reactions in the merged pack",
            ));
        }
        let mut triggers = std::collections::BTreeSet::new();
        triggers.extend(
            pack.reactions
                .iter()
                .map(|r| (r.input, r.contact, r.threshold)),
        );
        for rule in &self.reactions {
            if !triggers.insert((rule.input, rule.contact, rule.threshold)) {
                return Err(io::Error::other("duplicate reaction trigger"));
            }
        }
        pack.materials.extend(self.materials);
        pack.reactions.extend(self.reactions);
        let pack = pack.validate()?;
        if let Some(stage) = &self.stage {
            stage.validate(&pack)?;
        }
        Ok((pack, self.stage))
    }
}

impl Stage {
    fn validate(&self, pack: &Pack) -> io::Result<()> {
        let mut cells = 0u32;
        if self.stamps.is_empty() || self.stamps.len() > 64 {
            return Err(io::Error::other("material stage needs 1..64 rectangles"));
        }
        for s in &self.stamps {
            let [x, y, w, h] = s.rect.map(u32::from);
            if w == 0
                || h == 0
                || x + w > 1280
                || y + h > 400
                || s.material as usize >= pack.materials.len()
            {
                return Err(io::Error::other(
                    "invalid material stage rectangle or material ID",
                ));
            }
            cells += w * h;
            if cells > 32_768 {
                return Err(io::Error::other("material stage exceeds 32768 cells"));
            }
        }
        Ok(())
    }

    pub(crate) fn place(&self, world: &mut Basin) {
        for s in &self.stamps {
            let [x, y, w, h] = s.rect.map(usize::from);
            let material = world.element(s.material);
            for row in y..y + h {
                for col in x..x + w {
                    world.insert(world.camera + col, row, material);
                }
            }
        }
    }
}
