//! GPU sand and shallow-water simulation.

pub mod beach;
pub mod big_wave;
pub mod dispatch;
pub mod images;
pub mod inventory;
pub mod params;
pub mod resources;
pub mod sand;
pub mod sand_grid;
pub mod sand_relief;
pub mod solver;
pub mod tools;
pub mod water;

pub use resources::SimResources;
pub use solver::Simulation;
