use sand_engine::{MaterialCatalogV2, MaterialWorld, ThermalCatalog, ThermalWorld};
use serde_json::{json, Value};

fn heat(n: usize) -> ThermalWorld {
    ThermalWorld::new(
        n,
        n,
        ThermalCatalog::from_json(include_bytes!("fixtures/thermal-v2.json")).unwrap(),
    )
    .unwrap()
}

#[test]
fn zero_net_change_does_not_interrupt_through_flow() {
    // Independent dense finite difference reference for a 1 cm stone rod.
    let mut w = heat(70);
    let mut expected = [20., 40., 60., 80.];
    for (i, t) in expected.iter().enumerate() {
        w.place(62 + i, 15, "demo:stone", *t).unwrap();
    }
    let coefficient = 1.1 * 0.01 * 0.1 / (2400. * 1e-6 * 850.);
    for tick in 1..=100 {
        let old = expected;
        for i in 0..3 {
            let delta = (old[i + 1] - old[i]) * coefficient;
            expected[i] += delta;
            expected[i + 1] -= delta;
        }
        w.step();
        for (i, t) in expected.iter().enumerate() {
            let actual = w.temperature_c(62 + i, 15).unwrap();
            assert!(
                (actual - t).abs() < 1e-10,
                "tick {tick}, cell {i}: expected {t}, got {actual}"
            );
        }
    }
}

#[test]
fn sleeping_grid_wakes_when_a_hot_cell_moves_across_both_chunk_edges() {
    let mut w = heat(1_000_000);
    w.place(63, 15, "demo:stone", 20.).unwrap();
    w.place(999999, 999999, "demo:stone", 90.).unwrap();
    for _ in 0..100 {
        w.step();
    }
    let before = w.energy_j();
    w.move_cell((999999, 999999), (64, 15)).unwrap();
    w.step();
    assert!(w.temperature_c(63, 15).unwrap() > 20.);
    assert_eq!(w.occupied_cells(), 2);
    assert!((before - w.energy_j()).abs() < 1e-10);
}

#[test]
fn radiation_range_and_falloff_in_all_directions() {
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for distance in 2..=9 {
            let mut w = heat(21);
            let (x, y) = ((10 + dx * distance) as usize, (10 + dy * distance) as usize);
            w.place(10, 10, "demo:ember", 400.).unwrap();
            w.place(x, y, "demo:probe", 20.).unwrap();
            w.step();
            let received = (w.temperature_c(x, y).unwrap() - 20.) * 450. * 1e-6 * 1500.;
            let expected = if distance > 8 {
                0.
            } else {
                0.7 / f64::from(distance * distance)
            };
            assert!((received - expected).abs() < 1e-10);
        }
    }
}

#[test]
fn closed_mixed_grid_conserves_energy_and_bounds_over_time() {
    let mut w = heat(80);
    let mut points = vec![];
    for x in 60..68 {
        for y in 12..20 {
            let id = ["demo:ember", "demo:probe", "demo:stone"][(x * 17 + y * 7) % 3];
            w.place(x, y, id, if (x + y) % 2 == 0 { 420. } else { -20. })
                .unwrap();
            points.push((x, y));
        }
    }
    let initial = w.energy_j();
    for _ in 0..150 {
        w.step();
        assert!((w.energy_j() - initial).abs() < 1e-7);
        for &(x, y) in &points {
            assert!((-20.0..=420.).contains(&w.temperature_c(x, y).unwrap()));
        }
    }
}

fn data() -> Value {
    serde_json::from_slice(include_bytes!("fixtures/material-v2.json")).unwrap()
}
fn world(v: Value) -> MaterialWorld {
    MaterialWorld::new(
        72,
        20,
        MaterialCatalogV2::from_json("test.json", &serde_json::to_vec(&v).unwrap()).unwrap(),
    )
    .unwrap()
}

#[test]
fn rejected_inputs_leave_contact_and_state_intact() {
    let mut w = world(data());
    w.place(63, 15, "demo:iron", 20.).unwrap();
    w.place(64, 15, "demo:water", 20.).unwrap();
    w.step();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -500.] {
        assert!(w.place(1, 1, "demo:iron", bad).is_err());
        assert_eq!(w.material(1, 1), None);
    }
    for (a, b) in [
        ((63, 15), (64, 15)),
        ((64, 15), (usize::MAX, 0)),
        ((2, 2), (3, 3)),
    ] {
        assert!(w.move_cell(a, b).is_err());
    }
    assert!(w.place(63, 15, "demo:water", 120.).is_err());
    assert!(w.place(1, 1, "missing:id", 20.).is_err());
    w.step();
    assert_eq!(w.field(63, 15, "demo:wetness"), Some(json!(0.9)));
    assert_eq!(w.field(63, 15, "core:temperatureC"), Some(json!(20.)));
}

