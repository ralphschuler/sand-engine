use sand_engine::{ElectricalNetwork, ElectricalNode};

#[test]
fn finite_source_discharges_and_energy_becomes_heat() {
    let mut grid = ElectricalNetwork::new(0.1).unwrap();
    let source = grid
        .add_node(ElectricalNode::new(1.0, 10.0).unwrap())
        .unwrap();
    let drain = grid
        .add_node(ElectricalNode::new(1.0, 0.0).unwrap())
        .unwrap();
    grid.connect(source, drain, 5.0).unwrap();
    let initial = grid.stored_energy_j();
    for _ in 0..100 {
        grid.step();
    }
    assert!(grid.voltage(source).unwrap() < 10.0);
    assert!(grid.voltage(drain).unwrap() > 0.0);
    assert!(grid.heat_j() > 0.0);
    assert!((initial - grid.stored_energy_j() - grid.heat_j()).abs() < 1e-8);
    assert!((grid.charge_c(source).unwrap() + grid.charge_c(drain).unwrap() - 10.0).abs() < 1e-9);
}

#[test]
fn disconnected_and_invalid_networks_do_not_leak_or_mutate() {
    assert!(ElectricalNetwork::new(0.0).is_err());
    assert!(ElectricalNode::new(0.0, 1.0).is_err());
    assert!(ElectricalNode::new(1.0, f64::NAN).is_err());
    let mut grid = ElectricalNetwork::new(0.1).unwrap();
    let a = grid
        .add_node(ElectricalNode::new(2.0, 12.0).unwrap())
        .unwrap();
    let b = grid
        .add_node(ElectricalNode::new(1.0, 0.0).unwrap())
        .unwrap();
    for resistance in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        assert!(grid.connect(a, b, resistance).is_err());
    }
    assert!(grid.connect(a, a, 1.0).is_err());
    assert!(grid.connect(a, 999, 1.0).is_err());
    for _ in 0..20 {
        grid.step()
    }
    assert_eq!(grid.voltage(a), Some(12.0));
    assert_eq!(grid.voltage(b), Some(0.0));
    assert_eq!(grid.heat_j(), 0.0);
    grid.connect(a, b, 1.0).unwrap();
    assert!(grid.connect(b, a, 1.0).is_err());
    assert!(grid.disconnect(a, b));
    assert!(!grid.disconnect(a, b));
    grid.step();
    assert_eq!(grid.voltage(a), Some(12.0));
}

#[test]
fn simultaneous_edges_are_conservative_and_order_independent() {
    fn build(reverse: bool) -> ElectricalNetwork {
        let mut g = ElectricalNetwork::new(0.5).unwrap();
        for (c, v) in [(1., 20.), (2., 0.), (3., -5.), (1., 4.)] {
            g.add_node(ElectricalNode::new(c, v).unwrap()).unwrap();
        }
        let mut edges = vec![(0, 1, 1.), (0, 2, 1.), (0, 3, 1.), (1, 2, 3.)];
        if reverse {
            edges.reverse()
        }
        for (a, b, r) in edges {
            g.connect(a, b, r).unwrap()
        }
        g
    }
    let (mut a, mut b) = (build(false), build(true));
    let energy = a.stored_energy_j();
    let charge = (0..4).map(|i| a.charge_c(i).unwrap()).sum::<f64>();
    for _ in 0..1000 {
        a.step();
        b.step();
        assert!((a.stored_energy_j() + a.heat_j() - energy).abs() < 1e-7);
        assert!(((0..4).map(|i| a.charge_c(i).unwrap()).sum::<f64>() - charge).abs() < 1e-8);
        for i in 0..4 {
            assert_eq!(a.voltage(i), b.voltage(i));
            assert!((-5.0..=20.0).contains(&a.voltage(i).unwrap()));
        }
    }
}

#[test]
fn low_resistance_converges_without_charge_oscillation() {
    let mut g = ElectricalNetwork::new(1.0).unwrap();
    let a = g.add_node(ElectricalNode::new(1.0, 10.0).unwrap()).unwrap();
    let b = g.add_node(ElectricalNode::new(1.0, 0.0).unwrap()).unwrap();
    g.connect(a, b, 0.000001).unwrap();
    let mut diff = 10.0;
    for _ in 0..10 {
        g.step();
        let next = (g.voltage(a).unwrap() - g.voltage(b).unwrap()).abs();
        assert!(next < diff || next < 1e-12);
        diff = next;
    }
    assert!(diff < 1e-6);
}

#[test]
fn insulating_gap_conducts_only_above_breakdown_voltage() {
    let mut g = ElectricalNetwork::new(0.1).unwrap();
    let a = g.add_node(ElectricalNode::new(1.0, 12.0).unwrap()).unwrap();
    let b = g.add_node(ElectricalNode::new(1.0, 0.0).unwrap()).unwrap();
    let c = g.add_node(ElectricalNode::new(1.0, 5.0).unwrap()).unwrap();
    g.connect_breakdown(a, b, 1.0, 10.0).unwrap();
    g.connect_breakdown(b, c, 1.0, 10.0).unwrap();
    let total = g.stored_energy_j();
    g.step();
    assert!(g.voltage(b).unwrap() > 0.0);
    assert_eq!(g.voltage(c), Some(5.0));
    assert!((g.stored_energy_j() + g.heat_j() - total).abs() < 1e-10);
    for _ in 0..100 {
        g.step()
    }
    let stopped = g.voltage(a);
    g.step();
    assert_eq!(stopped, g.voltage(a));
    assert!(g.connect_breakdown(a, c, 1.0, f64::NAN).is_err());
}

#[test]
fn tick_returns_local_dissipation_without_creating_energy() {
    let mut g = ElectricalNetwork::new(0.1).unwrap();
    for (c, v) in [(1., 20.), (2., 0.), (3., -5.), (1., 4.)] {
        g.add_node(ElectricalNode::new(c, v).unwrap()).unwrap();
    }
    for (a, b, r) in [(0, 1, 1.), (0, 2, 1.), (0, 3, 1.), (1, 2, 3.)] {
        g.connect(a, b, r).unwrap()
    }
    let before = g.stored_energy_j();
    let step = g.step_with_heat();
    let sum = step.iter().map(|edge| edge.joules).sum::<f64>();
    assert_eq!(step.len(), 4);
    assert!(step.iter().all(|edge| edge.joules > 0. && edge.a < edge.b));
    assert!((sum - g.heat_j()).abs() < 1e-10);
    assert!((before - g.stored_energy_j() - sum).abs() < 1e-10);
    g.disconnect(0, 1);
    assert!(g
        .step_with_heat()
        .iter()
        .all(|edge| (edge.a, edge.b) != (0, 1)));
}

#[test]
fn a_fast_circuit_does_not_slow_an_unconnected_circuit() {
    fn grid(fast: bool) -> ElectricalNetwork {
        let mut g = ElectricalNetwork::new(0.1).unwrap();
        for voltage in [10., 0., 10., 0.] {
            g.add_node(ElectricalNode::new(1.0, voltage).unwrap())
                .unwrap();
        }
        g.connect(0, 1, 10.).unwrap();
        if fast {
            g.connect(2, 3, 0.000001).unwrap();
        }
        g
    }
    let (mut reference, mut other) = (grid(false), grid(true));
    let energy = other.stored_energy_j();
    for _ in 0..50 {
        reference.step();
        other.step();
        assert!((reference.voltage(0).unwrap() - other.voltage(0).unwrap()).abs() < 1e-12);
        assert!((energy - other.stored_energy_j() - other.heat_j()).abs() < 1e-8);
    }
}
