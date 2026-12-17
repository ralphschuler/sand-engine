const FONT: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 16, 30, 1, 1, 30],
    [14, 16, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 1, 14],
];
use crate::sand::{Basin, Cell::*};
pub(crate) fn mix(a: u32, b: u32, n: u32) -> u32 {
    let mut c = 0;
    for shift in [0, 8, 16] {
        c |= ((((a >> shift) & 255) * (256 - n) + ((b >> shift) & 255) * n) >> 8) << shift
    }
    c
}
#[cfg(test)]
pub fn draw(s: &Basin, time: usize, weather: usize) -> Vec<u32> {
    let (w, h) = (s.w, s.h);
    let mut image = vec![0; w * h];
    let phase = (time + 360) % 720;
    let day = (360..1080).contains(&time);
    let light = ((720 - time.abs_diff(720)).saturating_sub(300) * 2).min(256) as u32;
    let sky = mix(0x101833, 0x236f96, light);
    let base = mix(0xbb6880, 0xffdc99, light);
    let sx = phase * w / 720;
    let sy = h / 2 - phase.min(720 - phase) * h / 1080;
    let wet = matches!(weather, 1 | 4);
    for y in 0..h {
        let mut color = mix(sky, base, (y * 390 / h).min(256) as u32);
        if wet {
            color = mix(color, 0x30374e, if weather == 4 { 190 } else { 110 })
        }
        for x in 0..w {
            let mut c = color;
            if !day && (x * 67 + y * 83) % 389 == 0 {
                c = 0xffecd4
            }
            let d = x.abs_diff(sx).pow(2) + y.abs_diff(sy).pow(2);
            if d < 110
                && (day || x.abs_diff(sx + 4).pow(2) + y.abs_diff(sy.saturating_sub(3)).pow(2) > 87)
            {
                c = 0xffefa8
            }
            let density = s.sky.density(x, y);
            if density > 45 {
                let body = if wet {
                    0x778698
                } else {
                    mix(0x454161, 0xffebce, light)
                };
                let shade = if wet {
                    0x435268
                } else {
                    mix(0x302948, 0xe3baa0, light)
                };
                let cloud = if s.sky.density(x, y + 4) < density / 2 {
                    shade
                } else {
                    body
                };
                c = mix(c, cloud, ((density as u32 / 150 + 1) * 42).min(240));
            }
            for layer in 0..2 {
                let r = (x + layer * 71 + s.seed as usize % 93) % (93 + layer * 28);
                let ridge = h * (34 + layer * 10) / 100
                    + r.abs_diff(46 + 14 * layer) / 3
                    + (x * 13 % 5) / 2;
                if y >= ridge {
                    c = mix(0x202442, [0xa96d66, 0x824e50][layer], light)
                }
            }
            image[y * w + x] = c
        }
    }
    let mut dot = |x: i32, y: i32, c: u32| {
        if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
            image[y as usize * w + x as usize] = c
        }
    };
    for x in 0..w {
        let y = s.floor[x] as i32;
        let height = s.plants[x] as i32 / 6;
        let sway = if weather == 2 { 3 } else { 0 };
        for k in 0..height {
            let a = x as i32 + sway * k / 12;
            dot(a, y - k - 1, 0x466737);
            if k % 3 == 1 {
                for j in 1..=3 {
                    dot(
                        a + j * (k / 3 % 2 * 2 - 1),
                        y - k - 1 - j / 2,
                        if s.moisture[x] > 20 {
                            0x94c963
                        } else {
                            0xb9934b
                        },
                    )
                }
            }
        }
        if height > 10 {
            for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0), (0, 0)] {
                dot(
                    x as i32 + dx + sway * height / 12,
                    y - height + dy,
                    if dx == dy { 0xffd75a } else { 0xff785d },
                )
            }
        }
    }
    for a in &s.animals {
        let sprite = if a.fox {
            [
                "      x x",
                "x     xxx",
                " xx  xxxo",
                "  xxxxxxx",
                "  x   x  ",
            ]
        } else {
            [
                "    x x  ",
                "    x x  ",
                "  xxxxo  ",
                " xxxxxx  ",
                "  x  x   ",
            ]
        };
        for (j, row) in sprite.iter().enumerate() {
            for (i, c) in row.bytes().enumerate() {
                if c != 32 {
                    dot(
                        a.x as i32 + (i as i32 - 4) * a.dir,
                        s.floor[a.x] as i32 + j as i32 - 5,
                        if c == 111 {
                            0x18202d
                        } else if a.fox {
                            0xff6524
                        } else {
                            0xfff1de
                        },
                    )
                }
            }
        }
    }
    for (i, cell) in s.cells.iter().enumerate() {
        let x = i % w;
        let y = i / w;
        image[i] = match *cell {
            Air | Body(_) | Gas(_) => continue,
            Rock => [0x452c38, 0x59323a, 0x66383a, 0x774039][(y / 5 + x / 37) % 4],
            Sand(k) => {
                let c = [0xffcd74, 0xe68c47, 0xf5ab51, 0xffdb94][k as usize];
                if y < s.floor[x] {
                    c
                } else {
                    mix(
                        c,
                        0x5e3b37,
                        (s.moisture[x] as u32 / 3 + ((x * 31 + y * 11) % 4) as u32 * 12).min(170),
                    )
                }
            }
            Seed => 0xd6f664,
            Water => {
                if y >= s.floor[x].saturating_sub(s.depth[x]) {
                    if y == s.floor[x] - s.depth[x] {
                        0x97e9f9
                    } else {
                        0x248abb
                    }
                } else if weather == 3 {
                    0xffffff
                } else {
                    0x84d8ff
                }
            }
        }
    }
    if weather == 5 {
        for p in &mut image {
            *p = mix(*p, 0xc0ced9, 100)
        }
    }
    image
}
pub fn clock(image: &mut [u32], w: usize, time: usize) {
    for shadow in [true, false] {
        for (k, d) in [time / 600, time / 60 % 10, 10, time % 60 / 10, time % 10]
            .into_iter()
            .enumerate()
        {
            for y in 0..14 {
                for x in 0..10 {
                    let on = if d == 10 {
                        x < 2 && matches!(y / 2, 2 | 4)
                    } else {
                        FONT[d][y / 2] & (16 >> (x / 2)) != 0
                    };
                    if on {
                        let i = (7 + y) * w + 8 + [0, 12, 24, 28, 40][k] + x;
                        if shadow {
                            for j in [i - 1, i + 1, i - w, i + w, i + w + 1, i + 2 * w] {
                                image[j] = 0x182439
                            }
                        } else {
                            image[i] = 0xfff2d9
                        }
                    }
                }
            }
        }
    }
}

