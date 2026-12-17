use sand_engine::{chunks::CW, ThermalCatalog, ThermalWorld};

fn main() -> std::io::Result<()> {
    for wall in [false, true] {
        let catalog =
            ThermalCatalog::from_json(include_bytes!("../tests/fixtures/thermal-v2.json"))?;
        let mut world = ThermalWorld::new(CW + 12, 12, catalog)?;
        world.place(CW - 3, 3, "demo:ember", 360.0)?;
        world.place(CW + 3, 3, "demo:probe", 20.0)?;
        if wall {
            world.place(CW, 3, "demo:stone", 20.0)?;
        }
        let before = world.energy_j();
        for _ in 0..10 {
            world.step();
        }
        println!(
            "Wall: {wall}, probe: {:.4} °C, Δ energy: {:.3e} J",
            world.temperature_c(CW + 3, 3).unwrap(),
            world.energy_j() - before
        );
    }
    Ok(())
}
