//! Sand carried by the player between the spade (Shift+LMB) and the pour (RMB), and the soil in it.
//!
//! The GPU books what the tools cut (`uCnt.c[0]`) and the soil in that sand (`c[2]`, the soil share
//! of the cut layers, `soilOfCut` in shaders/common/soil_layers.glsl). The hands mix all they carry,
//! so every pour lays down sand with the mean soil share of the load, and taking sand takes its soil
//! in proportion: soil dug in the grove and poured on the beach makes a patch of soil there, beach
//! sand poured on the grove covers its soil with sand.

/// Sand carried by the player, in cubic metres. There is no carrying limit: everything dug is
/// kept and can be deposited again, so the sand volume of the beach is conserved.
#[derive(Default)]
pub struct Inventory {
	pub carried_volume: f32,
	/// Cubic metres of soil in the carried sand, never more than `carried_volume`.
	pub carried_soil: f32,
}

/// Sand taken from the hands for one pour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handful {
	/// m³.
	pub volume: f32,
	/// Soil share of that sand, 0..1.
	pub soil: f32,
}

impl Inventory {
	/// Adds sand removed by digging, `soil` m³ of it soil.
	pub fn add(&mut self, volume: f32, soil: f32) {
		if !(volume > 0.0) {
			return;
		}
		self.carried_volume += volume;
		self.carried_soil = (self.carried_soil + soil.clamp(0.0, volume)).min(self.carried_volume);
	}

	/// Soil share of the carried sand, 0..1.
	pub fn soil_share(&self) -> f32 {
		if self.carried_volume > 0.0 {
			(self.carried_soil / self.carried_volume).clamp(0.0, 1.0)
		} else {
			0.0
		}
	}

	/// Takes up to `volume` m³ of the mixed load.
	pub fn take(&mut self, volume: f32) -> Handful {
		let soil = self.soil_share();
		let taken = volume.max(0.0).min(self.carried_volume);
		self.carried_volume -= taken;
		self.carried_soil = (self.carried_soil - taken * soil).clamp(0.0, self.carried_volume);
		Handful { volume: taken, soil }
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn dug_soil_is_poured_as_soil() {
		let mut hands = Inventory::default();
		hands.add(0.01, 0.01);
		let handful = hands.take(0.004);
		assert_eq!(handful.volume, 0.004);
		assert!((handful.soil - 1.0).abs() < 1e-6);
		assert!((hands.carried_soil - 0.006).abs() < 1e-7);
	}

	#[test]
	fn beach_sand_stays_sand() {
		let mut hands = Inventory::default();
		hands.add(0.02, 0.0);
		assert_eq!(hands.take(0.01).soil, 0.0);
	}

	#[test]
	fn a_mixed_load_pours_its_mean_share() {
		let mut hands = Inventory::default();
		hands.add(0.03, 0.0);
		hands.add(0.01, 0.01);
		let handful = hands.take(0.02);
		assert!((handful.soil - 0.25).abs() < 1e-6);
		// What is left keeps the same mix.
		assert!((hands.soil_share() - 0.25).abs() < 1e-5);
		let rest = hands.take(1.0);
		assert!((rest.volume - 0.02).abs() < 1e-7);
		assert!((rest.soil - 0.25).abs() < 1e-5);
		assert_eq!(hands.carried_volume, 0.0);
		assert_eq!(hands.carried_soil, 0.0);
	}

	#[test]
	fn soil_never_exceeds_the_sand() {
		let mut hands = Inventory::default();
		// The counters round separately: more soil than sand is booked as all soil.
		hands.add(1.0e-6, 2.0e-6);
		assert_eq!(hands.soil_share(), 1.0);
		hands.add(0.0, 1.0);
		assert_eq!(hands.carried_soil, hands.carried_volume);
		assert_eq!(hands.take(0.0).volume, 0.0);
	}
}