// Native scene pass. Each output sample addresses a distinct lattice cell.
pub fn native(s: &Basin, time: usize, weather: usize) -> Vec<u32> {
    use crate::chunks::{hash, noise};
    let (w, h) = (s.view + 2, s.h);
    let scene = &s.pack.scene;
    let colors = &s.pack.palette;
    let camera = s.camera - 1;
    let stone = s.pack.geology.as_ref().map(|g| g.palette());
    let fold: Vec<_> = (camera..camera + w)
        .map(|u| {
            let x = s.origin + u as u64;
            noise(s.seed ^ 88, x, 145, 38) + noise(s.seed ^ 71, x, 35, 7)
                - s.sites[u].rockline as i32 / 4
        })
        .collect();
    let mut image = vec![0; w * h];
    let phase = (time + 360) % 720;
    let day = (360..1080).contains(&time);
    let light = ((720 - time.abs_diff(720)).saturating_sub(300) * 2).min(256) as u32;
    let light = light
        .saturating_add_signed(i32::from(s.season) * 2)
        .min(256);
    let wet = matches!(weather, 1 | 4);
    let sky = mix(
        colors.night,
        if wet { colors.rain_sky } else { colors.sky },
        light,
    );
    let base = mix(
        colors.dusk,
        if wet {
            colors.rain_horizon
        } else {
            colors.horizon
        },
        light,
    );
    let sx = phase * w / 720;
    let sy = h / 2 - phase.min(720 - phase) * h / 1080;
    let mut ridges = Vec::with_capacity(w);
    for x in 0..w {
        let gx = s.origin + (x + camera) as u64;
        let site = s.sites[x + camera];
        let rise = (site.fields[2] as i32 - 5000) / 90;
        let relief = |bands: &[[u32; 2]], salt: u32| {
            bands
                .iter()
                .enumerate()
                .map(|(i, [period, range])| {
                    noise(
                        s.seed ^ salt ^ (i as u32).wrapping_mul(981),
                        gx,
                        *period as u64,
                        *range,
                    )
                })
                .sum::<i32>()
        };
        let a = h as i32 * scene.far_height as i32 / 100 - rise + relief(&scene.far_noise, 230);
        let b =
            h as i32 * scene.near_height as i32 / 100 - rise / 2 + relief(&scene.near_noise, 35);
        let horizon = mix(base, site.horizon, if wet { light / 5 } else { light });
        let far = mix(colors.far_night, site.far, light);
        let near = mix(colors.near_night, site.near, light);
        ridges.push((a, b, horizon, far, near))
    }
    for y in 0..h {
        let amount = (y * 400 / h).min(256) as u32;
        let color = mix(sky, base, amount);
        let row = &mut image[y * w..(y + 1) * w];
        for (x, p) in row.iter_mut().enumerate() {
            let u = x + camera;
            let gx = (s.origin + u as u64) as usize;
            let grain = hash(s.seed, (gx as u64).wrapping_mul(65537) + y as u64);
            *p = match s.cells[y * s.w + u] {
                Air => {
                    let (a, b, horizon, far, near) = ridges[x];
                    if stone.is_some() && y * 400 / h > s.sites[u].rockline as usize {
                        mix(
                            colors.cave_dark,
                            colors.cave_light,
                            grain % 28 + (y * 400 / h % 80) as u32,
                        )
                    } else if y > s.floor[u] {
                        mix(colors.shadow, colors.cavity, grain % 60)
                    } else if y as i32 >= b {
                        near
                    } else if y as i32 >= a {
                        far
                    } else {
                        let mut c = mix(sky, horizon, amount);
                        if !day && grain % scene.stars_every == 0 {
                            c = colors.stars
                        }
                        let d = x.abs_diff(sx).pow(2) + y.abs_diff(sy).pow(2);
                        if d < (scene.sun_radius as usize).pow(2)
                            && (day
                                || x.abs_diff(sx + 18).pow(2)
                                    + y.abs_diff(sy.saturating_sub(10)).pow(2)
                                    > (scene.sun_radius as usize).pow(2) * 5 / 6)
                        {
                            c = colors.sun
                        }
                        let density = s
                            .sky
                            .density(x.saturating_sub(1).min(s.view - 1) / 4, y / 4);
                        if density > 45 {
                            let body = if wet {
                                colors.storm_top
                            } else {
                                mix(colors.cloud_night, colors.cloud_day, light)
                            };
                            let shade = if wet {
                                colors.storm_base
                            } else {
                                mix(colors.cloud_shadow, colors.cloud_warm, light)
                            };
                            let cloud = if s
                                .sky
                                .density(x.saturating_sub(1).min(s.view - 1) / 4, y / 4 + 4)
                                < density / 2
                            {
                                shade
                            } else {
                                body
                            };
                            c = mix(c, cloud, ((density as u32 / 150 + 1) * 42).min(240))
                        }
                        c
                    }
                }
                Sand(k) | Body(k) | Gas(k) => {
                    let i = y * s.w + u;
                    let m = &s.pack.materials[k as usize];
                    let c = m.palette[s.shade[i] as usize % m.palette.len()];
                    if matches!(s.cells[i], Gas(_)) {
                        mix(color, c, (s.thermal[i][1] as u32 * 2).min(210)) | 0x80000000
                    } else if m.heat > 0 {
                        c | ((s.thermal[i][0] as u32 / 2) << 24)
                    } else {
                        let c = if matches!(s.cells[i], Sand(_)) {
                            mix(c, s.sites[u].tint, 86)
                        } else {
                            c
                        };
                        mix(c, colors.damp, s.moisture[u] as u32 / 4)
                    }
                }
                Rock if stone.is_some() => {
                    let layers = stone.as_ref().unwrap();
                    let z = y * 400 / h;
                    let k = (z as i32 + fold[x]).rem_euclid(layers.len() as i32) as usize;
                    let c = layers[k];
                    if y > 0 && matches!(s.cells[(y - 1) * s.w + u], Air | Water) {
                        mix(c, colors.edge, 96)
                    } else if y + 1 < h && s.cells[(y + 1) * s.w + u] == Air {
                        mix(c, colors.ceiling, 166)
                    } else {
                        mix(
                            c,
                            colors.shadow,
                            grain % 49 + z.saturating_sub(172) as u32 / 2,
                        )
                    }
                }
                Rock => {
                    let layer = (y as i32
                        + noise(s.seed ^ 88, gx as u64, 133, 33)
                        + noise(s.seed ^ 71, gx as u64, 37, 8))
                        / 16;
                    mix(
                        [
                            colors.strata_a,
                            colors.strata_b,
                            colors.strata_c,
                            colors.strata_d,
                            colors.strata_e,
                        ][layer as usize % 5],
                        colors.deep,
                        (grain % 49) + (y.saturating_sub(h * 7 / 10) as u32).min(170),
                    )
                }
                Seed => colors.seed,
                Water => {
                    if y >= s.floor[u].saturating_sub(s.depth[u]) {
                        if y == s.floor[u] - s.depth[u] {
                            colors.ripple
                        } else {
                            {
                                let m = &s.pack.materials[s.pack.water as usize];
                                m.palette[s.shade[y * s.w + u] as usize % m.palette.len()]
                            }
                        }
                    } else if weather == 3 {
                        colors.foam
                    } else {
                        colors.drop
                    }
                }
            };
        }
    }
    if s.pack.trail.is_some() {
        for x in 0..w {
            let u = camera + x;
            let (top, rise) = s.trail(u);
            if s.meadow[u] >= 10 {
                for k in 1..=6 {
                    if s.cells[(top - k) * s.w + u] == Air {
                        image[(top - k) * w + x] = if k == 6 {
                            colors.meadow
                        } else {
                            s.sites[u].leaf
                        }
                    }
                }
            }
            if rise == 0 {
                continue;
            }
            for y in top..s.floor[u].min(h) {
                if s.cells[y * s.w + u] == Air {
                    let edge = y - top;
                    let c = if edge < 2 {
                        s.sites[u].leaf
                    } else if edge < 7 {
                        colors.path
                    } else {
                        colors.cliff
                    };
                    image[y * w + x] = mix(
                        c,
                        if day { colors.mist } else { colors.twilight },
                        if edge < 7 {
                            45
                        } else {
                            68 + (edge as u32 / 2).min(64)
                                + hash(s.seed ^ y as u32, s.origin + u as u64) % 12
                        },
                    );
                }
            }
        }
    }
    let mut dot = |x: i32, y: i32, c: u32| {
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            let i = y as usize * w + x as usize;
            if s.cells[y as usize * s.w + camera + x as usize] == Air {
                image[i] = c
            }
        }
    };
    for u in camera.saturating_sub(164)..(camera + w + 164).min(s.w) {
        let gx = s.origin + u as u64;
        let n = hash(s.seed, gx);
        let p = s.plants[u] as i32;
        if p == 0 {
            continue;
        }
        let leaf = {
            if n % 2 == 0 {
                s.sites[u].leaf
            } else {
                mix(s.sites[u].leaf, colors.shade, 64)
            }
        };
        let leaf = mix(colors.straw, leaf, (s.moisture[u] as u32 * 8).min(256));
        let leaf = mix(
            leaf,
            colors.autumn,
            (-i32::from(s.season)).max(0) as u32 * 7,
        );
        if let Some(g) = &s.pack.plants {
            g.draw(s, u, leaf, |x, y, c| dot(x + 1, y, c));
        }
    }
    for bug in &s.bugs {
        let x = bug.x as i32 - camera as i32;
        let y = s.floor[bug.x] as i32
            - scene.bee_height as i32
            - s.plants[bug.x] as i32 / 4
            - ((bug.age % 10) as i32 - 5).abs();
        for (row, line) in scene.bee.iter().enumerate() {
            for (col, k) in line.bytes().enumerate() {
                if k != b' ' {
                    dot(
                        x + col as i32 - line.len() as i32 / 2,
                        y + row as i32 - scene.bee.len() as i32 / 2 - 1,
                        [colors.bee_dark, colors.bee_gold, colors.wing][(k - b'0') as usize],
                    )
                }
            }
        }
    }
    for a in &s.animals {
        let sprite = &s.pack.sprites[usize::from(a.fox)];
        let x = a.x as i32 - camera as i32;
        let phase = ((s.tick / sprite.stride) % 4) as usize;
        let lift = if a.moved && !a.fox {
            [0, 2, 3, 1][phase]
        } else {
            0
        };
        for (row, line) in sprite.rows.iter().enumerate() {
            let foot = row + 3 >= sprite.rows.len();
            let sway = if a.moved && a.fox && foot {
                [0, 1, 0, -1][phase]
            } else {
                0
            };
            for (col, k) in line.bytes().enumerate() {
                if k == b' ' {
                    continue;
                }
                let idle = if !a.moved && s.tick % 140 < 14 && row < 4 {
                    1
                } else {
                    0
                };
                let dx = col as i32 - if a.fox { 14 } else { 9 };
                dot(
                    x + (dx + if dx < 0 { -sway } else { sway }) * a.dir,
                    a.y as i32 - sprite.rows.len() as i32 + row as i32 - lift + idle,
                    if a.rear {
                        mix(sprite.palette[(k - b'0') as usize], colors.distance, 35)
                    } else {
                        sprite.palette[(k - b'0') as usize]
                    },
                )
            }
        }
    }
    if weather == 5 {
        for p in &mut image {
            *p = mix(*p, colors.fog, 100)
        }
    }
    image
}

#[test]
fn rain_does_not_prune_rendered_branches() {
    use crate::{
        sand::{Basin, Cell},
        Layout,
    };
    let p = crate::packages::Host::home(std::path::Path::new("testdata/reference-home"))
        .unwrap()
        .world;
    let mut b = Basin::native(Layout::WIDE, 42, p);
    b.plants.fill(0);
    b.animals.clear();
    b.bugs.clear();
    let x = b.camera + 510;
    b.floor[x] = 120;
    b.plants[x] = 100;
    b.sites[x].stature = 100;
    for y in 0..120 {
        b.cells[y * b.w + x] = Cell::Air
    }
    let base = native(&b, 600, 1);
    b.plants[x] = 0;
    let bare = native(&b, 600, 1);
    b.plants[x] = 100;
    assert!(base.iter().zip(&bare).filter(|(a, b)| a != b).count() > 60);
    for y in 56..120 {
        let i = y * b.w + x;
        b.cells[i] = Cell::Water;
        let frame = native(&b, 600, 1);
        let changes = base.iter().zip(frame).filter(|(a, b)| **a != *b).count();
        assert!(changes <= 1, "drop at {y} changed {changes} pixels");
        b.cells[i] = Cell::Air;
    }
}
