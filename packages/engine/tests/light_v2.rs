use sand_engine::{chunks::CW, LightEmitter, LightField, MAX_LIGHT_EMITTERS, MAX_LIGHT_RADIUS};

fn source(x: usize, y: usize, color: [u8; 3], intensity: u8, radius: u16) -> LightEmitter {
    LightEmitter {
        x,
        y,
        color,
        intensity,
        radius,
    }
}

#[test]
fn ambient_and_colored_emitters_add_per_channel_and_saturate() {
    let a = source(4, 3, [255, 0, 0], 200, 3);
    let b = source(4, 3, [0, 255, 0], 40, 3);
    let field = LightField::new(8, 8, 70, [a, b]).unwrap();
    assert_eq!(field.sample(4, 3, |_, _| false), Some([255, 110, 70]));
    assert_eq!(field.sample(5, 3, |_, _| false), Some([250, 106, 70]));
    assert_eq!(field.sample(0, 3, |_, _| false), Some([70; 3]));
    assert_eq!(field.sample(8, 0, |_, _| false), None);
    assert_eq!(
        field.frame(|_, _| false),
        LightField::new(8, 8, 70, [b, a])
            .unwrap()
            .frame(|_, _| false),
    );
    let white = LightField::new(8, 8, 8, [source(4, 3, [255; 3], 90, 4)]).unwrap();
    assert_eq!(white.sample(4, 3, |_, _| true), Some([98; 3]));
}

#[test]
fn wall_crossing_chunk_edges_casts_shadow_but_receives_light_on_front() {
    let field =
        LightField::new(CW + 12, 16, 18, [source(CW - 3, 5, [255, 125, 64], 200, 8)]).unwrap();
    let empty = |_, _| false;
    let wall = |x, y| x == CW && (4..=6).contains(&y);
    let unblocked = field.sample(CW + 3, 5, empty).unwrap();
    assert!(unblocked[0] > unblocked[1] && unblocked[1] > unblocked[2]);
    assert_eq!(field.sample(CW + 3, 5, wall), Some([18; 3]));
    assert!(field.sample(CW, 5, wall).unwrap()[0] > 18);
    let rendered = field.frame(wall);
    for y in 0..16 {
        for x in 0..CW + 12 {
            assert_eq!(Some(rendered[y * (CW + 12) + x]), field.sample(x, y, wall));
        }
    }
}

#[test]
fn diagonal_corner_does_not_leak_through_an_opaque_cell() {
    let field = LightField::new(6, 6, 4, [source(1, 1, [255; 3], 100, 4)]).unwrap();
    assert_eq!(field.sample(3, 3, |x, y| (x, y) == (2, 1)), Some([4; 3]));
    assert!(field.sample(3, 3, |_, _| false).unwrap()[0] > 4);
}

#[test]
fn invalid_inputs_and_pathological_work_are_rejected() {
    assert!(LightField::new(0, 10, 0, []).is_err());
    assert!(LightField::new(usize::MAX, 10, 0, []).is_err());
    assert!(LightField::new(10, 10, 0, [source(10, 0, [255; 3], 255, 3)]).is_err());
    assert!(LightField::new(10, 10, 0, [source(5, 5, [255; 3], 255, 0)]).is_err());
    let giant = source(160, 160, [255; 3], 255, MAX_LIGHT_RADIUS);
    assert!(LightField::new(320, 320, 0, std::iter::repeat_n(giant, 64)).is_err());
    assert!(LightField::new(
        10,
        10,
        0,
        std::iter::repeat_n(source(5, 5, [255; 3], 1, 1), MAX_LIGHT_EMITTERS + 1,)
    )
    .is_err());
}

#[test]
fn render_visibility_queries_are_local_to_lit_footprints() {
    use std::cell::Cell;
    let small = [source(30, 30, [255; 3], 150, 6)];
    let count = Cell::new(0);
    let callbacks = |_, _| {
        count.set(count.get() + 1);
        false
    };
    let frame = LightField::new(1280, 400, 10, small)
        .unwrap()
        .frame(callbacks);
    assert_eq!(frame.len(), 1280 * 400);
    assert!(frame[30 * 1280 + 30][0] > 10);
    assert_eq!(frame[399 * 1280 + 1279], [10; 3]);
    let large_count = count.get();
    assert!((1..1000).contains(&large_count));
    count.set(0);
    LightField::new(64, 64, 10, small).unwrap().frame(callbacks);
    assert_eq!(count.get(), large_count);
}
