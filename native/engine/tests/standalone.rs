use sand_engine::{Catalog, Cell, Grid};

const CATALOG: &[u8] = br#"{
  "version":1,"water":1,
  "materials":[
    {"id":0,"name":"SAND","motion":"grain","density":120,"palette":[123]},
    {"id":1,"name":"WATER","motion":"liquid","density":100,"palette":[456]},
    {"id":2,"name":"CLAY","motion":"solid","density":130,"palette":[789]},
    {"id":3,"name":"WETCLAY","motion":"solid","density":140,"palette":[987]}
  ],
  "reactions":[{"input":2,"contact":1,"output":3,"contact_ticks":3}]
}"#;

#[test]
fn gravity_and_contact_without_any_app_services() {
    fn run() -> Vec<Cell> {
        let catalog = Catalog::from_json(CATALOG).unwrap();
        let mut world = Grid::new(32, 24, 42, catalog).unwrap();
        assert!(!world.place(32, 1, Cell::Rock));
        assert!(!world.place(1, 1, Cell::Sand(60)));
        for x in 0..32 {
            assert!(world.place(x, 20, Cell::Rock));
        }
        for y in 15..20 {
            assert!(world.place(15, y, Cell::Rock));
            assert!(world.place(18, y, Cell::Rock));
        }
        assert!(world.place(4, 2, Cell::Sand(0)));
        assert!(world.place(16, 19, Cell::Water));
        assert!(world.place(17, 19, Cell::Body(2)));
        world.step();
        assert_eq!(world.cell(17, 19), Some(Cell::Body(2)));
        for _ in 0..32 {
            world.step();
        }
        assert_eq!(world.cell(4, 19), Some(Cell::Sand(0)));
        assert_eq!(world.cell(17, 19), Some(Cell::Body(3)));
        world.cells().to_vec()
    }
    assert_eq!(run(), run());
}

#[test]
fn invalid_catalog_and_grid_are_rejected() {
    assert!(
        Catalog::from_json(br#"{"version":2,"water":8,"materials":[],"reactions":[]}"#).is_err()
    );
    let catalog = Catalog::from_json(CATALOG).unwrap();
    assert!(Grid::new(0, 24, 42, catalog).is_err());
}

const BANK: &[u8] = br#"{"version":1,"id":"river","materials":[
  {"key":"ore","motion":"solid","density":145,"palette":[1]},
  {"key":"washed","motion":"solid","density":141,"palette":[2]}
],"reactions":[{"input":"ore","contact":"hill:ore","output":"washed","contact_ticks":3}]}"#;
const HILL: &[u8] = br#"{"version":1,"id":"hill","materials":[
  {"key":"ore","motion":"solid","density":121,"palette":[3]}
]}"#;

#[test]
fn independent_json_packages_link_by_name_before_running() {
    let source = Catalog::from_json(CATALOG).unwrap();
    let a = sand_engine::link_packages(&source, &[BANK, HILL]).unwrap();
    let b = sand_engine::link_packages(&source, &[HILL, BANK]).unwrap();
    assert_eq!(a.slot_names(), b.slot_names());
    a.verify_slots(b.slot_names()).unwrap();
    let mut stale = a.slot_names().to_vec();
    stale.swap(4, 5);
    assert!(a.verify_slots(&stale).is_err());
    let wet = a.slot("river:washed").unwrap();
    let input = a.slot("river:ore").unwrap();
    let contact = a.slot("hill:ore").unwrap();
    assert_ne!(input, contact);
    let mut grid = Grid::new(8, 8, 5, a.into_catalog()).unwrap();
    assert!(grid.place(4, 4, Cell::Body(input)));
    assert!(grid.place(3, 4, Cell::Body(contact)));
    grid.step();
    assert_eq!(grid.cell(4, 4), Some(Cell::Body(input)));
    grid.step();
    grid.step();
    assert_eq!(grid.cell(4, 4), Some(Cell::Body(wet)));
    assert!(sand_engine::link_packages(&source, &[BANK]).is_err());
    assert!(sand_engine::link_packages(&source, &[HILL, HILL]).is_err());
}
