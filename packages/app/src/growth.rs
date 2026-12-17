// Lazy, age-limited turtle. Prefixes use the same decisions at every age.
use crate::{
    chunks::hash,
    sand::{Basin, Cell},
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plants {
    version: u8,
    species: Vec<Grammar>,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Grammar {
    id: String,
    axiom: String,
    rules: Vec<Choice>,
    angle: u8,
    length: u8,
    iterations: u8,
    moisture: u8,
    spread: u8,
    crown: Option<u8>,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    weight: u8,
    text: String,
}
fn valid(t: &str) -> bool {
    let mut depth = 0;
    for b in t.bytes() {
        match b {
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'F' | b'+' | b'-' | b'L' => (),
            _ => return false,
        }
        if !(0..=3).contains(&depth) {
            return false;
        }
    }
    depth == 0 && t.contains('F') && t.len() <= 48
}
impl Plants {
    pub fn valid(&self) -> bool {
        self.version == 1
            && (1..=8).contains(&self.species.len())
            && self.species.iter().enumerate().all(|(i, g)| {
                (1..=16).contains(&g.id.len())
                    && g.id.bytes().all(|c| c.is_ascii_alphabetic())
                    && !self.species[..i].iter().any(|a| a.id == g.id)
                    && valid(&g.axiom)
                    && (1..=4).contains(&g.iterations)
                    && (1..=8).contains(&g.rules.len())
                    && g.rules.iter().all(|r| r.weight > 0 && valid(&r.text))
                    && (1..=6).contains(&g.length)
                    && (10..=60).contains(&g.angle)
                    && g.crown.is_none_or(|v| (2..=8).contains(&v))
                    && g.moisture <= 100
                    && (5..=100).contains(&g.spread)
            })
    }
    fn choose(&self, seed: u32, wet: u16) -> &Grammar {
        let weight = |g: &Grammar| {
            let d = (wet as f64 / 100. - g.moisture as f64) / g.spread as f64;
            1. / (1. + d * d)
        };
        let mut n =
            seed as f64 / (u32::MAX as f64 + 1.) * self.species.iter().map(weight).sum::<f64>();
        for g in &self.species {
            n -= weight(g);
            if n < 0. {
                return g;
            }
        }
        &self.species[0]
    }
    pub fn draw(&self, b: &Basin, u: usize, leaf: u32, mut dot: impl FnMut(i32, i32, u32)) {
        let seed = hash(b.seed ^ 803, b.origin + u as u64);
        let g = self.choose(seed, b.sites[u].fields[1]);
        let mut turtle = (0f32, b.floor[u] as f32, 0f32, true);
        let mut stack = Vec::with_capacity(16);
        let mut pending = vec![(g.axiom.as_bytes(), g.iterations)];
        let mut steps = 0;
        let budget = (b.plants[u].min(100) as usize * b.sites[u].stature as usize / 65).min(160);
        let paint = |x: i32, y: i32| {
            x >= 0
                && y >= 0
                && x < b.w as i32
                && y < b.h as i32
                && matches!(
                    b.cells[y as usize * b.w + x as usize],
                    Cell::Air | Cell::Gas(_) | Cell::Seed | Cell::Water
                )
        };
        let mut serial = 0;
        while let Some((text, depth)) = pending.pop() {
            let Some((&token, tail)) = text.split_first() else {
                continue;
            };
            if serial >= 512 || steps >= budget {
                break;
            }
            serial += 1;
            pending.push((tail, depth));
            match token {
                b'F' if depth > 0 => {
                    let mut r =
                        hash(seed, serial) % g.rules.iter().map(|r| r.weight as u32).sum::<u32>();
                    for rule in &g.rules {
                        if r < rule.weight as u32 {
                            pending.push((rule.text.as_bytes(), depth - 1));
                            break;
                        }
                        r -= rule.weight as u32;
                    }
                }
                b'[' => {
                    if stack.len() >= 16 {
                        break;
                    }
                    stack.push(turtle)
                }
                b']' => {
                    if let Some(v) = stack.pop() {
                        turtle = v
                    }
                }
                b'+' => turtle.2 += g.angle as f32,
                b'-' => turtle.2 -= g.angle as f32,
                b'F' => {
                    let (dx, dy) = turtle.2.to_radians().sin_cos();
                    for _ in 0..g.length {
                        if steps >= budget {
                            break;
                        }
                        steps += 1;
                        turtle.0 += dx;
                        turtle.1 -= dy;
                        let x = u as i32 + turtle.0.round() as i32;
                        let y = turtle.1.round() as i32;
                        turtle.3 &= paint(x, y);
                        if turtle.3 {
                            dot(x - b.camera as i32, y, b.pack.palette.bark);
                            if paint(x + 1, y) {
                                dot(x + 1 - b.camera as i32, y, leaf)
                            }
                        }
                    }
                }
                b'L' if turtle.3 => {
                    let x = u as i32 + turtle.0.round() as i32;
                    let y = turtle.1.round() as i32;
                    let radius = g.crown.unwrap_or(3) as i32;
                    for dx in -radius..=radius {
                        for dy in -radius..=radius {
                            let d = dx * dx + dy * dy * 2;
                            if d <= radius * radius && paint(x + dx, y + dy) {
                                let fleck =
                                    hash(seed ^ serial as u32, ((dy + 8) * 17 + dx + 8) as u64);
                                if d > radius * radius * 3 / 4 && fleck % 4 == 0 {
                                    continue;
                                }
                                let leaf = if dy > 0 {
                                    crate::dunes::mix(leaf, b.pack.palette.leaf_shadow, 78)
                                } else if dy < 0 && fleck % 3 == 0 {
                                    crate::dunes::mix(leaf, b.pack.palette.leaf_light, 74)
                                } else {
                                    leaf
                                };
                                dot(
                                    x + dx - b.camera as i32,
                                    y + dy,
                                    if b.sites[u].flower && steps > 50 && dx.abs() + dy.abs() < 2 {
                                        b.sites[u].bloom
                                    } else {
                                        leaf
                                    },
                                )
                            }
                        }
                    }
                }
                _ => (),
            }
        }
    }
}
#[test]
fn branches() {
    let mut p: Plants = serde_json::from_slice(include_bytes!("../testdata/packages/plants.json")).unwrap();
    assert!(p.valid());
    let mut b = Basin::native(crate::Layout::WIDE, 42, crate::content::Pack::embedded());
    let x = b.camera + 50;
    b.floor[x] = 100;
    b.plants[x] = 100;
    b.sites[x].stature = 100;
    let run = |p: &Plants, b: &Basin| {
        let mut v = vec![];
        p.draw(b, x, 1, |x, y, c| v.push((x, y, c)));
        v
    };
    let a = run(&p, &b);
    assert!(!a.is_empty() && a.len() < 16000);
    assert_eq!(a, run(&p, &b));
    for y in 35..100 {
        let i = y * b.w + x;
        b.cells[i] = Cell::Water;
        assert!(run(&p, &b) == a);
        b.cells[i] = Cell::Air;
    }
    let original = p.species[0].clone();
    p.species.reverse();
    p.species.truncate(1);
    let c = run(&p, &b);
    p.species[0] = original;
    assert_ne!(c, run(&p, &b));
    b.cells[99 * b.w + x] = Cell::Rock;
    assert!(run(&p, &b).is_empty());
    p.species[0].iterations = 30;
    assert!(!p.valid());
    assert!(!valid("F[+F"));
    assert!(!valid("F]"));
    assert!(!valid("F?"))
}
#[test]
fn offscreen_roots_sleep() {
    let mut b = Basin::native(crate::Layout::WIDE, 7, crate::content::Pack::embedded());
    b.plants[1] = 30;
    b.moisture[1] = 0;
    for _ in 0..20 {
        b.biology()
    }
    assert_eq!(b.plants[1], 30);
}
#[test]
fn five_habits() {
    let p: Plants =
        serde_json::from_slice(include_bytes!("../testdata/reference-home/modules/plants.json")).unwrap();
    assert!(p.valid());
    let mut b = Basin::native(crate::Layout::WIDE, 42, crate::content::Pack::embedded());
    let x = b.camera + 300;
    b.floor[x] = 120;
    b.sites[x].stature = 120;
    let mut shapes = std::collections::BTreeSet::new();
    for g in p.species {
        let plant = Plants {
            version: 1,
            species: vec![g],
        };
        let mut early = vec![];
        let mut mature = vec![];
        b.plants[x] = 7;
        plant.draw(&b, x, 1, |x, y, _| early.push((x, y)));
        b.plants[x] = 95;
        plant.draw(&b, x, 1, |x, y, _| mature.push((x, y)));
        assert!(mature.len() > early.len() && mature.starts_with(&early));
        shapes.insert(mature);
    }
    assert_eq!(shapes.len(), 5)
}
