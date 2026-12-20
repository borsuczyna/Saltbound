//! Player sand tools (dig / deposit / push) and the carried sand volume.

use glam::{Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolMode {
	None = 0,
	Dig = 1,
	Deposit = 2,
	Push = 3,
	Grab = 4,
}

/// One frame's tool application, handed to the GPU solver.
#[derive(Clone, Copy)]
pub struct ToolCommand {
	pub mode: ToolMode,
	pub center: Vec2,
	pub radius: f32,
	/// Dig depth (m), deposit peak height (m) push depth (m), or grab hit flag.
	pub amount: f32,
	pub direction: Vec2,
	// ---- Grab (sand clumps) ----
	/// World point the held clump follows: the reticle's sand hit, or a point along the view
	/// ray when the reticle misses the sand (`amount` = 0).
	pub aim_point: Vec3,
	/// Camera yaw (rad) about +Y, `atan2(forward.x, forward.z)`; orients box-shaped cuts.
	pub aim_yaw: f32,
}

impl ToolCommand {
	pub const NONE: ToolCommand = ToolCommand {
		mode: ToolMode::None,
		center: Vec2::ZERO,
		radius: 1.0,
		amount: 0.0,
		direction: Vec2::ZERO,
		aim_point: Vec3::ZERO,
		aim_yaw: 0.0,
	};
}

/// Sand carried by the player, in cubic metres. There is no carrying limit: everything dug is
/// kept and can be deposited again, so the sand volume of the beach is conserved.
#[derive(Default)]
pub struct Inventory {
	pub carried_volume: f32,
}

impl Inventory {
	/// Adds sand removed by digging.
	pub fn add(&mut self, volume: f32) {
		self.carried_volume += volume;
	}

	pub fn take(&mut self, volume: f32) -> f32 {
		let taken = volume.min(self.carried_volume);
		self.carried_volume -= taken;
		taken
	}
}

/// Volume integral of the deposit profile `(1 - r/R)^1.2` over a disc of radius R, in
/// units of (peak height × m²): 2π R² / ((p+1)(p+2)).
pub fn deposit_profile_integral(radius: f32) -> f32 {
	let exponent = 1.2;
	2.0 * std::f32::consts::PI * radius * radius / ((exponent + 1.0) * (exponent + 2.0))
}
