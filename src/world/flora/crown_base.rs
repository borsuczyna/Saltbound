//! What lies under a coconut crown: the leaf bases, wide fibrous sheaths that clasp the crown
//! shaft below every frond (the dark brown, hairy band), and the broken stubs of old fronds
//! (boots) that hang on below them. Built in the crown's frame: origin at the top of the trunk,
//! +Y along the crown's axis.

use glam::{Quat, Vec3};

use super::mesh::{Material, MeshBuilder, VertexInput, Wind};
use super::random::FloraRng;

/// One frond base: where the petiole leaves the crown (crown frame) and its azimuth.
#[derive(Clone, Copy, Debug)]
pub struct FrondBase {
	pub position: Vec3,
	pub azimuth: f32,
	/// 0 youngest .. 1 oldest green frond.
	pub age: f32,
}

/// Frame of the crown in the palm's local space.
#[derive(Clone, Copy, Debug)]
pub struct CrownFrame {
	pub top: Vec3,
	pub turn: Quat,
	/// Radius of the crown shaft at the top of the trunk.
	pub radius: f32,
	/// Length of trunk below the top the sheaths may cover, metres.
	pub shaft: f32,
}

impl CrownFrame {
	fn point(&self, local: Vec3) -> Vec3 {
		self.top + self.turn * local
	}

	fn direction(&self, local: Vec3) -> Vec3 {
		(self.turn * local).normalize_or(Vec3::Y)
	}
}

/// Rows and columns of one sheath (0 rows: no sheaths).
#[derive(Clone, Copy, Debug)]
pub struct SheathDetail {
	pub rows: u32,
	pub columns: u32,
	pub boots: u32,
}

/// The fibrous sheath under one frond: a band wrapped round the crown shaft that narrows into
/// the petiole at the top.
pub fn build_sheath(mesh: &mut MeshBuilder, frame: &CrownFrame, base: &FrondBase, detail: SheathDetail, rng: &mut FloraRng) {
	let rows = detail.rows.max(2);
	let columns = detail.columns.max(2);
	let depth = (0.45 + 0.25 * base.age + rng.range(-0.05, 0.08)).min(frame.shaft * 0.9);
	let half_width = 0.85 + 0.35 * base.age;
	// Older sheaths lie outside the younger ones.
	let lift = 0.012 + 0.03 * base.age;
	let reach = Vec3::new(base.position.x, 0.0, base.position.z).length().max(frame.radius);
	let tint = Vec3::splat(rng.range(0.85, 1.15)) * Vec3::new(1.0, 1.0 - 0.1 * base.age, 1.0 - 0.2 * base.age);
	let first = mesh.vertices.len() as u32;
	for row in 0..=rows {
		let v = row as f32 / rows as f32;
		let y = base.position.y - depth * (1.0 - v);
		// Narrowing into the petiole at the top, standing off the shaft there.
		let width = half_width * (1.0 - 0.72 * v * v);
		let radius = frame.radius * (1.0 + 0.08 * (1.0 - v)) + lift + (reach - frame.radius) * v * v;
		for column in 0..=columns {
			let u = column as f32 / columns as f32;
			let azimuth = base.azimuth + (u * 2.0 - 1.0) * width;
			let radial = Vec3::new(azimuth.cos(), 0.0, azimuth.sin());
			// Ragged lower edge: the fibres hang loose.
			let fray = if row == 0 { rng.range(0.0, 0.08) } else { 0.0 };
			let local = radial * radius + Vec3::new(0.0, y - fray, 0.0);
			mesh.vertex(&VertexInput {
				position: frame.point(local),
				normal: frame.direction(radial + Vec3::Y * 0.15),
				material: Material::Fibre,
				param: v * 6.0 + base.age * 3.0,
				across: u,
				occlusion: 0.35 + 0.35 * v,
				wind: Wind { sway: 1.0, ..Wind::default() },
				tint,
				extra: 0.6 + 0.4 * v,
			});
		}
	}
	for row in 0..rows {
		for column in 0..columns {
			let a = first + row * (columns + 1) + column;
			let c = a + columns + 1;
			mesh.quad(a, a + 1, c, c + 1);
		}
	}
}

/// Broken stubs of old fronds below the sheaths, hanging out and down.
pub fn build_boots(mesh: &mut MeshBuilder, frame: &CrownFrame, collar: f32, detail: SheathDetail, rng: &mut FloraRng) {
	// Young palms have not shed any fronds yet.
	let boots = if frame.shaft > 3.0 { detail.boots } else { 0 };
	for index in 0..boots {
		let azimuth = index as f32 * 2.399_963 + rng.range(-0.4, 0.4);
		let radial = Vec3::new(azimuth.cos(), 0.0, azimuth.sin());
		let y = -collar * rng.range(0.55, 1.05) - 0.1;
		let length = rng.range(0.18, 0.42);
		let width = rng.range(0.05, 0.09);
		let pitch = rng.range(0.25, 0.9);
		let along = radial * pitch.cos() - Vec3::Y * pitch.sin();
		let side = Vec3::new(-radial.z, 0.0, radial.x);
		let root = radial * (frame.radius * 0.95) + Vec3::new(0.0, y, 0.0);
		let tint = Vec3::new(1.0, 0.92, 0.78) * rng.range(0.75, 1.0);
		let first = mesh.vertices.len() as u32;
		// A flattened, tapering wedge: four corners at the root, two at the broken end.
		for (u, scale) in [(0.0f32, 1.0f32), (1.0, 0.35)] {
			let centre = root + along * (length * u);
			let up = side.cross(along).normalize();
			for (corner, (x, z)) in [(-1.0f32, 0.0f32), (0.0, 1.0), (1.0, 0.0), (0.0, -1.0)].into_iter().enumerate() {
				let offset = side * (x * width * scale) + up * (z * width * 0.35 * scale);
				mesh.vertex(&VertexInput {
					position: frame.point(centre + offset),
					normal: frame.direction(side * x + up * z),
					material: Material::Fibre,
					param: u * 2.0 + index as f32,
					across: corner as f32 / 4.0,
					occlusion: 0.45 + 0.3 * u,
					wind: Wind { sway: 1.0, ..Wind::default() },
					tint,
					extra: 0.2,
				});
			}
		}
		mesh.tube(first, 2, 4);
	}
}
