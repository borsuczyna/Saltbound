//! Broad-leaved beach shrubs. Naupaka (Scaevola taccada): a low mound of green stems that rise
//! and spread from the sand, each ending in a rosette of fleshy, glossy, spoon-shaped leaves.
//! Sea hibiscus (Hibiscus tiliaceus): a taller shrub of woody, branching stems with big round,
//! heart-shaped leaves held out along the outer branches. Local frame: root at the origin.

use glam::{Quat, Vec3};

use super::mesh::{Material, MeshBuilder, VertexInput, Wind};
use super::random::FloraRng;

const GOLDEN_ANGLE: f32 = 2.399_963;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShrubForm {
	Naupaka,
	Hibiscus,
}

#[derive(Clone, Copy, Debug)]
pub struct ShrubParams {
	pub seed: u64,
	pub form: ShrubForm,
	pub stems: u32,
	/// Stem length range, metres.
	pub stem_length: [f32; 2],
	/// Leaf length and width, metres.
	pub leaf_length: f32,
	pub leaf_width: f32,
	/// Leaves at each stem tip (rosette) and along the outer stem.
	pub rosette: u32,
	pub along: u32,
	pub tint: Vec3,
}

/// Level of detail of a shrub mesh.
#[derive(Clone, Copy, Debug)]
pub struct ShrubDetail {
	pub stem_sides: u32,
	pub stem_segments: u32,
	/// Rows along a leaf blade (1: a single quad).
	pub leaf_rows: u32,
	/// Keep every n-th leaf, drawn larger to keep the cover.
	pub leaf_stride: u32,
}

struct Stem {
	points: Vec<Vec3>,
	radius: f32,
}

impl Stem {
	fn tangent(&self, index: usize) -> Vec3 {
		let next = (index + 1).min(self.points.len() - 1);
		let previous = index.saturating_sub(1);
		(self.points[next] - self.points[previous]).normalize_or(Vec3::Y)
	}
}

/// Returns the height of the built shrub.
pub fn build_shrub(mesh: &mut MeshBuilder, params: &ShrubParams, detail: &ShrubDetail) -> f32 {
	let rng = FloraRng::new(params.seed);
	let stems = grow_stems(params, &mut rng.fork(1));
	let height = stems_height(&stems);
	let mut leaf_index = 0u32;
	for index in 0..stems.len() {
		build_stem_with_leaves(mesh, params, detail, &stems, index, height, &rng, &mut leaf_index);
	}
	height
}

/// One stem of a shrub with its leaves, as a mesh of its own.
pub struct ShrubPart {
	pub mesh: MeshBuilder,
	/// Volume of the stem's wood, m^3 at scale 1.
	pub wood_volume: f32,
}

/// The same shrub as `build_shrub`, one mesh per stem with its leaves (a hibiscus side branch is a
/// stem of its own), in model space: the pieces it falls apart into when it is dug out
/// (`world::ground_cover::plant_pieces`).
pub fn build_shrub_parts(params: &ShrubParams, detail: &ShrubDetail) -> Vec<ShrubPart> {
	let rng = FloraRng::new(params.seed);
	let stems = grow_stems(params, &mut rng.fork(1));
	let height = stems_height(&stems);
	let mut leaf_index = 0u32;
	(0..stems.len())
		.map(|index| {
			let mut mesh = MeshBuilder::default();
			build_stem_with_leaves(&mut mesh, params, detail, &stems, index, height, &rng, &mut leaf_index);
			ShrubPart { mesh, wood_volume: wood_volume(&stems[index]) }
		})
		.collect()
}

/// The stem as a chain of tapering cylinders (the taper of `build_stem`).
fn wood_volume(stem: &Stem) -> f32 {
	let last = (stem.points.len() - 1).max(1) as f32;
	stem.points
		.windows(2)
		.enumerate()
		.map(|(index, pair)| {
			let share = (index as f32 + 0.5) / last;
			let radius = stem.radius * (1.0 - 0.6 * share);
			std::f32::consts::PI * radius * radius * pair[0].distance(pair[1])
		})
		.sum()
}

fn stems_height(stems: &[Stem]) -> f32 {
	stems.iter().flat_map(|stem| stem.points.iter()).fold(0.0f32, |high, point| high.max(point.y))
}

