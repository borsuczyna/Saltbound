//! The rock field: granite boulders and cobbles placed along the shore like in the reference film.
//!
//! - `archetypes`: the procedural shape families (baked to a distance atlas on the GPU),
//! - `placement`: deterministic placement in the shore frame of the spawn point,
//! - `sand_bed`: volume-conserving bowls and rims stamped into the initial (coarse) sand,
//! - `collision_shape`, `shape_noise`: the exact surfaces of the archetypes on the CPU, from which
//!   the bodies take their colliders (`src/physics/rock_bodies.rs`),
//! - `handling`, `interaction`: lifting, carrying and throwing with E, and the per-frame glue
//!   between the player, the bodies and the GPU,
//! - `sand_contact`: the old sand detail requests of the rocks, now always empty (the sim prints
//!   rocks from their motion).
//!
//! The GPU side lives in `src/renderer/rocks/` and `shaders/common/rock_field.glsl`.

pub mod archetypes;
pub mod collision_shape;
pub mod handling;
pub mod interaction;
pub mod placement;
pub mod sand_bed;
pub mod sand_contact;
pub mod shape_noise;

use glam::{Quat, Vec2, Vec3};

use crate::world::island::Island;

/// One placed rock.
#[derive(Clone, Copy, Debug)]
pub struct RockInstance {
	pub archetype: usize,
	/// World centre of the archetype's local box.
	pub center: Vec3,
	/// Local -> world rotation.
	pub rotation: Quat,
	/// Metres per local unit.
	pub scale: f32,
	/// Bounding sphere radius around `center` (m).
	pub radius: f32,
	pub mass: f32,
	/// Light enough to lift and throw.
	pub movable: bool,
	pub colour_seed: f32,
	pub tint: f32,
	pub lichen: f32,
	/// Horizontal half extents of the footprint along the rock's local x and z (m).
	pub footprint: [f32; 2],
	/// Rotation about the vertical axis (rad), used for the footprint.
	pub yaw: f32,
	/// Depth of the rock's base below the surrounding sand (m).
	pub embed_depth: f32,
	/// Tile of the wetness atlas owned by this rock.
	pub wetness_tile: u32,
	/// How the rock moves right now; read by the sand (prints, furrows) and the water (displacement).
	pub motion: RockMotion,
}

/// Motion of one rock as the GPU simulation sees it (see `RockInstance.linearVelocity` in rock_field.glsl).
#[derive(Clone, Copy, Debug, Default)]
pub struct RockMotion {
	/// Velocity of the centre (m/s).
	pub linear: Vec3,
	/// Angular velocity (rad/s, world axes).
	pub angular: Vec3,
	/// Seconds since the rock last moved; 0 while it moves.
	pub still_seconds: f32,
	/// A scenery boulder that never moves and prints nothing (swash: `sandsim_frozen`).
	pub fixed: bool,
}

pub struct RockField {
	pub instances: Vec<RockInstance>,
}

impl RockField {
	/// Places the rocks of an island (deterministic per seed).
	pub fn generate(island: &Island, seed: u32) -> Self {
		Self { instances: placement::place(island, seed) }
	}

	/// Stamps the bowls and rims of every rock into the initial terrain texels (r = sand height).
	pub fn stamp_sand(&self, texels: &mut [[f32; 4]], resolution: usize, domain_size: f32) {
		sand_bed::stamp_bowls(texels, resolution, domain_size, &self.instances);
	}

	/// The rock closest to `point` (horizontal distance), if any.
	pub fn nearest(&self, point: Vec3) -> Option<&RockInstance> {
		self.instances.iter().min_by(|a, b| {
			let distance = |rock: &RockInstance| Vec2::new(rock.center.x - point.x, rock.center.z - point.z).length_squared();
			distance(a).total_cmp(&distance(b))
		})
	}
}
