//! What lies on the ground. The table is mirrored by `shaders/litter/litter_kinds.glsl`; a test
//! keeps both in step.

/// Kinds of litter, in mesh order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum LitterKind {
	/// Dead palm leaflet strip, 10-40 cm, grey-brown.
	Leaflet = 0,
	/// Small dry leaf, 5-8 cm, mottled brown.
	Leaf = 1,
	/// Wood chip, a few centimetres.
	Chip = 2,
	/// Twig, 20-45 cm.
	Twig = 3,
	/// Piece of coconut husk.
	Husk = 4,
	/// Stick or branch, 0.5-1.4 m.
	Branch = 5,
	/// Whole dry palm frond, 1.8-2.8 m.
	Frond = 6,
	/// Fallen coconut.
	Coconut = 7,
	/// A stem of a shrub with its leaves, broken off when the shrub was dug out (never scattered:
	/// one variant per stem of every shrub of the catalogue, `plant_pieces`).
	Sprig = 8,
	/// A clump of grass blades of a tussock that was dug out (never scattered).
	Tuft = 9,
}

pub const KIND_COUNT: usize = 10;

impl LitterKind {
	pub const ALL: [LitterKind; KIND_COUNT] = [
		LitterKind::Leaflet,
		LitterKind::Leaf,
		LitterKind::Chip,
		LitterKind::Twig,
		LitterKind::Husk,
		LitterKind::Branch,
		LitterKind::Frond,
		LitterKind::Coconut,
		LitterKind::Sprig,
		LitterKind::Tuft,
	];

	pub fn from_index(index: u32) -> Option<Self> {
		Self::ALL.get(index as usize).copied()
	}

	pub fn info(self) -> &'static KindInfo {
		&KINDS[self as usize]
	}
}

/// Grids the litter is scattered on (cell size in metres): one item at most per cell.
pub const LAYER_CELLS: [f32; 3] = [0.25, 0.6, 1.6];

/// Some fields only mirror the shader table (litter_kinds.glsl) and are read by its test. The pieces
/// of plants (sprigs, tufts) are never scattered: their layer is only a placeholder.
pub struct KindInfo {
	pub name: &'static str,
	pub variants: u32,
	/// Index into LAYER_CELLS.
	#[cfg_attr(not(test), allow(dead_code))]
	pub layer: u32,
	/// Dry mass at scale 1, kg.
	pub mass: f32,
	/// Mass grows with scale to this power (2 for blades, 3 for solid pieces).
	pub mass_power: i32,
	/// Thickness of the collision hull around a thin blade, m (0: the mesh is solid).
	pub thickness: f32,
	/// Flexible: lies along the ground under it instead of as a rigid piece.
	#[cfg_attr(not(test), allow(dead_code))]
	pub drapes: bool,
	/// How easily running water lifts it, 0..1.
	#[cfg_attr(not(test), allow(dead_code))]
	pub mobility: f32,
	/// Range of the random scale of the mesh.
	#[cfg_attr(not(test), allow(dead_code))]
	pub scale: (f32, f32),
}

pub const KINDS: [KindInfo; KIND_COUNT] = [
	KindInfo { name: "palm leaflet", variants: 4, layer: 0, mass: 0.004, mass_power: 2, thickness: 0.006, drapes: true, mobility: 1.0, scale: (0.7, 1.25) },
	KindInfo { name: "dry leaf", variants: 4, layer: 0, mass: 0.0015, mass_power: 2, thickness: 0.008, drapes: false, mobility: 1.0, scale: (0.8, 1.3) },
	KindInfo { name: "wood chip", variants: 3, layer: 0, mass: 0.006, mass_power: 3, thickness: 0.0, drapes: false, mobility: 0.85, scale: (0.7, 1.5) },
	KindInfo { name: "twig", variants: 4, layer: 1, mass: 0.02, mass_power: 3, thickness: 0.0, drapes: false, mobility: 0.8, scale: (0.65, 1.5) },
	KindInfo { name: "coconut husk", variants: 3, layer: 1, mass: 0.08, mass_power: 3, thickness: 0.0, drapes: false, mobility: 0.7, scale: (0.8, 1.2) },
	KindInfo { name: "branch", variants: 3, layer: 2, mass: 0.45, mass_power: 3, thickness: 0.0, drapes: false, mobility: 0.35, scale: (0.65, 1.5) },
	KindInfo { name: "dry palm frond", variants: 3, layer: 2, mass: 1.1, mass_power: 2, thickness: 0.03, drapes: true, mobility: 0.5, scale: (0.8, 1.2) },
	KindInfo { name: "coconut", variants: 2, layer: 2, mass: 1.3, mass_power: 3, thickness: 0.0, drapes: false, mobility: 0.6, scale: (0.9, 1.12) },
	KindInfo { name: "shrub sprig", variants: SPRIG_VARIANTS, layer: 2, mass: 0.1, mass_power: 3, thickness: 0.0, drapes: false, mobility: 1.0, scale: (1.0, 1.0) },
	KindInfo { name: "grass tuft", variants: TUFT_VARIANTS, layer: 0, mass: 0.012, mass_power: 3, thickness: 0.01, drapes: false, mobility: 1.0, scale: (1.0, 1.0) },
];

