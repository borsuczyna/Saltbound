//! The procedural meshes of the litter, grown once from fixed seeds (so every run draws the same
//! leaflets and sticks): one mesh per kind and variant, in the order of `litter_kinds`. They are
//! uploaded to the GPU (`shaders/litter`, binding 198) and give the litter bodies their shapes:
//! sticks and branches keep the segments of their wood (capsules), everything else a convex hull.
//! The pieces of plants that fall apart (sprigs, tufts) come from `plant_pieces`.

use std::f32::consts::{PI, TAU};

use glam::{DVec3, Vec2, Vec3};

use super::litter_kinds::{LitterKind, MESH_COUNT};
use super::mesh_builder::{LitterVertex, MeshBuilder, Ribbon, Seeded};
use super::plant_pieces::{sprigs, tuft, PlantPiece, PlantPieceTable};
use crate::physics::capsule_shape::Segment;

/// Seed of the litter meshes.
const MESH_SEED: u64 = 0x5a17_b0d5;
/// Dry wood of the fallen sticks and branches, kg/m^3.
const DRY_WOOD: f64 = 600.0;

pub struct LitterMesh {
	pub kind: LitterKind,
	pub variant: u32,
	pub vertices: Vec<LitterVertex>,
	/// x half the length, y the height, z half the width, m at scale 1 (from the origin: the pieces
	/// of plants keep the foot of their plant there).
	pub bounds: Vec3,
	/// The wood of a stick or branch as segments in mesh coordinates, m at scale 1; empty for
	/// everything else.
	pub skeleton: Vec<Segment>,
	/// kg at scale 1 when the mesh knows it (wood, pieces of plants); otherwise the kind's table.
	pub mass: Option<f32>,
}

/// A mesh as grown, before it is placed in its frame.
struct Grown {
	mesh: MeshBuilder,
	skeleton: Vec<Segment>,
	mass: Option<f32>,
	/// The pieces of plants stay in the frame of their plant (foot at the origin).
	model_space: bool,
}

impl Grown {
	fn litter(mesh: MeshBuilder) -> Self {
		Self { mesh, skeleton: Vec::new(), mass: None, model_space: false }
	}

	fn plant(piece: PlantPiece) -> Self {
		Self { mesh: piece.mesh, skeleton: Vec::new(), mass: Some(piece.mass), model_space: true }
	}
}

pub struct LitterMeshes {
	pub meshes: Vec<LitterMesh>,
	/// Which sprigs belong to which shrub of the flora catalogue.
	pub plants: PlantPieceTable,
}

impl LitterMeshes {
	pub fn build() -> Self {
		let (sprig_list, plants) = sprigs();
		let mut sprig_pieces = sprig_list.into_iter();
		let mut meshes = Vec::with_capacity(MESH_COUNT);
		for kind in LitterKind::ALL {
			for variant in 0..kind.info().variants {
				let mut random = Seeded::new(MESH_SEED ^ ((kind as u64) << 8) ^ variant as u64);
				let mut grown = match kind {
					LitterKind::Sprig => Grown::plant(sprig_pieces.next().expect("a sprig per variant")),
					LitterKind::Tuft => Grown::plant(tuft(variant)),
					_ => grow(kind, variant, &mut random),
				};
				if !grown.model_space {
					let shift = grown.mesh.centre_xz().as_dvec3();
					for segment in &mut grown.skeleton {
						segment.from += shift;
						segment.to += shift;
					}
				}
				let bounds = grown.mesh.bounds();
				meshes.push(LitterMesh { kind, variant, vertices: grown.mesh.vertices, bounds, skeleton: grown.skeleton, mass: grown.mass });
			}
		}
		Self { meshes, plants }
	}

	/// The mesh of a kind and variant.
	pub fn mesh(&self, kind: LitterKind, variant: u32) -> &LitterMesh {
		let index = super::litter_kinds::first_mesh(kind) + variant.min(kind.info().variants - 1) as usize;
		&self.meshes[index]
	}