#[test]
fn contact_time_belongs_to_a_pair_not_a_location() {
    let mut w = world(data());
    w.place(63, 15, "demo:iron", 20.).unwrap();
    w.place(64, 15, "demo:water", 20.).unwrap();
    w.step();
    w.move_cell((64, 15), (67, 15)).unwrap();
    w.place(64, 15, "demo:water", 20.).unwrap();
    w.step();
    assert_eq!(w.field(63, 15, "demo:wetness"), Some(json!(0.0)));
    w.step();
    assert_eq!(w.field(63, 15, "demo:wetness"), Some(json!(0.9)));
    w.move_cell((63, 15), (64, 16)).unwrap();
    assert_eq!(w.field(64, 16, "demo:wetness"), Some(json!(0.9)));
    w.step();
    assert_eq!(w.material(64, 16), Some("demo:iron"));
    w.step();
    assert_eq!(w.material(64, 16), Some("demo:rust"));
    assert_eq!(w.field(64, 16, "demo:wetness"), None);
}

#[test]
fn invalid_catalog_matrix() {
    for (path, bad) in [
        ("/elements/demo:iron/physics/friction", json!(1.01)),
        ("/elements/demo:iron/physics/densityKgPerM3", json!(0)),
        ("/elements/demo:iron/thermal/specificHeatJPerKgK", json!(-1)),
        (
            "/elements/demo:iron/fields",
            json!(["demo:wetness", "demo:wetness"]),
        ),
        ("/fields/demo:wetness/default", json!(1.01)),
        ("/fields/demo:wetness/unit", json!("  ")),
        ("/reactions/0/result/setFields/demo:wetness", json!(true)),
        ("/reactions/0/afterSeconds", json!(-0.1)),
        ("/tickSeconds", json!(0)),
        ("/cellVolumeM3", json!(0)),
    ] {
        let mut v = data();
        *v.pointer_mut(path).unwrap() = bad;
        let err = MaterialCatalogV2::from_json("broken.json", &serde_json::to_vec(&v).unwrap())
            .err()
            .unwrap_or_else(|| panic!("accepted {path}"));
        assert!(err.to_string().contains("broken.json"));
    }
}

#[test]
fn crowded_motion_preserves_identity_and_ignores_insertion_order() {
    // Distinct temperatures tag individual particles without a test-only API.
    let mut v = data();
    v["reactions"] = json!([]);
    v["elements"]["demo:iron"]["behavior"] = json!("powder");
    v["elements"]["demo:rust"]["behavior"] = json!("gas");
    v["elements"]["demo:rust"]["physics"]["densityKgPerM3"] = json!(0.5);
    for m in v["elements"].as_object_mut().unwrap().values_mut() {
        m["thermal"]["conductivityWPerMK"] = json!(0);
    }
    let mut a = world(v.clone());
    let mut b = world(v);
    let ids = ["demo:iron", "demo:water", "demo:rust"];
    let mut input = vec![];
    for x in 56..72 {
        for y in 1..19 {
            if (x + y) % 5 != 0 {
                input.push((x, y, ids[(x + 2 * y) % 3], input.len() as f64));
            }
        }
    }
    for &(x, y, id, t) in &input {
        a.place(x, y, id, t).unwrap();
    }
    for &(x, y, id, t) in input.iter().rev() {
        b.place(x, y, id, t).unwrap();
    }
    let snapshot = |w: &MaterialWorld| {
        let mut particles = vec![None; input.len()];
        for c in w.visual_cells() {
            let (x, y) = c.position;
            let t = w
                .field(x, y, "core:temperatureC")
                .unwrap()
                .as_f64()
                .unwrap();
            let i = t as usize;
            assert_eq!(t, input[i].3);
            assert_eq!(w.material(x, y), Some(input[i].2));
            assert!(particles[i].replace((x, y, c.color)).is_none());
        }
        assert!(particles.iter().all(Option::is_some));
        particles
    };
    let initial = snapshot(&a);
    for tick in 1..=100 {
        a.step_physics();
        b.step_physics();
        let state = snapshot(&a);
        assert_eq!(state, snapshot(&b), "tick {tick}");
        if tick == 1 {
            assert_ne!(initial, state);
        }
    }
}

#[test]
fn material_world_exposes_measurable_thermal_energy_across_movement_and_conduction() {
    let mut v = data();
    v["reactions"] = json!([]);
    let mut w = world(v);
    w.place(63, 15, "demo:iron", 100.).unwrap();
    w.place(64, 15, "demo:water", 20.).unwrap();
    let initial = 80. * 7870. * 1e-6 * 450.;
    assert!((w.thermal_energy_j() - initial).abs() < 1e-9);
    for _ in 0..50 {
        w.step();
        assert!((w.thermal_energy_j() - initial).abs() < 1e-9);
    }
    w.move_cell((63, 15), (62, 15)).unwrap();
    assert!((w.thermal_energy_j() - initial).abs() < 1e-9);
}