/// Stems of all shrubs of the flora catalogue (a hibiscus side branch is a stem of its own); a test
/// in `plant_pieces` counts them.
pub const SPRIG_VARIANTS: u32 = 59;
/// Clumps of blades a broken tussock is made of, as meshes to choose from.
pub const TUFT_VARIANTS: u32 = 4;

/// Meshes of all kinds and variants.
pub const MESH_COUNT: usize = 26 + SPRIG_VARIANTS as usize + TUFT_VARIANTS as usize;

/// Index of the first mesh of a kind; variants follow it.
pub fn first_mesh(kind: LitterKind) -> usize {
	KINDS[..kind as usize].iter().map(|info| info.variants as usize).sum()
}

/// Mass of an item at `scale`, kg.
pub fn mass_of(kind: LitterKind, scale: f32) -> f32 {
	let info = kind.info();
	info.mass * scale.powi(info.mass_power)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The value of `#define NAME value` in the shader table.
	fn define(source: &str, name: &str) -> f32 {
		let line = source
			.lines()
			.find(|line| line.trim_start().starts_with(&format!("#define {name} ")))
			.unwrap_or_else(|| panic!("{name} is not defined in litter_kinds.glsl"));
		line.split_whitespace().nth(2).unwrap().trim_end_matches('u').parse().unwrap()
	}

	#[test]
	fn mesh_table_adds_up() {
		let total: u32 = KINDS.iter().map(|info| info.variants).sum();
		assert_eq!(total as usize, MESH_COUNT);
		assert_eq!(first_mesh(LitterKind::Tuft) + TUFT_VARIANTS as usize, MESH_COUNT);
	}

	#[test]
	fn shader_table_matches() {
		let source = include_str!("../../../shaders/litter/litter_kinds.glsl");
		assert_eq!(define(source, "LITTER_KIND_COUNT") as usize, KIND_COUNT);
		assert_eq!(define(source, "LITTER_MESH_COUNT") as usize, MESH_COUNT);
		for (layer, cell) in LAYER_CELLS.iter().enumerate() {
			assert_eq!(define(source, &format!("LITTER_CELL_{layer}")), *cell);
		}
		for kind in LitterKind::ALL {
			let info = kind.info();
			let tag = format!("{:?}", kind).to_uppercase();
			assert_eq!(define(source, &format!("LITTER_{tag}")) as u32, kind as u32);
			assert_eq!(define(source, &format!("LITTER_{tag}_FIRST")) as usize, first_mesh(kind));
			assert_eq!(define(source, &format!("LITTER_{tag}_VARIANTS")) as u32, info.variants);
			assert_eq!(define(source, &format!("LITTER_{tag}_LAYER")) as u32, info.layer);
			assert_eq!(define(source, &format!("LITTER_{tag}_MOBILITY")), info.mobility);
			assert_eq!(define(source, &format!("LITTER_{tag}_SCALE_MIN")), info.scale.0);
			assert_eq!(define(source, &format!("LITTER_{tag}_SCALE_MAX")), info.scale.1);
		}
	}
}
