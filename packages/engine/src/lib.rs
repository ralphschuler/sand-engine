//! Deterministic sand physics. This crate has no windowing, GPU, clock,
//! weather-provider, save storage or ecosystem dependencies.
pub mod chunks;
mod grid;
mod linker;
mod physics;
mod types;

pub use grid::{Catalog, Grid};
pub use linker::{link_packages, LinkedCatalog};
pub use physics::{random_index, ParticleField};
pub use types::{element, material, valid_name, validate_catalog, Cell, Material, Motion, Rule};

mod thermal;
pub use thermal::{ThermalCatalog, ThermalWorld};

mod material_v2;
pub use material_v2::{
    AppearanceV2, Behavior, ElementV2, EmissionV2, MaterialCatalogV2, MaterialWorld, OpticsV2,
    PhysicsV2, VisualCellV2,
};

mod motion_v2;

mod light;
pub use light::{LightEmitter, LightField, MAX_LIGHT_EMITTERS, MAX_LIGHT_RADIUS};

mod electricity;
pub use electricity::{ElectricalHeat, ElectricalNetwork, ElectricalNode};
