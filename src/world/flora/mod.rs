//! Procedural vegetation of the island: palms, young palms, beach shrubs and grass tussocks.
//!
//! - `species`: the catalogue of models and the detail of their mesh levels;
//! - `trunk`, `roots`, `crown_base`, `frond`, `palm`, `shrub`: the seeded generators behind them
//!   (`mesh`, `random`);
//! - `library`: every model at every level in one vertex/index list for the renderer;
//! - `placement`, `grass`, `colliders`: where they grow on an island, and the trunks' colliders;
//! - `broken`: shrubs and tussocks that were dug out and fell apart (read back from the GPU).
//!
//! Rendering lives in src/renderer/flora and shaders/flora; docs/flora.md has the overview.

pub mod broken;
pub mod colliders;
pub mod crown_base;
pub mod frond;
pub mod grass;
pub mod library;
pub mod mesh;
pub mod palm;
pub mod placement;
pub mod random;
pub mod roots;
pub mod shrub;
pub mod species;
pub mod trunk;

#[cfg(test)]
mod tests;

pub use library::FloraLibrary;
pub use species::LeafletShape;
pub use placement::{plant, FloraPlanting, PlantInstance, PlantingInput};
