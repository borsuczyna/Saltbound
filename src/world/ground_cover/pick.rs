//! What `shaders/litter/litter_pick.comp` and `litter_cull.comp` found on the GPU (read back a
//! couple of frames later): the piece of litter under the reticle, and the stiff pieces whose ground
//! was dug away from under them.

use glam::{Quat, Vec3};

use super::litter_kinds::LitterKind;

/// Pieces that lost their ground reported per frame at most; mirrors LITTER_FALL_SLOTS.
pub const FALL_SLOTS: usize = 8;
/// Floats of the pick answer, before the fallen pieces.
const PICK_FLOATS: usize = 16;
/// Floats of a fallen piece: (origin, scale), rotation, (kind, variant, key bits, 1).
const FALLEN_FLOATS: usize = 12;

/// One finished readback: the item under the reticle, if any, and the pieces that lost their ground.
#[derive(Clone, Copy, Debug, Default)]
pub struct PickAnswer {
	pub item: Option<LitterPick>,
	pub fallen: [Option<LitterPick>; FALL_SLOTS],
}

#[derive(Clone, Copy, Debug)]
pub struct LitterPick {
	/// Origin of the mesh in the world (its lowest point lies at the origin's height).
	pub position: Vec3,
	pub rotation: Quat,
	pub scale: f32,
	pub kind: LitterKind,
	pub variant: u32,
	/// Key of the item in the scatter, see `taken`.
	pub key: u32,
	/// Distance from the eye along the view, m (0 for a fallen piece).
	pub distance: f32,
}

impl LitterPick {
	/// From three vec4: (origin, scale), rotation, (kind, variant, key bits, found).
	fn from_gpu(values: &[f32], distance: f32) -> Option<Self> {
		if values[11] < 0.5 {
			return None;
		}
		LitterKind::from_index(values[8] as u32).map(|kind| LitterPick {
			position: Vec3::new(values[0], values[1], values[2]),
			scale: values[3],
			rotation: Quat::from_xyzw(values[4], values[5], values[6], values[7]).normalize(),
			kind,
			variant: (values[9] as u32).min(kind.info().variants - 1),
			key: values[10].to_bits(),
			distance,
		})
	}
}

impl PickAnswer {
	/// From `uLitterDraw.pick` (four vec4), `fallen` (a count and three words) and `fallenPieces`.
	pub fn from_gpu(values: &[f32]) -> Self {
		let mut answer = Self::default();
		if values.len() < PICK_FLOATS + 4 {
			return answer;
		}
		answer.item = LitterPick::from_gpu(&values[..PICK_FLOATS], values[12]);
		let count = (values[PICK_FLOATS].to_bits() as usize).min(FALL_SLOTS);
		let pieces = &values[PICK_FLOATS + 4..];
		for (index, slot) in answer.fallen.iter_mut().enumerate().take(count) {
			let start = index * FALLEN_FLOATS;
			if let Some(piece) = pieces.get(start..start + FALLEN_FLOATS) {
				*slot = LitterPick::from_gpu(piece, 0.0);
			}
		}
		answer
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn piece(kind: f32, key: u32, found: f32) -> [f32; FALLEN_FLOATS] {
		[1.0, 2.0, 3.0, 1.1, 0.0, 0.0, 0.0, 1.0, kind, 0.0, f32::from_bits(key), found]
	}

	#[test]
	fn reads_the_pick_and_the_fallen_pieces() {
		let mut values = vec![0.0f32; PICK_FLOATS + 4 + FALL_SLOTS * FALLEN_FLOATS];
		values[..12].copy_from_slice(&piece(5.0, 0x8000_0042, 1.0));
		values[12] = 1.5;
		// Ten pieces lost their ground, only the slots were written.
		values[PICK_FLOATS] = f32::from_bits(10);
		for slot in 0..FALL_SLOTS {
			let start = PICK_FLOATS + 4 + slot * FALLEN_FLOATS;
			values[start..start + FALLEN_FLOATS].copy_from_slice(&piece(7.0, 0x8000_0100 + slot as u32, 1.0));
		}
		let answer = PickAnswer::from_gpu(&values);
		let item = answer.item.expect("the pick");
		assert_eq!(item.kind, LitterKind::Branch);
		assert_eq!(item.key, 0x8000_0042);
		assert_eq!(item.distance, 1.5);
		assert!(answer.fallen.iter().all(|fallen| fallen.is_some_and(|piece| piece.kind == LitterKind::Coconut)));
		assert_eq!(answer.fallen[3].unwrap().key, 0x8000_0103);

		values[PICK_FLOATS] = f32::from_bits(2);
		let answer = PickAnswer::from_gpu(&values);
		assert_eq!(answer.fallen.iter().flatten().count(), 2);
	}
}
