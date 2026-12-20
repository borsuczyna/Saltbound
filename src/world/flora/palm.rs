//! A whole coconut palm: the trunk (`trunk.rs`), a crown of pinnate fronds (`frond.rs`) set in a
//! spiral by the golden angle, the youngest standing up as a closed spear, the oldest bending
//! down, dead brown fronds hanging along the trunk below them, and bunches of coconuts at the
//! frond bases; under the crown the fibrous leaf sheaths and old frond stubs (`crown_base.rs`),
//! at the foot the root plate (`roots.rs`). A young palm is a short bole with up-swept fronds and
//! a skirt of dry ones that reach the ground. Local frame: foot at the origin, the trunk leaning
//! towards +X.

use glam::{Quat, Vec3};

use super::crown_base::{build_boots, build_sheath, CrownFrame, FrondBase, SheathDetail};
use super::frond::{build_frond, FrondDetail, FrondParams};
use super::mesh::{Material, MeshBuilder, VertexInput, Wind};
use super::random::FloraRng;
use super::roots::{build_roots, RootDetail};
use super::trunk::{build_trunk, TrunkAxis, TrunkDetail, TrunkParams, TrunkSurface};

const GOLDEN_ANGLE: f32 = 2.399_963;

/// Everything that shapes one palm variant.
#[derive(Clone, Copy, Debug)]
pub struct PalmParams {
	pub seed: u64,
	pub trunk: TrunkParams,
	pub green_fronds: u32,
	pub dry_fronds: u32,
	pub frond_length: f32,
	pub leaflet_length: f32,
	pub leaflet_width: f32,
	/// Upward sweep of the whole crown: young palms hold their fronds up.
	pub sweep: f32,
	pub coconuts: u32,
	/// Overall colour of the green fronds.
	pub tint: Vec3,
}

/// Level of detail of a palm mesh.
#[derive(Clone, Copy, Debug)]
pub struct PalmDetail {
	pub trunk: TrunkDetail,
	pub frond: FrondDetail,
	/// Sides of a coconut (0: no coconuts).
	pub coconut_sides: u32,
	pub roots: RootDetail,
	pub sheath: SheathDetail,
}

/// Crown of a built palm, local metres: centre and radius, for lighting and culling.
#[derive(Clone, Copy, Debug)]
pub struct CrownShape {
	pub centre: Vec3,
	pub radius: f32,
}

pub fn build_palm(mesh: &mut MeshBuilder, params: &PalmParams, detail: &PalmDetail) -> (TrunkAxis, CrownShape) {
	let mut rng = FloraRng::new(params.seed);
	let mut axis_rng = rng.fork(1);
	let axis = params.trunk.axis(&mut axis_rng);
	let surface = TrunkSurface::new(&mut rng.fork(4));
	let bark_tint = Vec3::new(1.0, 1.0, 1.0) * rng.range(0.9, 1.1);
	build_trunk(mesh, &params.trunk, &axis, &surface, detail.trunk, bark_tint);
	// Only an old palm's bole stands on a visible root plate.
	if detail.roots.thick + detail.roots.thin > 0 && params.trunk.height > 2.0 {
		build_roots(mesh, &params.trunk, &axis, &surface, detail.roots, &mut rng.fork(5));
	}

	let top = axis.top();
	// The crown stands nearly upright whatever the trunk does.
	let crown_up = (axis.top_tangent() + Vec3::Y * 2.0).normalize();
	let crown_turn = Quat::from_rotation_arc(Vec3::Y, crown_up);
	let frame = CrownFrame { top, turn: crown_turn, radius: params.trunk.radius_at(axis.length() - 0.05), shaft: axis.length() };
	let mut sheath_rng = rng.fork(6);
	let mut reach: f32 = 0.0;
	let crown_rng = rng.fork(2);
	let total = params.green_fronds.max(1);
	for index in 0..params.green_fronds {
		let mut frond_rng = crown_rng.fork(10 + index);
		let age = (index as f32 + 0.5) / total as f32;
		let frond = green_frond(params, index, age, &mut frond_rng);
		let local_base = frond_base(index, age, params.trunk.top_radius);
		build_frond(mesh, top + crown_turn * local_base, &turned(&frond, crown_turn), &detail.frond, &mut frond_rng);
		if detail.sheath.rows > 0 && index > 0 {
			let base = FrondBase { position: local_base, azimuth: index as f32 * GOLDEN_ANGLE, age };
			build_sheath(mesh, &frame, &base, detail.sheath, &mut sheath_rng);
		}
		reach = reach.max(frond.length * 0.85);
	}
	build_boots(mesh, &frame, params.trunk.collar, detail.sheath, &mut rng.fork(7));
	for index in 0..params.dry_fronds {
		let mut frond_rng = crown_rng.fork(100 + index);
		let frond = dry_frond(params, index, &mut frond_rng);
		let age = 1.0 + 0.15 * index as f32 / params.dry_fronds.max(1) as f32;
		let base = top + crown_turn * frond_base(params.green_fronds + index, age, params.trunk.top_radius);
		build_frond(mesh, base, &turned(&frond, crown_turn), &detail.frond, &mut frond_rng);
	}
	if detail.coconut_sides > 0 && params.coconuts > 0 {
		build_coconuts(mesh, params, top, crown_turn, detail.coconut_sides, &mut rng.fork(3));
	}

	let centre = top + crown_up * (0.25 + 0.15 * params.sweep) * reach.max(1.0);
	(axis, CrownShape { centre, radius: reach.max(1.0) })
}

