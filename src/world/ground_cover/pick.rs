//! The piece of litter under the reticle, as `shaders/litter/litter_pick.comp` found it on the GPU
//! (read back a couple of frames later).

use glam::{Quat, Vec3};

use super::litter_kinds::LitterKind;

/// One finished pick: the item under the reticle, if any.
#[derive(Clone, Copy, Debug, Default)]
pub struct PickAnswer {
	pub item: Option<LitterPick>,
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
	/// Distance from the eye along the view, m.
	pub distance: f32,
}

impl PickAnswer {
	/// From the four vec4 `uLitterDraw.pick`.
	pub fn from_gpu(values: &[f32; 16]) -> Self {
		if values[11] < 0.5 {
			return Self { item: None };
		}
		let item = LitterKind::from_index(values[8] as u32).map(|kind| LitterPick {
			position: Vec3::new(values[0], values[1], values[2]),
			scale: values[3],
			rotation: Quat::from_xyzw(values[4], values[5], values[6], values[7]).normalize(),
			kind,
			variant: (values[9] as u32).min(kind.info().variants - 1),
			key: values[10].to_bits(),
			distance: values[12],
		});
		Self { item }
	}
}