	/// Points the collision hull of an item is built from, m at scale 1: the mesh, and for thin
	/// blades the mesh pushed out to both sides by half the thickness of the hull.
	pub fn collision_points(&self, kind: LitterKind, variant: u32) -> Vec<DVec3> {
		let mesh = self.mesh(kind, variant);
		let half = 0.5 * kind.info().thickness;
		let mut points = Vec::with_capacity(mesh.vertices.len() * 2);
		for vertex in &mesh.vertices {
			if half > 0.0 {
				points.push((vertex.position + Vec3::Y * half).as_dvec3());
				points.push((vertex.position - Vec3::Y * half).as_dvec3());
			} else {
				points.push(vertex.position.as_dvec3());
			}
		}
		points
	}

	/// The GPU layout of binding 198: per mesh uvec4(first vertex, vertex count, kind, variant),
	/// then per mesh vec4(bounds, 0), then two vec4 per vertex.
	pub fn gpu_bytes(&self) -> Vec<u8> {
		let mut words: Vec<u32> = Vec::new();
		let mut first = 0u32;
		for mesh in &self.meshes {
			words.extend_from_slice(&[first, mesh.vertices.len() as u32, mesh.kind as u32, mesh.variant]);
			first += mesh.vertices.len() as u32;
		}
		for mesh in &self.meshes {
			let b = mesh.bounds;
			words.extend([b.x, b.y, b.z, 0.0].map(f32::to_bits));
		}
		for mesh in &self.meshes {
			for vertex in &mesh.vertices {
				words.extend(vertex.packed().map(f32::to_bits));
			}
		}
		bytemuck::cast_slice(&words).to_vec()
	}

	#[cfg(test)]
	pub fn vertex_count(&self) -> usize {
		self.meshes.iter().map(|mesh| mesh.vertices.len()).sum()
	}
}

fn grow(kind: LitterKind, variant: u32, random: &mut Seeded) -> Grown {
	match kind {
		LitterKind::Leaflet => Grown::litter(leaflet(variant, random)),
		LitterKind::Leaf => Grown::litter(leaf(random)),
		LitterKind::Chip => Grown::litter(chip(random)),
		LitterKind::Twig => stick(random, 0.22 + 0.06 * variant as f32, 0.0055, 5, 0.45),
		LitterKind::Husk => Grown::litter(husk(variant, random)),
		LitterKind::Branch => stick(random, 0.75 + 0.2 * variant as f32, 0.022, 7, 0.8),
		LitterKind::Frond => Grown::litter(frond(variant, random)),
		LitterKind::Coconut => Grown::litter(coconut(variant, random)),
		LitterKind::Sprig | LitterKind::Tuft => unreachable!("pieces of plants are grown by plant_pieces"),
	}
}

/// A dead palm leaflet: a narrow, pointed, folded strip, a little twisted and arched.
fn leaflet(variant: u32, random: &mut Seeded) -> MeshBuilder {
	let ribbon = Ribbon {
		length: 0.2 + 0.07 * variant as f32 + random.range(0.0, 0.04),
		width: random.range(0.016, 0.028),
		fold: random.range(0.15, 0.45),
		arch: random.range(0.002, 0.012),
		twist: random.signed() * 0.9,
		bow: random.signed() * 0.025,
	};
	let mut mesh = MeshBuilder::default();
	mesh.surface(12, 2, false, |u, v| ribbon.point(u, v, |t| (1.0 - t.powf(2.5)).max(0.0).powf(0.6) * (t * 8.0 + 0.25).min(1.0)));
	mesh.rest_on(0.0);
	mesh
}

/// A small dry leaf: an oval blade curled up at the edges.
fn leaf(random: &mut Seeded) -> MeshBuilder {
	let ribbon = Ribbon {
		length: random.range(0.05, 0.075),
		width: random.range(0.028, 0.04),
		fold: random.range(0.3, 0.7),
		arch: random.range(-0.004, 0.004),
		twist: random.signed() * 0.4,
		bow: random.signed() * 0.006,
	};
	let mut mesh = MeshBuilder::default();
	mesh.surface(7, 4, false, |u, v| ribbon.point(u, v, |t| (PI * t).sin().max(0.0).powf(0.75) * (1.0 - 0.3 * t)));
	mesh.rest_on(0.0);
	mesh
}

