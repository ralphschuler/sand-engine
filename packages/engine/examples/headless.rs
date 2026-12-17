//! Small standalone demonstration; no Sandclock app or display initialization.
use sand_engine::{link_packages, Catalog, Cell, Grid};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = Catalog::from_json(include_bytes!("data/base.json"))?;
    let river = include_bytes!("data/river.json");
    let hill = include_bytes!("data/hill.json");
    let packages = link_packages(&base, &[river, hill])?;
    let reversed = link_packages(&base, &[hill, river])?;
    packages.verify_slots(reversed.slot_names())?;
    let ore = packages.slot("river:ore").ok_or("missing river:ore")?;
    let reactant = packages.slot("hill:ore").ok_or("missing hill:ore")?;
    let washed = packages
        .slot("river:washed")
        .ok_or("missing river:washed")?;
    assert_ne!(ore, reactant);
    let mut scene = Grid::new(24, 16, 42, packages.into_catalog())?;
    for x in 0..24 {
        scene.place(x, 15, Cell::Rock);
    }
    for x in 4..12 {
        scene.place(x, 1, Cell::Sand(0));
    }
    scene.place(16, 14, Cell::Body(ore));
    scene.place(17, 14, Cell::Body(reactant));
    for _ in 0..32 {
        scene.step();
    }
    assert_eq!(scene.cell(16, 14), Some(Cell::Body(washed)));
    println!("32 ticks; river:ore + hill:ore → river:washed; stable slot order.");
    for row in scene.cells().chunks(24) {
        let line: String = row
            .iter()
            .map(|c| match *c {
                Cell::Air => ' ',
                Cell::Rock => '█',
                Cell::Sand(_) => '·',
                Cell::Body(id) if id == washed => 'W',
                Cell::Body(_) => '+',
                Cell::Water => '~',
                Cell::Gas(_) => '^',
                Cell::Seed => '*',
            })
            .collect();
        println!("{line}");
    }
    Ok(())
}
