//! Root plates of the trees: the sand around a trunk is held by its roots. No tool digs, scoops or
//! pushes there, the sand neither slides nor washes away from under the trunk, and craters throw
//! nothing out of it. Drawn once per planting into a hold map over the domain (`R32_ROOTS`,
//! `shaders/common/sand_roots.glsl`), which the GPU tools and the sand law read; the CPU keeps a copy
//! for the craters of heavy impacts.

use glam::Vec2;

use crate::world::flora::species::PlantKind;
use crate::world::flora::{FloraLibrary, PlantInstance};

/// One root plate: fully held within `core` of the foot, nothing beyond `edge`.
#[derive(Clone, Copy, Debug)]
pub struct RootPlate {
	pub centre: Vec2,
	pub core: f32,
	pub edge: f32,
}

/// Ring of full hold beyond the trunk's foot and the width the hold runs out over (m), per kind.
struct PlateSize {
	held: f32,
	fade: f32,
}

const MATURE_PALM: PlateSize = PlateSize { held: 0.35, fade: 0.5 };
const YOUNG_PALM: PlateSize = PlateSize { held: 0.2, fade: 0.35 };
/// Shrubs have no trunk axis: their stems stand in a radius scaled with the plant.
const HIBISCUS_STEMS: f32 = 0.15;
const HIBISCUS: PlateSize = PlateSize { held: 0.1, fade: 0.35 };
const NAUPAKA_STEMS: f32 = 0.08;
const NAUPAKA: PlateSize = PlateSize { held: 0.05, fade: 0.25 };

/// The root plates of a planting; grass has none.
pub fn root_plates(library: &FloraLibrary, plants: &[PlantInstance]) -> Vec<RootPlate> {
	plants.iter().filter_map(|plant| plate_of(library, plant)).collect()
}

fn plate_of(library: &FloraLibrary, plant: &PlantInstance) -> Option<RootPlate> {
	let model = library.models.get(plant.model as usize)?;
	let centre = Vec2::new(plant.position.x, plant.position.z);
	let foot = model.trunk.as_ref().map(|axis| axis.radii[0] * plant.scale);
	let (stems, size) = match (model.spec.kind, foot) {
		(PlantKind::Palm, Some(foot)) => (foot, MATURE_PALM),
		(PlantKind::YoungPalm, Some(foot)) => (foot, YOUNG_PALM),
		(PlantKind::Shrub, _) if model.spec.name.starts_with("hibiscus") => (HIBISCUS_STEMS * plant.scale, HIBISCUS),
		(PlantKind::Shrub, _) => (NAUPAKA_STEMS * plant.scale, NAUPAKA),
		_ => return None,
	};
	let core = stems + size.held;
	Some(RootPlate { centre, core, edge: core + size.fade })
}

/// Hold of a plate at `distance` from its centre: 1 inside the core, a smooth fall to 0 at the edge.
fn plate_hold(plate: &RootPlate, distance: f32) -> f32 {
	let t = ((distance - plate.core) / (plate.edge - plate.core).max(1e-4)).clamp(0.0, 1.0);
	1.0 - t * t * (3.0 - 2.0 * t)
}

/// The hold of all plates on a square grid over the domain, centred on the origin.
pub struct RootMap {
	pub cells: usize,
	pub domain: f32,
	/// Row-major, z rows of x cells, 0..1.
	pub hold: Vec<f32>,
}

impl RootMap {
	pub fn draw(plates: &[RootPlate], cells: usize, domain: f32) -> Self {
		let mut hold = vec![0.0f32; cells * cells];
		let cell = domain / cells as f32;
		let to_cell = |world: f32| (world / domain + 0.5) * cells as f32 - 0.5;
		for plate in plates {
			let low = (plate.centre - Vec2::splat(plate.edge)).to_array().map(|v| to_cell(v).floor().max(0.0) as usize);
			let high = (plate.centre + Vec2::splat(plate.edge)).to_array().map(|v| (to_cell(v).ceil().max(0.0) as usize).min(cells - 1));
			for z in low[1]..=high[1] {
				for x in low[0]..=high[0] {
					let point = (Vec2::new(x as f32, z as f32) + 0.5) * cell - Vec2::splat(0.5 * domain);
					let value = plate_hold(plate, point.distance(plate.centre));
					let slot = &mut hold[z * cells + x];
					*slot = slot.max(value);
				}
			}
		}
		Self { cells, domain, hold }
	}

	/// The map of a planting.
	pub fn plant(library: &FloraLibrary, plants: &[PlantInstance], cells: usize, domain: f32) -> Self {
		Self::draw(&root_plates(library, plants), cells, domain)
	}

	pub fn empty() -> Self {
		Self { cells: 1, domain: 1.0, hold: vec![0.0] }
	}

	/// Bilinear hold at a world point, as the GPU samples it.
	pub fn hold_at(&self, point: Vec2) -> f32 {
		let n = self.cells as f32;
		let p = (point / self.domain + 0.5) * n - 0.5;
		let base = p.floor();
		let f = p - base;
		let at = |dx: f32, dz: f32| {
			let x = (base.x + dx).clamp(0.0, n - 1.0) as usize;
			let z = (base.y + dz).clamp(0.0, n - 1.0) as usize;
			self.hold[z * self.cells + x]
		};
		let top = at(0.0, 0.0) + (at(1.0, 0.0) - at(0.0, 0.0)) * f.x;
		let bottom = at(0.0, 1.0) + (at(1.0, 1.0) - at(0.0, 1.0)) * f.x;
		top + (bottom - top) * f.y
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn plate_holds_at_the_trunk_and_lets_go_beyond_its_edge() {
		let plate = RootPlate { centre: Vec2::new(3.0, -2.0), core: 0.6, edge: 1.1 };
		let map = RootMap::draw(&[plate], 1024, 160.0);
		assert!(map.hold_at(plate.centre) > 0.99);
		assert!(map.hold_at(plate.centre + Vec2::new(0.45, 0.0)) > 0.95);
		assert!(map.hold_at(plate.centre + Vec2::new(1.4, 0.0)) < 1e-6);
		let middle = map.hold_at(plate.centre + Vec2::new(0.0, 0.85));
		assert!(middle > 0.2 && middle < 0.8);
	}
}