/// A wood chip: a flat, irregular splinter.
fn chip(random: &mut Seeded) -> MeshBuilder {
	let length = random.range(0.03, 0.055);
	let width = random.range(0.012, 0.025);
	let thickness = random.range(0.004, 0.008);
	let skew = random.signed() * 0.3;
	let bend = random.signed() * 0.004;
	let mut mesh = MeshBuilder::default();
	mesh.slab(
		3,
		2,
		thickness,
		|u, v| Vec3::new((u - 0.5) * length, bend * (2.0 * u - 1.0).powi(2), (v - 0.5) * width * (1.0 - 0.4 * u) + skew * (u - 0.5) * width),
		|_, _| Vec3::Y,
	);
	mesh.rest_on(0.0);
	mesh
}

/// Segments of the wood along `centre(t)` for t in [from, to], `pieces` of them, with the mean
/// radius of each; the cut ends are drawn in by their radius, so the round ends of the capsules end
/// where the wood does.
fn wood_segments(centre: impl Fn(f32) -> Vec3, radius: impl Fn(f32) -> f32, from: f32, to: f32, pieces: usize, cut_start: bool) -> Vec<Segment> {
	let mut segments: Vec<Segment> = (0..pieces)
		.map(|piece| {
			let a = from + (to - from) * piece as f32 / pieces as f32;
			let b = from + (to - from) * (piece + 1) as f32 / pieces as f32;
			let mean = radius(0.5 * (a + b));
			Segment { from: centre(a).as_dvec3(), to: centre(b).as_dvec3(), radius: mean as f64 }
		})
		.collect();
	let draw_in = |point: DVec3, towards: DVec3, radius: f64| {
		let along = towards - point;
		let length = along.length();
		point + along * (radius.min(0.4 * length) / length.max(1.0e-6))
	};
	if let Some(last) = segments.last_mut() {
		last.to = draw_in(last.to, last.from, last.radius);
	}
	if cut_start {
		if let Some(first) = segments.first_mut() {
			first.from = draw_in(first.from, first.to, first.radius);
		}
	}
	segments
}

/// Mass of dry wood along the segments, kg at scale 1.
fn wood_mass(segments: &[Segment]) -> f32 {
	(segments.iter().map(Segment::volume).sum::<f64>() * DRY_WOOD) as f32
}

/// A stick: a tapering, crooked tube with cut ends, sometimes with a side shoot. Its wood is three
/// segments along the tube and one along the shoot.
fn stick(random: &mut Seeded, length: f32, radius: f32, sides: usize, fork_chance: f32) -> Grown {
	let crook = Vec2::new(random.signed(), random.signed()) * 0.05 * length;
	let wiggle = random.range(0.0, TAU);
	let centre = move |t: f32| {
		let bend = 4.0 * t * (1.0 - t);
		Vec3::new(t * length, bend * crook.x * 0.3, bend * crook.y + 0.012 * length * (t * 9.0 + wiggle).sin())
	};
	let taper = |t: f32| radius * (1.0 - 0.45 * t);
	let mut mesh = tube(centre, taper, 12, sides);
	let mut skeleton = wood_segments(centre, taper, 0.0, 1.0, 3, true);
	if random.unit() < fork_chance {
		let at = random.range(0.3, 0.65);
		let start = centre(at);
		let side = if random.unit() < 0.5 { 1.0 } else { -1.0 };
		let angle = random.range(0.4, 0.8) * side;
		let reach = length * random.range(0.25, 0.45);
		let direction = Vec3::new(angle.cos(), 0.0, angle.sin());
		let shoot = move |t: f32| start + direction * (t * reach) + Vec3::Y * (0.02 * reach * t * (1.0 - t));
		let thin = |t: f32| taper(at) * 0.55 * (1.0 - 0.5 * t);
		mesh.append(tube(shoot, thin, 6, sides.max(4) - 1));
		skeleton.extend(wood_segments(shoot, thin, 0.0, 1.0, 1, false));
	}
	let lift = mesh.rest_on(0.0).as_dvec3();
	for segment in &mut skeleton {
		segment.from += lift;
		segment.to += lift;
	}
	let mass = Some(wood_mass(&skeleton));
	Grown { mesh, skeleton, mass, model_space: false }
}

