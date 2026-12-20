//! Where the island grows plants: one shared density of the palm grove, read by the plant
//! placement (`flora`) and by the ground cover (soil, litter). Both must agree, or palms stand
//! on bare sand and litter lies where no tree dropped it.

use glam::Vec2;

use super::coast::Coast;
use super::noise::Noise;

/// Distance from the waterline (m) over which the grove sets in: storm waves and salt spray keep
/// the front of the beach bare, the berm crest carries the first scattered palms.
const GROVE_START: f32 = 9.0;
const GROVE_FULL: f32 = 20.0;

/// Size of the clearings and thickets inside the grove, m.
const PATCH_SCALE: f32 = 0.06;

pub struct VegetationZones {
	patches: Noise,
	detail: Noise,
}

impl VegetationZones {
	pub fn new(seed: u32) -> Self {
		Self { patches: Noise::new(seed ^ 0x7e9e), detail: Noise::new(seed ^ 0x51a7) }
	}

	/// Density of the palm grove at `point`, 0 (open beach) .. 1 (closed canopy).
	pub fn grove_density(&self, coast: &Coast, point: Vec2) -> f32 {
		let inland = smoothstep(GROVE_START, GROVE_FULL, coast.shore_distance(point));
		if inland <= 0.0 {
			return 0.0;
		}

		let patch = self.patches.fbm(point * PATCH_SCALE, 3) * 0.5 + 0.5;
		let ragged = self.detail.fbm(point * 0.22, 2) * 0.12;
		let clearings = smoothstep(0.32, 0.62, patch + ragged);

		inland * clearings
	}
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}
