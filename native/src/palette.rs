//! Partial RGB overlays. No world topology or simulation state.
use serde::Deserialize;
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PalettePatch {
    version: u8,
    #[serde(deserialize_with = "unique_colors")]
    colors: std::collections::BTreeMap<String, u32>,
}

fn unique_colors<'de, D>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<String, u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Colors;
    impl<'de> serde::de::Visitor<'de> for Colors {
        type Value = std::collections::BTreeMap<String, u32>;

        fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
            out.write_str("an object of unique named RGB colors")
        }

        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            let mut colors = std::collections::BTreeMap::new();
            while let Some((name, color)) = map.next_entry::<String, u32>()? {
                if colors.contains_key(&name) {
                    return Err(serde::de::Error::custom(format!("duplicate color {name}")));
                }
                colors.insert(name, color);
            }
            Ok(colors)
        }
    }
    deserializer.deserialize_map(Colors)
}

impl PalettePatch {
    pub(crate) fn apply(
        self,
        base: &crate::content::Palette,
    ) -> io::Result<crate::content::Palette> {
        if self.version != 1 || self.colors.is_empty() {
            return Err(io::Error::other(
                "palette needs version 1 and at least one color",
            ));
        }
        let mut data = serde_json::to_value(base)?;
        let colors = data
            .as_object_mut()
            .ok_or_else(|| io::Error::other("palette is not an object"))?;
        for (name, value) in self.colors {
            let slot = colors
                .get_mut(&name)
                .ok_or_else(|| io::Error::other(format!("unknown color {name}")))?;
            if value > 0xffffff {
                return Err(io::Error::other(format!(
                    "{name}: expected RGB24 (0..16777215)"
                )));
            }
            *slot = value.into();
        }
        Ok(serde_json::from_value(data)?)
    }
}
