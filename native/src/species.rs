use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traits {
    pub lifespan: i32,
    pub breeding_interval: i32,
    pub speed: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Species {
    version: u8,
    pub grazer: Traits,
    pub predator: Traits,
}
impl Default for Species {
    fn default() -> Self {
        let grazer = Traits {
            lifespan: 280,
            breeding_interval: 48,
            speed: 1,
        };
        Self {
            version: 1,
            grazer,
            predator: Traits { speed: 2, ..grazer },
        }
    }
}
impl Species {
    pub fn valid(&self) -> bool {
        self.version == 1
            && [self.grazer, self.predator].iter().all(|t| {
                (20..=280).contains(&t.lifespan)
                    && (5..=280).contains(&t.breeding_interval)
                    && (1..=4).contains(&t.speed)
            })
    }
    pub fn get(self, fox: bool) -> Traits {
        if fox {
            self.predator
        } else {
            self.grazer
        }
    }
    pub fn parse(bytes: &[u8]) -> std::io::Result<Self> {
        let s: Self = serde_json::from_slice(bytes)?;
        if !s.valid() {
            return Err(std::io::Error::other(
                "Unsupported species version or trait out of range",
            ));
        }
        Ok(s)
    }
}