/// One stem, the leaves along its outer part and the rosette at its tip.
#[allow(clippy::too_many_arguments)]
fn build_stem_with_leaves(
	mesh: &mut MeshBuilder,
	params: &ShrubParams,
	detail: &ShrubDetail,
	stems: &[Stem],
	index: usize,
	height: f32,
	rng: &FloraRng,
	leaf_index: &mut u32,
) {
	let stem = &stems[index];
	build_stem(mesh, stem, detail, height);
	let mut stem_rng = rng.fork(100 + index as u32);
	let count = stem.points.len();
	// Leaves along the outer part of the stem, then the rosette at its tip.
	for leaf in 0..params.along {
		let share = 0.45 + 0.5 * (leaf as f32 + stem_rng.unit()) / params.along as f32;
		let position = ((count - 1) as f32 * share) as usize;
		if keep_leaf(*leaf_index, detail) {
			let azimuth = leaf as f32 * GOLDEN_ANGLE + stem_rng.range(0.0, 6.0);
			let tilt = stem_rng.range(0.7, 1.3);
			build_leaf(mesh, params, detail, stem.points[position], stem.tangent(position), azimuth, tilt, height, &mut stem_rng);
		}
		*leaf_index += 1;
	}
	let tip = *stem.points.last().unwrap();
	let tangent = stem.tangent(count - 1);
	for leaf in 0..params.rosette {
		if keep_leaf(*leaf_index, detail) {
			let azimuth = leaf as f32 * GOLDEN_ANGLE + stem_rng.range(-0.2, 0.2);
			// Inner leaves of the rosette stand up, outer ones spread.
			let tilt = 0.35 + 0.9 * (leaf as f32 / params.rosette as f32) + stem_rng.range(-0.1, 0.1);
			build_leaf(mesh, params, detail, tip, tangent, azimuth, tilt, height, &mut stem_rng);
		}
		*leaf_index += 1;
	}
}

fn keep_leaf(index: u32, detail: &ShrubDetail) -> bool {
	index % detail.leaf_stride.max(1) == 0
}

fn grow_stems(params: &ShrubParams, rng: &mut FloraRng) -> Vec<Stem> {
	let mut stems = Vec::new();
	for index in 0..params.stems {
		let azimuth = index as f32 * GOLDEN_ANGLE + rng.range(-0.3, 0.3);
		let out = Vec3::new(azimuth.cos(), 0.0, azimuth.sin());
		let length = rng.range(params.stem_length[0], params.stem_length[1]);
		let (rise, spread) = match params.form {
			// Naupaka stems leave the sand at a low angle and turn upwards.
			ShrubForm::Naupaka => (rng.range(0.35, 0.9), rng.range(0.5, 0.9)),
			// Hibiscus grows up first and spreads out above.
			ShrubForm::Hibiscus => (rng.range(1.0, 1.35), rng.range(0.25, 0.55)),
		};
		let segments = 8;
		let mut points = vec![Vec3::new(out.x * 0.03, 0.0, out.z * 0.03)];
		let mut position = points[0];
		for segment in 1..=segments {
			let t = segment as f32 / segments as f32;
			let pitch = match params.form {
				ShrubForm::Naupaka => rise + (1.2 - rise) * t * 0.8,
				ShrubForm::Hibiscus => rise - spread * t,
			};
			let wander = Vec3::new(rng.signed(), 0.0, rng.signed()) * 0.15;
			let direction = (out * pitch.cos() * spread.max(0.3) + Vec3::Y * pitch.sin() + wander).normalize();
			position += direction * (length / segments as f32);
			points.push(position);
		}
		let radius = match params.form {
			ShrubForm::Naupaka => 0.009,
			ShrubForm::Hibiscus => 0.02,
		} * rng.range(0.8, 1.2);
		// Side branches of the hibiscus from the upper half of its stems.
		if params.form == ShrubForm::Hibiscus {
			for branch in 0..2 {
				let from = points[4 + branch * 2];
				let side_azimuth = azimuth + if branch == 0 { 0.9 } else { -0.9 } + rng.range(-0.3, 0.3);
				let side = Vec3::new(side_azimuth.cos(), 0.0, side_azimuth.sin());
				let mut branch_points = vec![from];
				let mut cursor = from;
				let branch_length = length * rng.range(0.35, 0.55);
				for segment in 1..=5 {
					let t = segment as f32 / 5.0;
					let direction = (side * (0.8 + 0.3 * t) + Vec3::Y * (0.7 - 0.5 * t)).normalize();
					cursor += direction * (branch_length / 5.0);
					branch_points.push(cursor);
				}
				stems.push(Stem { points: branch_points, radius: radius * 0.6 });
			}
		}
		stems.push(Stem { points, radius });
	}
	stems
}

