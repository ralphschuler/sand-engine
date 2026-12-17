use sand_engine::{chunks::CW, MaterialCatalogV2, MaterialWorld};
use serde_json::json;

const FIXTURE: &str = include_str!("fixtures/material-v2.json");
fn world() -> MaterialWorld {
    MaterialWorld::new(
        100,
        8,
        MaterialCatalogV2::from_json("materials.json", FIXTURE.as_bytes()).unwrap(),
    )
    .unwrap()
}

#[test]
fn material_rules_wet_then_rust_only_the_matching_particle() {
    let mut world = world();
    world.place(CW - 1, 0, "demo:iron", 25.).unwrap();
    world.place(CW, 0, "demo:water", 25.).unwrap();
    world.place(0, 3, "demo:iron", 25.).unwrap();
    assert_eq!(world.field(CW - 1, 0, "demo:wetness"), Some(json!(0.0)));
    world.step();
    assert_eq!(world.field(CW - 1, 0, "demo:wetness"), Some(json!(0.0)));
    world.step();
    assert_eq!(world.field(CW - 1, 0, "demo:wetness"), Some(json!(0.9)));
    world.step();
    assert_eq!(world.material(CW - 1, 0), Some("demo:iron"));
    world.step();
    assert_eq!(world.material(CW - 1, 0), Some("demo:rust"));
    assert_eq!(world.material(0, 3), Some("demo:iron"));
    assert_eq!(world.field(0, 3, "demo:wetness"), Some(json!(0.0)));
}

#[test]
fn contact_resets_when_adjacency_breaks_but_values_move_with_cells() {
    let mut world = world();
    world.place(4, 0, "demo:iron", 25.).unwrap();
    world.place(5, 0, "demo:water", 25.).unwrap();
    world.step();
    world.move_cell((5, 0), (6, 0)).unwrap();
    world.step();
    world.move_cell((6, 0), (5, 0)).unwrap();
    world.step();
    assert_eq!(world.field(4, 0, "demo:wetness"), Some(json!(0.0)));
    world.step();
    world.move_cell((4, 0), (1, 1)).unwrap();
    assert_eq!(world.field(1, 1, "demo:wetness"), Some(json!(0.9)));
}

#[test]
fn rejects_bad_result_with_path_and_rule_id() {
    let json = FIXTURE.replace("\"demo:wetness\": 0.9", "\"demo:wetness\": 9");
    let err = MaterialCatalogV2::from_json("mods/test.json", json.as_bytes())
        .err()
        .unwrap()
        .to_string();
    assert!(
        err.contains("mods/test.json")
            && err.contains("demo:wet_iron")
            && err.contains("demo:wetness")
    );
}

#[test]
fn competing_rules_have_stable_priority_and_tie_breaks() {
    fn run(reversed: bool) -> f64 {
        let mut package: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let rules = package["reactions"].as_array_mut().unwrap();
        rules.retain(|rule| rule["id"] == "demo:wet_iron");
        let mut best = rules[0].clone();
        best["id"] = json!("demo:a_winner");
        best["priority"] = json!(100);
        best["result"]["setFields"]["demo:wetness"] = json!(0.7);
        let mut tied = best.clone();
        tied["id"] = json!("demo:z_loser");
        tied["result"]["setFields"]["demo:wetness"] = json!(0.1);
        rules.extend([best, tied]);
        if reversed {
            rules.reverse();
        }
        let catalog =
            MaterialCatalogV2::from_json("test.json", &serde_json::to_vec(&package).unwrap())
                .unwrap();
        let mut world = MaterialWorld::new(8, 8, catalog).unwrap();
        world.place(2, 0, "demo:iron", 25.).unwrap();
        world.place(3, 0, "demo:water", 25.).unwrap();
        world.step();
        world.step();
        world.field(2, 0, "demo:wetness").unwrap().as_f64().unwrap()
    }
    assert_eq!(run(false), 0.7);
    assert_eq!(run(true), 0.7);
}
