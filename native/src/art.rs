use crate::World;
fn mix(a: u32, b: u32, t: i32) -> u32 {
    let mut c = 0;
    for shift in [0, 8, 16] {
        c |= ((((a >> shift) & 255) * (256 - t as u32) + ((b >> shift) & 255) * t as u32) >> 8)
            << shift
    }
    c
}
pub fn draw(layout: crate::Layout, w: &World, time: i32, f: i32, m: usize) -> Vec<u32> {
    let wide = layout.width == 320;
    let width = layout.width as i32;
    let height = layout.height as i32;
    let mut pixels = vec![0; 32000];
    let mut dot = |x: i32, y: i32, c: u32| {
        if (0..width).contains(&x) && (0..height).contains(&y) {
            pixels[(x + y * width) as usize] = c
        }
    };
    let h = 720 - (time - 720).abs();
    let light = ((h - 295) * 2).clamp(0, 256);
    let tint = |c| mix(0x171632, c, 85 + light * 2 / 3);
    let top = mix(0x101430, 0x297ea9, light);
    let base = mix(
        mix(0x654371, 0xff9267, light),
        0xffedbe,
        ((h - 395) * 2).clamp(0, 256),
    );
    for y in 0..if wide { 65 } else { 200 } {
        let c = mix(top, base, if wide { y * 4 } else { y / 4 * 5 });
        for x in 0..width {
            dot(x, y, if m == 4 { mix(c, 0x343451, 160) } else { c })
        }
    }
    if light < 180 {
        for i in 1..96 {
            dot(
                i * 67 % width,
                i * i * 19 % if wide { 51 } else { 164 },
                if (i + f / 6) % 8 == 0 {
                    0xffffff
                } else {
                    0x938aba
                },
            )
        }
    }
    let phase = (time + 360) % 720;
    let sy = if wide {
        51 - phase.min(720 - phase) * 34 / 360
    } else {
        155 - (phase.min(720 - phase) * 80 / 360)
    };
    let sx = if wide {
        102 + phase * 202 / 720
    } else {
        10 + phase / 9
    };
    for y in -12..=12 {
        for x in -12..=12 {
            if x * x + y * y <= 144 && (h >= 360 || (x - 5) * (x - 5) + (y + 4) * (y + 4) > 119) {
                dot(sx + x, sy + y, if h >= 360 { 0xffef99 } else { 0xfff6df })
            }
        }
    }
    for i in 0..7 {
        let x = (i * 57 + f / if m == 2 { 1 } else { 9 }) % (width + 44) - 32;
        let y = if wide {
            12 + i * 43 % 31
        } else {
            65 + i * 43 % 87
        };
        for j in 0..32 {
            for k in 0..(2 + (j / 5 + i) * 7 % 6) {
                dot(x + j, y - k, tint(if k < 2 { 0xd6c6bf } else { 0xffecd4 }))
            }
        }
    }
    for (layer, c) in [0x827bac, 0x486797, 0x274960].into_iter().enumerate() {
        for x in 0..width {
            let l = layer as i32;
            let ridge = if wide {
                let period = [103, 81, 57][layer];
                let slope = ((x + 35 * l + 12) % period - period / 2).abs();
                32 + l * 11 + slope / 3 + (x * 13 % 3) + ((x + 44 * l) % 153 - 76).abs() / 12
            } else {
                128 + l * 19 + ((x + 35 * l + 15) % 74 - 37).abs() * 3 / 4 + (x * 13 % 5)
            };
            for y in ridge..if wide { 63 } else { 206 } {
                dot(
                    x,
                    y,
                    tint(
                        if l == 0 && y < ridge + 7 && y < if wide { 43 } else { 147 } {
                            0xffdec9
                        } else {
                            c
                        },
                    ),
                )
            }
        }
    }
    for i in 0..if wide { 69 } else { 23 } {
        let x = i * (if wide { 47 } else { 7 }) % (width + 5);
        let y = if wide {
            63 - i * 11 % 4
        } else {
            205 - i * 11 % 14
        };
        let tree = if wide {
            5 + i * 13 % 9 + (x - 160).abs() / 23
        } else {
            12 + i * 13 % 29
        };
        for j in 0..tree {
            let r = j / 5 - j % 6 / 3;
            for k in -r..=r {
                dot(
                    x + k,
                    y - tree + j,
                    tint(if k < 0 { 0x285459 } else { 0x18394a }),
                )
            }
        }
    }
    for y in (if wide { 62 } else { 202 })..height {
        for x in 0..width {
            let r = (x * 43 + y * 17 + x * y) % 97;
            let c = if y < if wide {
                70 + (x % 81 - 40).abs() / 12
            } else {
                225
            } {
                if (x / 5 + y * 13 + f / 4) % 19 == 0 {
                    0xfbd594
                } else {
                    0x4995a1
                }
            } else if r < 6 {
                0xa4be57
            } else if r < 16 {
                0x447952
            } else {
                [0x76a85b, 0x579453, 0x357456][if wide {
                    ((y - 70) / 10) as usize
                } else {
                    ((y - 225) / 32) as usize
                }]
            };
            dot(x, y, tint(c))
        }
    }
    let ground = |x: i32, row: i32| {
        if wide {
            79 + row * 9 - (x % 73 - 36).abs() / 14
        } else {
            246 + row * 31
        }
    };
    let position = |x: i32, row: i32| if wide { x * 3 + 4 + row * 6 } else { x };
    for (i, row) in w.plants.iter().enumerate() {
        for (j, &age) in row.iter().enumerate() {
            let x = position(j as i32 * 10 + 5, i as i32);
            let y = ground(x, i as i32);
            let divisor = if wide { 8 } else { 5 };
            for k in 0..age / divisor {
                let a = x + if m == 2 { k / 5 } else { 0 };
                dot(a, y - k, tint(0x224836));
                if k % 4 == 2 {
                    for d in 1..4 {
                        dot(a + d * (1 - k / 4 % 2 * 2), y - k - d / 2, tint(0xb6d753))
                    }
                }
            }
            if age > 49 {
                for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0), (0, 0)] {
                    dot(
                        x + dx + if m == 2 { age / (5 * divisor) } else { 0 },
                        y - age / divisor + dy,
                        tint(if dx == dy { 0xffcf54 } else { 0xff8091 }),
                    )
                }
            }
        }
    }
    for a in &w.animals {
        let x = position(a.x, a.row);
        let y = ground(x, a.row) + 3 - (f / 4 + a.x) % 2;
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
        for (j, line) in sprite.iter().enumerate() {
            for (i, b) in line.bytes().enumerate() {
                if b != 32 {
                    dot(
                        x + i as i32 - 4,
                        y + j as i32 - 5,
                        if b == 111 {
                            0x151329
                        } else if a.fox {
                            0xff702e
                        } else {
                            0xfff1de
                        },
                    )
                }
            }
        }
    }
    for i in 0..110 {
        let x = (i * 37 + f) % width;
        let y = (i * i * 11 + f * if m == 3 { 1 } else { 5 }) % height;
        match m {
            1 | 4 => {
                for k in 0..4 {
                    dot(x, y + k, 0x9ec8df)
                }
            }
            3 => dot(x, y, 0xffffff),
            2 if i < 18 => {
                for k in 0..7 {
                    dot(x + k, i * 41 % height, 0xe2df9e)
                }
            }
            _ => (),
        }
    }
    if m == 4 && f % 213 < 2 {
        for y in if wide { 9..56 } else { 60..150 } {
            dot(
                if wide {
                    218 + (y % 17) / 2
                } else {
                    43 + (y % 23) / 3
                },
                y,
                0xfffac3,
            )
        }
    }
    if m == 5 {
        for (i, p) in pixels.iter_mut().enumerate() {
            *p = mix(*p, 0xd4dfed, 105 + ((i as i32 / 800 + f / 9) % 7) * 9)
        }
    }
    if wide {
        for y in 6..36 {
            for x in 7..93 {
                if (9..91).contains(&x) || (8..34).contains(&y) {
                    let p = &mut pixels[y * 320 + x];
                    *p = mix(*p, 0x101932, 190)
                }
            }
        }
    }
    let font = [
        0x7b6f, 0x2492, 0x73e7, 0x73cf, 0x5bc9, 0x79cf, 0x79ef, 0x7249, 0x7bef, 0x7bcf,
    ];
    for (j, d) in [time / 600, time / 60 % 10, 10, time % 60 / 10, time % 10]
        .iter()
        .enumerate()
    {
        for y in 0..20 {
            for x in 0..12 {
                if if *d == 10 {
                    (4..8).contains(&x) && (y / 4 == 1 || y / 4 == 3)
                } else {
                    font[*d as usize] & (1 << (14 - y / 4 * 3 - x / 4)) != 0
                } {
                    pixels[layout.width * (if wide { 11 } else { 24 } + y) + 12 + j * 16 + x] =
                        0xfff5dc
                }
            }
        }
    }
    pixels
}