fn build_stem(mesh: &mut MeshBuilder, stem: &Stem, detail: &ShrubDetail, height: f32) {
	let sides = detail.stem_sides.max(2);
	let material = Material::Stem;
	let first = mesh.vertices.len() as u32;
	let stride = ((stem.points.len() - 1) as u32 / detail.stem_segments.max(1)).max(1) as usize;
	let mut rows = 0;
	let mut reference = Vec3::X;
	let mut index = 0;
	loop {
		let point = stem.points[index];
		let tangent = stem.tangent(index);
		let side = (reference - tangent * reference.dot(tangent)).normalize_or(Vec3::Z);
		reference = side;
		let binormal = tangent.cross(side);
		let share = index as f32 / (stem.points.len() - 1) as f32;
		let radius = stem.radius * (1.0 - 0.6 * share);
		for corner in 0..sides {
			let angle = corner as f32 / sides as f32 * std::f32::consts::TAU;
			let radial = side * angle.cos() + binormal * angle.sin();
			mesh.vertex(&VertexInput {
				position: point + radial * radius,
				normal: radial,
				material,
				param: share,
				across: corner as f32 / sides as f32,
				occlusion: 0.5 + 0.5 * share,
				wind: Wind { sway: (point.y / height.max(0.1)).clamp(0.0, 1.0), branch: share, flutter: 0.0, phase: 0.0 },
				tint: Vec3::ONE,
				extra: share,
			});
		}
		rows += 1;
		if index == stem.points.len() - 1 {
			break;
		}
		index = (index + stride).min(stem.points.len() - 1);
	}
	mesh.tube(first, rows, sides);
}

#[allow(clippy::too_many_arguments)]
fn build_leaf(
	mesh: &mut MeshBuilder,
	params: &ShrubParams,
	detail: &ShrubDetail,
	anchor: Vec3,
	stem_tangent: Vec3,
	azimuth: f32,
	tilt: f32,
	height: f32,
	rng: &mut FloraRng,
) {
	let enlarge = (detail.leaf_stride as f32).sqrt().max(1.0);
	let length = params.leaf_length * rng.range(0.75, 1.2) * enlarge;
	let width = params.leaf_width * rng.range(0.8, 1.15) * enlarge;
	// The leaf leaves the stem tilted away from it, round the stem by the azimuth.
	let away = Vec3::new(azimuth.cos(), 0.0, azimuth.sin());
	let lateral = (away - stem_tangent * away.dot(stem_tangent)).normalize_or(Vec3::X);
	let direction = (stem_tangent * tilt.cos() + lateral * tilt.sin()).normalize();
	let across = direction.cross(Vec3::Y).normalize_or(lateral.cross(direction));
	let twist = Quat::from_axis_angle(direction, rng.range(-0.35, 0.35));
	let across = twist * across;
	let mut normal = across.cross(direction).normalize();
	if normal.y < 0.0 {
		normal = -normal;
	}
	let droop = rng.range(0.05, 0.3);
	let rows = detail.leaf_rows.max(1);
	let phase = rng.unit();
	let tint = params.tint * Vec3::new(rng.range(0.9, 1.1), rng.range(0.92, 1.08), rng.range(0.85, 1.05));
	let sway = (anchor.y / height.max(0.1)).clamp(0.0, 1.0);
	let petiole = anchor + direction * (0.12 * length);
	let first = mesh.vertices.len() as u32;
	for row in 0..=rows {
		let q = row as f32 / rows as f32;
		let along = direction + Vec3::NEG_Y * droop * q;
		let centre = petiole + along * (length * q);
		let half = 0.5 * width * leaf_outline(params.form, q);
		// The blade is cupped: its edges stand a little above the midrib.
		let cup = 0.18 * half;
		for edge in [-1.0f32, 0.0, 1.0] {
			let edge_normal = (normal - across * edge * 0.45).normalize();
			mesh.vertex(&VertexInput {
				position: centre + across * (edge * half) + normal * (edge.abs() * cup),
				normal: edge_normal,
				material: Material::ShrubLeaf,
				param: q,
				across: 0.5 + 0.5 * edge,
				occlusion: 0.65 + 0.35 * sway,
				wind: Wind { sway, branch: 1.0, flutter: q, phase },
				tint,
				extra: q,
			});
		}
	}
	for row in 0..rows {
		let a = first + row * 3;
		mesh.quad(a, a + 1, a + 3, a + 4);
		mesh.quad(a + 1, a + 2, a + 4, a + 5);
	}
}

/// Half-width of the blade over its length, 0..1.
fn leaf_outline(form: ShrubForm, q: f32) -> f32 {
	match form {
		// Spoon shaped: narrow at the base, widest near the round tip.
		ShrubForm::Naupaka => (q * 1.25).min(1.0).powf(0.8) * (1.0 - q.powf(4.0)).max(0.0).sqrt() + 0.08,
		// Heart shaped: wide near the base, a short drawn-out tip.
		ShrubForm::Hibiscus => ((q * 3.0).min(1.0)).sqrt() * (1.0 - q.powf(1.6)).max(0.0).powf(0.7) + 0.05,
	}
}
