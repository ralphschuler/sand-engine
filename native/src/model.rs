use crate::species::Species;
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, Debug, PartialEq)]
pub struct Beast {
    pub x: i32,
    pub row: i32,
    pub fox: bool,
    pub age: i32,
    pub food: i32,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
pub struct World {
    #[serde(default)]
    pub species: Species,
    pub seed: u32,
    pub tick: u64,
    pub plants: [[i32; 10]; 3],
    pub animals: Vec<Beast>,
}
fn random(s: &mut u32, n: u32) -> i32 {
    *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*s >> 8) % n) as i32
}
impl World {
    pub fn new() -> Self {
        let mut w = Self {
            seed: 42,
            species: Species::default(),
            tick: 0,
            plants: [[0; 10]; 3],
            animals: vec![],
        };
        for row in &mut w.plants {
            for p in row {
                *p = random(&mut w.seed, 70)
            }
        }
        for i in 0..8 {
            w.spawn(i % 3, i == 7, random_position(i))
        }
        w
    }
    fn spawn(&mut self, row: i32, fox: bool, x: i32) {
        self.animals.push(Beast {
            x,
            row,
            fox,
            age: 0,
            food: 90,
        })
    }
    pub fn step(&mut self, weather: usize) {
        self.tick += 1;
        for row in &mut self.plants {
            for p in row {
                *p += match weather {
                    1 | 4 => 2,
                    3 if self.tick.is_multiple_of(2) => 0,
                    _ => 1,
                };
                if *p > 100 {
                    *p = -random(&mut self.seed, 18)
                }
            }
        }
        let n = self.animals.len();
        for i in 0..n {
            let mut a = self.animals[i];
            if a.food <= 0 {
                continue;
            }
            a.age += 1;
            a.food -= 1;
            let row = &mut self.plants[a.row as usize];
            let target = if a.fox {
                self.animals
                    .iter()
                    .filter(|b| !b.fox && b.row == a.row && b.food > 0)
                    .map(|b| b.x)
                    .min_by_key(|x| (x - a.x).abs())
            } else {
                (0..10)
                    .filter(|&j| row[j] > 32)
                    .map(|j| 5 + j as i32 * 10)
                    .min_by_key(|x| (x - a.x).abs())
            };
            let dx = if a.food < 75 {
                target
                    .map(|x| (x - a.x).signum())
                    .unwrap_or(random(&mut self.seed, 3) - 1)
            } else {
                random(&mut self.seed, 3) - 1
            };
            a.x = (a.x + dx * self.species.get(a.fox).speed).clamp(4, 95);
            if a.food < 75 {
                if a.fox {
                    if let Some(b) = self
                        .animals
                        .iter_mut()
                        .find(|b| !b.fox && b.row == a.row && b.food > 0 && (b.x - a.x).abs() < 4)
                    {
                        b.food = 0;
                        a.food += 65
                    }
                } else {
                    let p = &mut row[a.x as usize / 10];
                    if *p > 32 {
                        *p = 2;
                        a.food += 35
                    }
                }
            }
            if a.age % self.species.get(a.fox).breeding_interval == 0
                && a.food > 75
                && self.animals.len() < 15
                && (!a.fox || self.animals.iter().filter(|b| b.fox).count() < 2)
            {
                a.food -= 35;
                self.spawn(a.row, a.fox, a.x)
            }
            self.animals[i] = a;
        }
        self.animals
            .retain(|a| a.age < self.species.get(a.fox).lifespan && a.food > 0);
        if self.tick.is_multiple_of(36) && self.animals.len() < 15 {
            let fox = !self.animals.iter().any(|b| b.fox);
            self.spawn((self.tick / 36 % 3) as i32, fox, 5)
        }
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let w: Self = serde_json::from_slice(bytes).ok()?;
        (w.species.valid()
            && w.tick < u64::MAX / 2
            && w.animals.len() <= 15
            && w.plants.iter().flatten().all(|p| (-18..=100).contains(p))
            && w.animals.iter().all(|a| {
                (0..3).contains(&a.row)
                    && (0..100).contains(&a.x)
                    && (0..280).contains(&a.age)
                    && (1..150).contains(&a.food)
            }))
        .then_some(w)
    }
}
fn random_position(i: i32) -> i32 {
    (17 + i * 37) % 90 + 5
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hares_breed_and_expire() {
        let mut w = World::new();
        w.species = Species::parse(include_bytes!("../testdata/fixtures/hares.json")).unwrap();
        w.animals.truncate(1);
        w.animals[0].age = 31;
        w.step(0);
        assert_eq!(w.animals.len(), 2);
        assert_eq!(w.animals[1].age, 0);
        w.animals[0].age = 199;
        w.step(0);
        assert_eq!(w.animals.len(), 1);
        assert_eq!(World::decode(&serde_json::to_vec(&w).unwrap()).unwrap(), w);
        w.species.grazer.breeding_interval = 0;
        let bytes = serde_json::to_vec(&w).unwrap();
        assert!(World::decode(&bytes).is_none());
        assert!(Species::parse(&serde_json::to_vec(&w.species).unwrap()).is_err())
    }
    #[test]
    fn feeding_and_predation() {
        let mut w = World::new();
        w.animals.clear();
        w.spawn(0, false, 15);
        w.animals[0].food = 50;
        w.plants[0][1] = 60;
        w.step(1);
        assert_eq!(w.plants[0][1], 2);
        assert_eq!(w.animals[0].food, 84);
        w.spawn(0, true, 15);
        w.animals[1].food = 50;
        w.step(0);
        assert_eq!(w.animals.len(), 1);
        assert!(w.animals[0].fox);
        assert_eq!(w.animals[0].food, 114)
    }
    #[test]
    fn old_save_defaults() {
        let mut v = serde_json::to_value(World::new()).unwrap();
        v.as_object_mut().unwrap().remove("species");
        assert_eq!(
            World::decode(&serde_json::to_vec(&v).unwrap()).unwrap(),
            World::new()
        )
    }
}
