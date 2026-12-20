//! GPU sand and shallow-water simulation.

pub mod beach;
pub mod big_wave;
pub mod climate;
pub mod dispatch;
pub mod resources;
pub mod sand;
pub mod solver;
pub mod tools;

pub use resources::SimResources;
pub use solver::Simulation;