/// Where frond `index` leaves the crown: a tight spiral, older fronds lower and further out.
fn frond_base(index: u32, age: f32, radius: f32) -> Vec3 {
	let azimuth = index as f32 * GOLDEN_ANGLE;
	let out = radius * (0.55 + 0.35 * age.min(1.0));
	Vec3::new(azimuth.cos() * out, 0.25 - 0.55 * age, azimuth.sin() * out)
}

fn green_frond(params: &PalmParams, index: u32, age: f32, rng: &mut FloraRng) -> FrondParams {
	let spear = index == 0;
	let young_growth = (age * 4.0).min(1.0);
	let length = params.frond_length * (0.45 + 0.55 * young_growth) * rng.range(0.9, 1.08);
	// Young fronds stand up, old ones spread and droop; a young palm sweeps all of them up.
	let elevation = (1.3 - 1.55 * age.powf(0.85)) + params.sweep * (1.0 - age) * 0.45 + rng.range(-0.08, 0.08);
	let droop = (0.3 + 1.1 * age) * (1.0 - 0.35 * params.sweep) * rng.range(0.85, 1.15);
	let tint = params.tint * Vec3::new(1.0 + 0.12 * age, 1.0, 1.0 - 0.15 * age) * rng.range(0.92, 1.08);
	FrondParams {
		length,
		petiole: if spear { 0.12 } else { 0.18 },
		elevation: if spear { 1.42 } else { elevation },
		droop: if spear { 0.1 } else { droop },
		curl: rng.range(-0.25, 0.25),
		heading: index as f32 * GOLDEN_ANGLE,
		leaflet_length: params.leaflet_length * if spear { 0.55 } else { 0.85 + 0.15 * young_growth },
		leaflet_width: if spear { 0.03 } else { params.leaflet_width },
		leaflet_angle: if spear { 0.18 } else { rng.range(0.95, 1.15) },
		// Young fronds hold their leaflets up in a V, old ones let them fall.
		fold: if spear { 0.05 } else { -0.3 + 1.05 * age + rng.range(-0.08, 0.08) },
		crease: if spear { 0.6 } else { 0.42 },
		hang: if spear { 0.05 } else { 0.28 + 0.45 * age },
		ragged: if age > 0.75 { 0.06 } else { 0.015 },
		dry: false,
		tint,
		sway: 1.0,
		// Low, old fronds lie in the shade of the young ones above them.
		inner_shade: 0.62 - 0.3 * age,
	}
}