/// A tube around `centre(t)` with radius `radius(t)`, closed by flat caps.
fn tube(centre: impl Fn(f32) -> Vec3, radius: impl Fn(f32) -> f32, segments: usize, sides: usize) -> MeshBuilder {
	let columns = segments + 2;
	let shape = |u: f32, v: f32| {
		let k = u * columns as f32;
		let (t, cap) = if k <= 1.0 {
			(0.0, k)
		} else if k >= columns as f32 - 1.0 {
			(1.0, columns as f32 - k)
		} else {
			((k - 1.0) / (columns as f32 - 2.0), 1.0)
		};
		let tangent = (centre((t + 0.01).min(1.0)) - centre((t - 0.01).max(0.0))).normalize_or(Vec3::X);
		let side = tangent.cross(Vec3::Y).normalize_or(Vec3::Z);
		let up = side.cross(tangent);
		let angle = TAU * v;
		centre(t) + (side * angle.cos() + up * angle.sin()) * (radius(t) * cap.clamp(0.0, 1.0))
	};
	let mut mesh = MeshBuilder::default();
	mesh.surface(columns, sides, true, shape);
	mesh
}

/// A piece of coconut husk: a fibrous curved shell, hollow side up or down.
fn husk(variant: u32, random: &mut Seeded) -> MeshBuilder {
	let radius = random.range(0.1, 0.13);
	let polar = random.range(0.7, 1.1);
	let around = random.range(1.6, 2.6);
	let thickness = random.range(0.012, 0.02);
	let flip = if variant == 1 { -1.0 } else { 1.0 };
	let point = move |u: f32, v: f32| {
		let theta = polar * u.max(0.02);
		let phi = around * (v - 0.5);
		Vec3::new(theta.sin() * phi.cos(), -theta.cos(), theta.sin() * phi.sin()) * radius
	};
	let mut mesh = MeshBuilder::default();
	mesh.slab(5, 6, thickness, |u, v| point(u, v) * Vec3::new(1.0, flip, 1.0), |u, v| {
		(-point(u, v) * Vec3::new(1.0, flip, 1.0)).normalize_or(Vec3::Y)
	});
	mesh.rest_on(0.0);
	mesh
}

/// A fallen coconut: an egg with three faint ridges and a pointed end.
fn coconut(variant: u32, random: &mut Seeded) -> MeshBuilder {
	let radius = 0.105 + 0.01 * variant as f32 + random.range(0.0, 0.008);
	let length = radius * random.range(1.15, 1.28);
	let ridges = random.range(0.03, 0.06);
	let mut mesh = MeshBuilder::default();
	mesh.surface(14, 16, true, |u, v| {
		let theta = PI * u;
		let phi = TAU * v;
		let ridge = 1.0 + ridges * (3.0 * phi).cos() * theta.sin().powi(2);
		let tip = 1.0 + 0.12 * (1.0 - theta / PI).powi(4);
		Vec3::new(length * theta.cos() * tip, radius * theta.sin() * phi.cos() * ridge, radius * theta.sin() * phi.sin() * ridge)
	});
	mesh.rest_on(0.0);
	mesh
}

