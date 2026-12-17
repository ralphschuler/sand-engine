use sand_engine::{MaterialCatalogV2, MaterialWorld};
use serde_json::{json, Value};

fn catalog() -> Value {
    let element = |behavior: &str, density| json!({
        "behavior": behavior,
        "physics": {"densityKgPerM3": density, "friction": 1.0},
        "thermal": {"conductivityWPerMK": 0.0, "specificHeatJPerKgK": 800}
    });
    json!({
        "version": 2, "ambientC": 20.0, "tickSeconds": 0.1, "cellVolumeM3": 1.0,
        "elements": {
            "test:rock": element("solid", 2300.0),
            "test:heat": element("solid", 2250.0),
            "test:grain": element("powder", 1500.0)
        }
    })
}

fn load(v: &Value) -> std::io::Result<MaterialCatalogV2> {
    MaterialCatalogV2::from_json("test.json", v.to_string().as_bytes())
}

fn setup(data: &Value) -> MaterialWorld {
    let mut w = MaterialWorld::new(8, 24, load(data).expect("package should load")).unwrap();
    w.place(3, 5, "test:rock", 90.0).unwrap();
    w.place(4, 5, "test:heat", 120.0).unwrap();
    w
}

#[test]
fn data_can_change_phase_while_the_engine_owns_movement() {
    let mut data = catalog();
    data["reactions"] = json!([{
        "id": "test:vaporize", "on": "contact", "target": "test:rock", "neighbor": "test:heat",
        "afterSeconds": 0.0,
        "result": {"setMotion": {"phase": "gas", "densityKgPerM3": 0.6}}
    }]);
    let mut w = setup(&data);
    w.step_physics();
    assert_eq!(w.material(3, 5), Some("test:rock"), "reaction is not movement");
    assert_eq!(w.vertical_velocity_m_per_s(3, 5), None, "legacy settings remain opt-out");
    assert_eq!(w.mass_kg(3, 5), Some(0.6), "mass is positive in the gas phase");
    w.step_physics();
    assert_eq!(w.material(3, 4), Some("test:rock"), "relative density moves the gas");
    assert_eq!(w.field(3, 4, "core:temperatureC"), Some(json!(90.0)));
    data["reactions"][0]["result"]["setMotion"]["densityKgPerM3"] = json!(-0.6);
    assert!(load(&data).is_err(), "negative densities are invalid");
}

#[test]
fn scripts_may_propose_phase_and_mass_but_may_not_move_a_cell() {
    let mut data = catalog();
    data["reactions"] = json!([{
        "id": "test:vaporize", "on": "contact", "target": "test:rock", "neighbor": "test:heat",
        "afterSeconds": 0.0, "scriptEvent": "contact.vaporize", "pixelEdits": ["phase", "massKg"]
    }]);
    let mut w = setup(&data);
    w.step_physics_with_contact_scripts(|_, snapshot| {
        assert_eq!(snapshot["target"]["phase"], "solid");
        Some(json!({"phase": "gas", "massKg": 0.6, "position": [3,0]}))
    });
    assert_eq!(w.mass_kg(3, 5), Some(2300.0), "invalid proposal is rejected atomically");
    w.step_physics_with_contact_scripts(|_, _| Some(json!({"phase": "gas", "massKg": 0.6})));
    assert_eq!(w.material(3, 5), Some("test:rock"));
    w.step_physics();
    assert_eq!(w.material(3, 4), Some("test:rock"));
}

#[test]
fn inertial_motion_accumulates_subcell_distance_and_stops_at_a_wall() {
    let mut data = catalog();
    data["motion"] = json!({"gravityMPerS2": 10.0, "dragPerSecond": 0.0, "maxCellsPerTick": 2});
    let mut w = MaterialWorld::new(7, 24, load(&data).expect("motion should load")).unwrap();
    w.place(3, 1, "test:grain", 42.0).unwrap();
    w.place(3, 6, "test:rock", 20.0).unwrap();
    for _ in 0..3 {
        w.step_physics();
    }
    assert_eq!(w.material(3, 1), Some("test:grain"), "less than one cell travelled");
    assert_eq!(w.vertical_velocity_m_per_s(3, 1), Some(3.0));
    for _ in 0..2 {
        w.step_physics();
    }
    assert_eq!(w.material(3, 2), Some("test:grain"), "fractional travel persisted");
    for _ in 0..24 {
        w.step_physics();
    }
    assert_eq!(w.material(3, 5), Some("test:grain"), "cannot pass through a wall");
    assert_eq!(w.material(3, 6), Some("test:rock"));
    assert_eq!(w.vertical_velocity_m_per_s(3, 5), Some(0.0), "subcell attempts cannot build velocity through solid support");
    assert_eq!(w.field(3, 5, "core:temperatureC"), Some(json!(42.0)));
}

#[test]
fn coarse_ticks_are_bounded_and_bad_motion_parameters_are_rejected() {
    let mut data = catalog();
    data["tickSeconds"] = json!(0.5);
    data["motion"] = json!({"gravityMPerS2": 10.0, "dragPerSecond": 0.0, "maxCellsPerTick": 2});
    let mut w = MaterialWorld::new(7, 24, load(&data).unwrap()).unwrap();
    w.place(3, 1, "test:grain", 20.0).unwrap();
    w.step_physics();
    assert_eq!(w.material(3, 3), Some("test:grain"), "traversal costs at most two substeps");
    assert_eq!(w.vertical_velocity_m_per_s(3, 3), Some(4.0));
    w.place(3, 4, "test:rock", 20.0).unwrap();
    w.step_physics();
    assert_eq!(w.material(3, 3), Some("test:grain"), "a fast parcel cannot tunnel");
    assert_eq!(w.vertical_velocity_m_per_s(3, 3), Some(0.0));
    data["motion"]["maxCellsPerTick"] = json!(5);
    assert!(load(&data).is_err(), "malformed package cannot schedule unlimited movement");
}