fn dry_frond(params: &PalmParams, index: u32, rng: &mut FloraRng) -> FrondParams {
	let young = params.sweep > 0.5;
	let length = params.frond_length * rng.range(0.8, 1.0);
	let brown = Vec3::new(1.0, 0.92, 0.8) * rng.range(0.8, 1.15);
	FrondParams {
		length,
		petiole: 0.15,
		// Dead fronds hang down along the trunk; on a young palm they lie out over the ground.
		elevation: if young { rng.range(-0.55, -0.15) } else { rng.range(-1.35, -1.05) },
		droop: if young { rng.range(0.5, 0.9) } else { rng.range(0.1, 0.3) },
		curl: rng.range(-0.5, 0.5),
		heading: (params.green_fronds + index) as f32 * GOLDEN_ANGLE + rng.range(-0.3, 0.3),
		leaflet_length: params.leaflet_length * rng.range(0.7, 0.95),
		leaflet_width: params.leaflet_width * 0.7,
		leaflet_angle: rng.range(0.5, 0.9),
		fold: rng.range(0.8, 1.2),
		crease: 0.75,
		hang: rng.range(0.5, 0.9),
		ragged: rng.range(0.15, 0.35),
		dry: true,
		tint: brown,
		sway: 1.0,
		inner_shade: 0.55,
	}
}

/// The frond with its heading and directions turned with the crown.
fn turned(frond: &FrondParams, turn: Quat) -> FrondParams {
	// The crown's tilt is small: turning the heading by the crown's yaw keeps fronds evenly spread.
	let heading = Vec3::new(frond.heading.cos(), 0.0, frond.heading.sin());
	let tilted = turn * heading;
	let pitch = tilted.y.asin();
	FrondParams { heading: tilted.z.atan2(tilted.x), elevation: frond.elevation + pitch, ..*frond }
}

fn build_coconuts(mesh: &mut MeshBuilder, params: &PalmParams, top: Vec3, turn: Quat, sides: u32, rng: &mut FloraRng) {
	let bunches = (params.coconuts / 4).max(1);
	let mut placed = 0;
	for bunch in 0..bunches {
		let azimuth = bunch as f32 * 2.2 + rng.range(-0.4, 0.4);
		let direction = Vec3::new(azimuth.cos(), 0.0, azimuth.sin());
		let anchor = top + turn * (direction * (params.trunk.top_radius + 0.12) + Vec3::new(0.0, -0.35, 0.0));
		let count = (params.coconuts - placed).min(rng.range(3.0, 6.0) as u32);
		for nut in 0..count {
			let spread = Vec3::new(rng.signed(), rng.signed() * 0.6, rng.signed()) * 0.13;
			let centre = anchor + direction * (0.08 * nut as f32 % 0.24) + spread;
			let ripe = rng.unit();
			let tint = Vec3::new(1.0 + 0.4 * ripe, 1.0 - 0.15 * ripe, 1.0 - 0.3 * ripe);
			build_nut(mesh, centre, Vec3::new(0.11, 0.13, 0.11) * rng.range(0.9, 1.1), sides, tint, rng.unit());
		}
		placed += count;
	}
}

fn build_nut(mesh: &mut MeshBuilder, centre: Vec3, radii: Vec3, sides: u32, tint: Vec3, phase: f32) {
	let rows = (sides / 2).max(3);
	let first = mesh.vertices.len() as u32;
	for row in 0..=rows {
		let polar = row as f32 / rows as f32 * std::f32::consts::PI;
		for side in 0..sides {
			let azimuth = side as f32 / sides as f32 * std::f32::consts::TAU;
			let unit = Vec3::new(polar.sin() * azimuth.cos(), -polar.cos(), polar.sin() * azimuth.sin());
			mesh.vertex(&VertexInput {
				position: centre + unit * radii,
				normal: (unit / radii).normalize(),
				material: Material::Coconut,
				param: row as f32 / rows as f32,
				across: side as f32 / sides as f32,
				occlusion: 0.55 + 0.35 * (1.0 - row as f32 / rows as f32),
				wind: Wind { sway: 1.0, branch: 0.05, flutter: 0.0, phase },
				tint,
				extra: 0.0,
			});
		}
	}
	mesh.tube(first, rows + 1, sides);
}