#[test]
fn external_heat_is_bounded_atomic_and_wakes_sleeping_neighbors() {
    let mut v = data();
    v["reactions"] = json!([]);
    let mut w = world(v);
    w.place(63, 15, "demo:iron", 20.).unwrap();
    w.place(64, 15, "demo:iron", 20.).unwrap();
    for _ in 0..10 {
        w.step();
    }
    let start = w.thermal_energy_j();
    for invalid in [f64::NAN, f64::INFINITY, 1e100, -1e100] {
        assert!(w.add_thermal_energy_j(63, 15, invalid).is_err());
        assert_eq!(w.thermal_energy_j(), start);
    }
    assert!(w.add_thermal_energy_j(1, 1, 1.0).is_err());
    w.add_thermal_energy_j(63, 15, 1.0).unwrap();
    assert!((w.thermal_energy_j() - start - 1.).abs() < 1e-10);
    w.step();
    assert!(
        w.field(64, 15, "core:temperatureC")
            .unwrap()
            .as_f64()
            .unwrap()
            > 20.
    );
    assert!((w.thermal_energy_j() - start - 1.).abs() < 1e-9);
    w.add_thermal_energy_j(63, 15, -0.5).unwrap();
    assert!((w.thermal_energy_j() - start - 0.5).abs() < 1e-9);
}

#[test]
fn allocated_electrical_heat_can_be_credited_to_material_without_energy_creation() {
    use sand_engine::{ElectricalNetwork, ElectricalNode};
    let mut v = data();
    v["reactions"] = json!([]);
    let mut w = world(v);
    for x in [63, 64] {
        w.place(x, 15, "demo:iron", 20.).unwrap();
    }
    let mut electric = ElectricalNetwork::new(0.1).unwrap();
    electric
        .add_node(ElectricalNode::new(0.01, 10.).unwrap())
        .unwrap();
    electric
        .add_node(ElectricalNode::new(0.01, 0.).unwrap())
        .unwrap();
    electric.connect(0, 1, 1.).unwrap();
    let total = electric.stored_energy_j() + w.thermal_energy_j();
    for _ in 0..10 {
        for heat in electric.step_with_heat() {
            w.add_thermal_energy_j(63, 15, heat.joules * 0.5).unwrap();
            w.add_thermal_energy_j(64, 15, heat.joules * 0.5).unwrap();
        }
        w.step();
        assert!((electric.stored_energy_j() + w.thermal_energy_j() - total).abs() < 1e-9);
    }
    assert!(
        w.field(63, 15, "core:temperatureC")
            .unwrap()
            .as_f64()
            .unwrap()
            > 20.
    );
}

#[test]
fn thermal_batch_is_atomic_combines_duplicates_and_wakes_across_chunks() {
    let mut v = data();
    v["reactions"] = json!([]);
    let mut w = world(v);
    w.place(63, 15, "demo:iron", 20.).unwrap();
    w.place(64, 15, "demo:iron", 20.).unwrap();
    for _ in 0..10 {
        w.step();
    }
    let before = w.thermal_energy_j();
    for entries in [
        vec![(63, 15, 1.), (1, 1, 1.)],
        vec![(63, 15, 1.), (64, 15, f64::NAN)],
        vec![(63, 15, 1.), (64, 15, 1e100)],
    ] {
        assert!(w.add_thermal_energy_batch(&entries).is_err());
        assert_eq!(w.thermal_energy_j(), before);
        assert_eq!(w.field(63, 15, "core:temperatureC"), Some(json!(20.)));
    }
    w.add_thermal_energy_batch(&[(63, 15, 0.2), (63, 15, 0.3), (64, 15, 0.5)])
        .unwrap();
    assert!((w.thermal_energy_j() - before - 1.).abs() < 1e-9);
    w.step();
    assert!((w.thermal_energy_j() - before - 1.).abs() < 1e-9);
    let previous = w.thermal_energy_j();
    assert!(w
        .add_thermal_energy_batch(&[(63, 15, f64::MAX), (63, 15, f64::MAX)])
        .is_err());
    assert_eq!(w.thermal_energy_j(), previous);
}

#[test]
fn electrical_material_step_is_atomic_including_electrical_state() {
    use sand_engine::{ElectricalNetwork, ElectricalNode};
    let mut v = data();
    v["reactions"] = json!([]);
    let mut w = world(v);
    for x in [63, 64] {
        w.place(x, 15, "demo:iron", 20.).unwrap();
    }
    let mut e = ElectricalNetwork::new(0.1).unwrap();
    e.add_node(ElectricalNode::new(0.01, 10.).unwrap()).unwrap();
    e.add_node(ElectricalNode::new(0.01, 0.).unwrap()).unwrap();
    e.connect(0, 1, 1.).unwrap();
    let before = e.stored_energy_j();
    assert!(e.step_into_material(&mut w, &[(63, 15), (1, 1)]).is_err());
    assert_eq!(e.stored_energy_j(), before);
    assert_eq!(e.heat_j(), 0.);
    assert_eq!(w.thermal_energy_j(), 0.);
    assert!(e.step_into_material(&mut w, &[(63, 15)]).is_err());
    for _ in 0..15 {
        e.step_into_material(&mut w, &[(63, 15), (64, 15)]).unwrap();
        w.step();
        assert!((e.stored_energy_j() + w.thermal_energy_j() - before).abs() < 1e-9);
    }
    assert!(w.thermal_energy_j() > 0.);
}
