use sand_engine::{MaterialCatalogV2, MaterialWorld};
use serde_json::{json, Value};

fn catalog() -> MaterialCatalogV2 {
    let source = json!({
        "version":2, "ambientC":20.0,"tickSeconds":0.1,"cellVolumeM3":0.000001,
        "elements":{
            "foreign:smoke":{"behavior":"gas","physics":{"densityKgPerM3":0.6,"friction":0.1},"thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":1000}},
            "foreign:heavy_gas":{"behavior":"gas","physics":{"densityKgPerM3":2.5,"friction":0.1},"thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":1000}},
            "foreign:sand":{"behavior":"powder","physics":{"densityKgPerM3":1500,"friction":0.1},"thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":800}},
            "foreign:sticky":{"behavior":"powder","physics":{"densityKgPerM3":1500,"friction":1.0},"thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":800}},
            "foreign:water":{"behavior":"liquid","physics":{"densityKgPerM3":1000,"friction":0.1},"thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":4000}},
            "foreign:rock":{"behavior":"solid","physics":{"densityKgPerM3":2300,"friction":1.0},"thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":900}}
        }
    });
    MaterialCatalogV2::from_json("core.json", &serde_json::to_vec(&source).unwrap()).unwrap()
}

#[test]
fn material_properties_drive_buoyancy_gravity_and_cell_mass() {
    let mut w = MaterialWorld::new(12, 10, catalog()).unwrap();
    w.place(2, 4, "foreign:smoke", 42.0).unwrap();
    w.place(5, 4, "foreign:heavy_gas", 33.0).unwrap();
    w.place(9, 4, "foreign:sand", 29.0).unwrap();
    w.place(10, 4, "foreign:rock", 26.0).unwrap();
    assert!((w.mass_kg(9, 4).unwrap() - 0.0015).abs() < 1e-14);
    w.step_physics();
    assert_eq!(w.material(2, 3), Some("foreign:smoke"));
    assert_eq!(w.field(2, 3, "core:temperatureC"), Some(json!(42.0)));
    assert_eq!(w.material(5, 5), Some("foreign:heavy_gas"));
    assert_eq!(w.material(9, 5), Some("foreign:sand"));
    assert_eq!(w.material(10, 4), Some("foreign:rock"));
}

#[test]
fn dense_grain_displaces_water_and_retains_thermal_state() {
    let mut w = MaterialWorld::new(9, 4, catalog()).unwrap();
    w.place(4, 2, "foreign:sand", 125.0).unwrap();
    w.place(4, 3, "foreign:water", 20.0).unwrap();
    for x in [3, 5] {
        w.place(x, 3, "foreign:rock", 20.0).unwrap();
    }
    w.step_physics();
    assert_eq!(w.material(4, 3), Some("foreign:sand"));
    assert_eq!(w.material(4, 2), Some("foreign:water"));
    assert_eq!(w.field(4, 3, "core:temperatureC"), Some(Value::from(125.0)));
}

#[test]
fn lateral_slip_depends_on_friction() {
    let mut w = MaterialWorld::new(10, 6, catalog()).unwrap();
    w.place(2, 2, "foreign:sticky", 20.0).unwrap();
    w.place(7, 2, "foreign:sand", 20.0).unwrap();
    for x in [2, 7] {
        w.place(x, 3, "foreign:rock", 20.0).unwrap();
    }
    for _ in 0..5 {
        w.step_physics();
    }
    assert_eq!(w.material(2, 2), Some("foreign:sticky"));
    assert!(matches!(
        w.material(6, 5).or(w.material(8, 5)),
        Some("foreign:sand")
    ));
}

#[test]
fn material_passes_color_and_optics_to_renderer_without_owning_ui() {
    let source = json!({
        "version":2, "ambientC":20.0,"tickSeconds":0.1,"cellVolumeM3":0.000001,
        "elements":{
            "foreign:glow":{"behavior":"solid",
                "appearance":{"colorRange":["#112233","#112233"]},
                "optics":{"opaque":true,"emission":{"color":[255,100,20],"intensity":180,"radius":8}},
                "physics":{"densityKgPerM3":1000,"friction":0.5},
                "thermal":{"conductivityWPerMK":0.0,"specificHeatJPerKgK":900}
            }
        }
    });
    let package =
        MaterialCatalogV2::from_json("core.json", &serde_json::to_vec(&source).unwrap()).unwrap();
    let mut w = MaterialWorld::new(72, 10, package).unwrap();
    w.place(64, 5, "foreign:glow", 20.0).unwrap();
    let samples: Vec<_> = w.visual_cells().collect();
    assert_eq!(samples[0].position, (64, 5));
    assert_eq!(samples[0].color, [17, 34, 51]);
    assert!(samples[0].optics.opaque);
    assert_eq!(samples[0].optics.emission.unwrap().intensity, 180);
    let mut invalid = source;
    invalid["elements"]["foreign:glow"]["optics"]["emission"]["radius"] = json!(0);
    assert!(
        MaterialCatalogV2::from_json("core.json", &serde_json::to_vec(&invalid).unwrap()).is_err()
    );
}
