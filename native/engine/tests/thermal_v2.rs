use sand_engine::{chunks::CW, ThermalCatalog, ThermalWorld};

fn catalog() -> ThermalCatalog {
    ThermalCatalog::from_json(include_bytes!("fixtures/thermal-v2.json")).unwrap()
}

fn run(offset: usize, blocked: bool) -> (f64, f64) {
    let mut world = ThermalWorld::new(72, 12, catalog()).unwrap();
    world.place(offset, 3, "demo:ember", 360.0).unwrap();
    world.place(offset + 6, 3, "demo:probe", 20.0).unwrap();
    if blocked {
        world.place(offset + 3, 3, "demo:stone", 20.0).unwrap();
    }
    let before = world.energy_j();
    world.step();
    assert!((world.energy_j() - before).abs() < 1e-10);
    (
        world.temperature_c(offset + 6, 3).unwrap(),
        world.temperature_c(offset, 3).unwrap(),
    )
}

#[test]
fn radiant_heat_crosses_air_and_chunk_boundary_but_not_opaque_stone() {
    let open = run(3, false);
    assert!(open.0 > 20.0 && open.1 < 360.0);
    assert_eq!(open, run(CW - 3, false));
    assert_eq!(run(CW - 3, true).0, 20.0);
}

#[test]
fn conduction_is_conservative_and_does_not_invert_hot_and_cold() {
    let mut world = ThermalWorld::new(100_000, 100_000, catalog()).unwrap();
    world.place(CW - 1, 0, "demo:stone", 100.0).unwrap();
    world.place(CW, 0, "demo:stone", 20.0).unwrap();
    let before = world.energy_j();
    world.step();
    let hot = world.temperature_c(CW - 1, 0).unwrap();
    let cold = world.temperature_c(CW, 0).unwrap();
    assert!(hot < 100.0 && cold > 20.0 && hot >= cold);
    assert!((world.energy_j() - before).abs() < 1e-10);
    assert_eq!(world.occupied_cells(), 2);
    assert_eq!(world.temperature_c(99_999, 99_999), None);
}

#[test]
fn state_is_moved_with_particle_and_invalid_content_is_rejected() {
    let mut world = ThermalWorld::new(10, 10, catalog()).unwrap();
    assert!(world.place(0, 0, "demo:probe", -300.0).is_err());
    assert!(world.place(0, 0, "other:missing", 20.0).is_err());
    world.place(0, 0, "demo:probe", 80.0).unwrap();
    world.move_cell((0, 0), (1, 0)).unwrap();
    assert_eq!(world.temperature_c(1, 0), Some(80.0));
    assert_eq!(world.temperature_c(0, 0), None);
    let invalid = include_str!("fixtures/thermal-v2.json")
        .replace("\"rangeCells\": 8", "\"rangeCells\": 999");
    let err = ThermalCatalog::from_json(invalid.as_bytes())
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("demo:ember") && err.contains("rangeCells"));
}

#[test]
fn thin_target_does_not_overheat_and_open_space_does_not_create_energy() {
    let json = include_str!("fixtures/thermal-v2.json")
        .replace(
            "450, \"specificHeatJPerKgK\": 1500",
            "0.01, \"specificHeatJPerKgK\": 1",
        )
        .replace("\"powerW\": 7.0", "\"powerW\": 100000");
    let mut world =
        ThermalWorld::new(72, 12, ThermalCatalog::from_json(json.as_bytes()).unwrap()).unwrap();
    world.place(28, 4, "demo:ember", 360.0).unwrap();
    world.place(30, 4, "demo:ember", 360.0).unwrap();
    world.place(32, 4, "demo:probe", 20.0).unwrap();
    let before = world.energy_j();
    world.step();
    assert!(world.temperature_c(32, 4).unwrap() <= 360.00001);
    assert!((world.energy_j() - before).abs() < 1e-10);
}
