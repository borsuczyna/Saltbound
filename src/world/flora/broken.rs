//! Plants that fell apart: a shrub or grass tussock whose ground was dug away from under it near the
//! camera is reported by `shaders/flora/flora_ground.comp` (binding 206, `flora_broken.glsl`), read
//! back a couple of frames later and handed to the ground cover, which turns its stems and clumps of
//! blades into bodies (`world::ground_cover::plant_debris`). The instance is no longer drawn.

use glam::{Quat, Vec2, Vec3};

/// Plants reported per frame at most; mirrors FLORA_BROKEN_SLOTS.
pub const BROKEN_SLOTS: usize = 16;
/// Floats of one entry: four vec4.
const ENTRY_FLOATS: usize = 16;
/// Floats before the entries: the count and three words.
const HEADER_FLOATS: usize = 4;
/// Bytes of the GPU list, header and entries.
pub const BROKEN_BYTES: u64 = ((HEADER_FLOATS + BROKEN_SLOTS * ENTRY_FLOATS) * 4) as u64;

#[derive(Clone, Copy, Debug)]
pub struct BrokenPlant {
	/// Where the foot was when it fell apart (it may have settled with the sand).
	pub foot: Vec3,
	pub scale: f32,
	/// Model to world, as planted.
	pub rotation: Quat,
	/// Index of the model in the catalogue (`species::catalogue`).
	pub model: u32,
	/// Seed of the instance, 0..1.
	pub seed: f32,
	/// Horizontal direction towards the hole (unit, x z).
	pub towards: Vec2,
}

impl BrokenPlant {
	fn from_gpu(values: &[f32]) -> Option<Self> {
		if values[11] < 0.5 {
			return None;
		}
		let rotation = Quat::from_xyzw(values[4], values[5], values[6], values[7]);
		if !rotation.is_finite() || rotation.length_squared() < 0.5 {
			return None;
		}
		Some(Self {
			foot: Vec3::new(values[0], values[1], values[2]),
			scale: values[3],
			rotation: rotation.normalize(),
			model: values[8] as u32,
			seed: values[9],
			towards: Vec2::new(values[12], values[13]).normalize_or(Vec2::X),
		})
	}

	/// The list of one finished frame: the count, then the entries that got a slot.
	pub fn list_from_gpu(values: &[f32]) -> Vec<Self> {
		if values.len() < HEADER_FLOATS {
			return Vec::new();
		}
		let count = (values[0].to_bits() as usize).min(BROKEN_SLOTS);
		(0..count)
			.filter_map(|index| {
				let start = HEADER_FLOATS + index * ENTRY_FLOATS;
				values.get(start..start + ENTRY_FLOATS).and_then(Self::from_gpu)
			})
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_the_plants_that_got_a_slot() {
		let mut values = vec![0.0f32; (BROKEN_BYTES / 4) as usize];
		// Twenty plants asked, only the slots were written.
		values[0] = f32::from_bits(20);
		for slot in 0..BROKEN_SLOTS {
			let start = HEADER_FLOATS + slot * ENTRY_FLOATS;
			let entry = [slot as f32, 1.0, 2.0, 0.9, 0.0, 0.0, 0.0, 1.0, 7.0, 0.25, 42.0, 1.0, 0.0, 2.0, 0.0, 0.0];
			values[start..start + ENTRY_FLOATS].copy_from_slice(&entry);
		}
		let plants = BrokenPlant::list_from_gpu(&values);
		assert_eq!(plants.len(), BROKEN_SLOTS);
		assert_eq!(plants[3].foot, Vec3::new(3.0, 1.0, 2.0));
		assert_eq!(plants[3].model, 7);
		assert_eq!(plants[3].towards, Vec2::Y);

		values[0] = f32::from_bits(1);
		assert_eq!(BrokenPlant::list_from_gpu(&values).len(), 1);
	}
}