/// A whole dry palm frond lying on the ground: the rachis with its sheath, and two rows of dry
/// leaflets, some broken off.
fn frond(variant: u32, random: &mut Seeded) -> MeshBuilder {
	let length = 2.0 + 0.3 * variant as f32 + random.range(0.0, 0.2);
	let sweep = random.signed() * 0.12 * length;
	let rachis = move |t: f32| Vec3::new(t * length, 0.0, sweep * t * t);
	let thickness = |t: f32| {
		let sheath = 1.0 - (t / 0.09).min(1.0);
		0.022 * (1.0 - 0.8 * t) + 0.035 * sheath * sheath
	};
	let mut mesh = tube(rachis, thickness, 16, 5);

	let pairs = 30 + 4 * variant as usize;
	for pair in 0..pairs {
		let t = 0.16 + 0.82 * (pair as f32 + random.range(0.0, 0.6)) / pairs as f32;
		let along = ((t - 0.16) / 0.82).clamp(0.0, 1.0);
		let full = 0.62 * (PI * (0.12 + 0.88 * along)).sin().powf(0.6);
		for side in [1.0f32, -1.0] {
			if random.unit() < 0.12 {
				continue;
			}
			let broken = if random.unit() < 0.18 { random.range(0.25, 0.6) } else { 1.0 };
			let ribbon = Ribbon {
				length: full * broken * random.range(0.85, 1.1),
				width: random.range(0.02, 0.03),
				fold: random.range(0.2, 0.5),
				arch: random.range(0.0, 0.015),
				twist: random.signed() * 0.6,
				bow: random.signed() * 0.03,
			};
			let angle = side * random.range(0.75, 1.05);
			let (sin, cos) = angle.sin_cos();
			let base = rachis(t) + Vec3::Y * 0.006;
			let tangent = (rachis((t + 0.01).min(1.0)) - rachis((t - 0.01).max(0.0))).normalize_or(Vec3::X);
			let across = Vec3::new(-tangent.z, 0.0, tangent.x);
			let mut blade = MeshBuilder::default();
			blade.surface(5, 2, false, |u, v| {
				let p = ribbon.point(u, v, |s| (1.0 - s.powf(2.0)).max(0.0).powf(0.5) * (s * 10.0 + 0.4).min(1.0));
				base + tangent * (p.x * cos - p.z * sin) + across * (p.x * sin + p.z * cos) + Vec3::Y * p.y
			});
			mesh.append(blade);
		}
	}
	mesh.rest_on(0.0);
	mesh
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::physics::hull::hull;

	#[test]
	fn every_mesh_is_grown_and_lies_on_the_ground() {
		let meshes = LitterMeshes::build();
		assert_eq!(meshes.meshes.len(), MESH_COUNT);
		for mesh in &meshes.meshes {
			assert!(mesh.vertices.len() % 3 == 0 && !mesh.vertices.is_empty());
			let lowest = mesh.vertices.iter().map(|v| v.position.y).fold(f32::INFINITY, f32::min);

			// Sprigs keep the shrub's model space: a stem may start a little below its foot.
			if mesh.kind == LitterKind::Sprig {
				assert!(lowest > -0.05, "sprig {} starts at {lowest}", mesh.variant);
			} else {
				assert!(lowest.abs() < 1.0e-5, "{:?} {} lies at {lowest}", mesh.kind, mesh.variant);
			}
			assert!(mesh.vertices.iter().all(|v| v.position.is_finite() && v.normal.is_finite()));
		}
		let scattered: usize = meshes.meshes.iter().filter(|mesh| !matches!(mesh.kind, LitterKind::Sprig | LitterKind::Tuft)).map(|mesh| mesh.vertices.len()).sum();
		assert!(scattered < 60_000, "{scattered} vertices of scattered litter");
		assert!(meshes.vertex_count() < 100_000, "{} vertices", meshes.vertex_count());
	}

	#[test]
	fn meshes_are_the_same_every_run() {
		let a = LitterMeshes::build();
		let b = LitterMeshes::build();
		assert!(a.gpu_bytes() == b.gpu_bytes());
	}

	#[test]
	fn every_kind_has_a_collision_hull() {
		let meshes = LitterMeshes::build();
		for kind in LitterKind::ALL {
			for variant in 0..kind.info().variants {
				let points = meshes.collision_points(kind, variant);
				let shape = hull(&points, 1.0).unwrap_or_else(|| panic!("no hull for {kind:?} {variant}"));
				assert!(shape.volume > 0.0);
			}
		}
	}

	#[test]
	fn sticks_and_branches_keep_their_wood() {
		let meshes = LitterMeshes::build();
		for kind in [LitterKind::Twig, LitterKind::Branch] {
			for variant in 0..kind.info().variants {
				let mesh = meshes.mesh(kind, variant);
				assert!(mesh.skeleton.len() >= 3, "{kind:?} {variant}");
				// The wood lies inside the mesh: its axis no lower than its radius over the ground.
				for segment in &mesh.skeleton {
					assert!(segment.from.y >= segment.radius * 0.5 && segment.to.y >= segment.radius * 0.5);
					assert!(segment.from.x.abs() <= mesh.bounds.x as f64 + 1.0e-4);
				}
			}
		}
		let branch = meshes.mesh(LitterKind::Branch, 1);
		let mass = branch.mass.expect("wood knows its mass");
		assert!(mass > 0.3 && mass < 1.2, "a branch of {mass} kg");
	}
}
