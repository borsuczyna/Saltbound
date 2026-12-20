//! The forest floor scans the game embeds (assets/ground, CC0, see assets/ground/LICENSES.md), in the
//! order of their layers in the texture arrays; mirrors FLOOR_HUMUS, FLOOR_LITTER and FLOOR_SANDY in
//! shaders/terrain/floor/floor_textures.glsl.

pub struct FloorSet {
	pub name: &'static str,
	pub albedo: &'static [u8],
	pub normal: &'static [u8],
	pub surface: &'static [u8],
	/// Metres one repeat of the scan covers on the ground (as published).
	pub tile: f32,
	/// Metres between the lowest and the highest point of its height map.
	pub relief: f32,
}

macro_rules! floor_set {
	($name:literal, $tile:expr, $relief:expr) => {
		FloorSet {
			name: $name,
			albedo: include_bytes!(concat!("../../../../assets/ground/", $name, "/albedo.jpg")),
			normal: include_bytes!(concat!("../../../../assets/ground/", $name, "/normal.jpg")),
			surface: include_bytes!(concat!("../../../../assets/ground/", $name, "/surface.jpg")),
			tile: $tile,
			relief: $relief,
		}
	};
}

/// Grey-brown humus with scattered dead leaves and twigs (ambientCG Ground023), dense dry leaf litter
/// with twigs and dead grass (Poly Haven forest_leaves_04), sandy soil with small leaves (Poly Haven
/// park_dirt).
pub const FLOOR_SETS: [FloorSet; 3] = [
	floor_set!("humus_leaves", 2.0, 0.018),
	floor_set!("leaf_litter", 1.5, 0.035),
	floor_set!("sandy_soil", 3.0, 0.012),
];
