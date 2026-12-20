//! The canopy map (binding 187, shaders/flora/flora_canopy.glsl): over the simulation domain, how
//! much sky the crowns cover (r), and the heights of their tops (g) and undersides (b) in units of
//! 20 m. Rasterised on the CPU when the island is planted: each crown a soft disc, palms' open
//! fronds covering less than a dense shrub.

use glam::Vec2;

use crate::world::flora::library::FloraLibrary;
use crate::world::flora::species::PlantKind;
use crate::world::flora::PlantInstance;

pub const CANOPY_RESOLUTION: u32 = 256;
const HEIGHT_SCALE: f32 = 20.0;

struct Crown {
	centre: Vec2,
	radius: f32,
	cover: f32,
	top: f32,
	underside: f32,
}

fn crown_of(library: &FloraLibrary, plant: &PlantInstance) -> Option<Crown> {
	let model = &library.models[plant.model as usize];
	let cover = match model.spec.kind {
		PlantKind::Palm => 0.82,
		PlantKind::YoungPalm => 0.6,
		PlantKind::Shrub => 0.75,
		PlantKind::Grass => return None,
	};
	let centre = plant.position + plant.rotation * (model.crown_centre * plant.scale);
	let radius = model.crown_radius * plant.scale;
	let top = plant.position.y + model.height * plant.scale;
	let underside = match model.spec.kind {
		PlantKind::Palm => centre.y - 0.6 * radius,
		_ => plant.position.y,
	};
	Some(Crown { centre: Vec2::new(centre.x, centre.z), radius, cover, top, underside })
}

/// RGBA8 texels, row by row.
pub fn canopy_texels(library: &FloraLibrary, plants: &[PlantInstance], domain_size: f32) -> Vec<u8> {
	let size = CANOPY_RESOLUTION as usize;
	let texel = domain_size / size as f32;
	let mut open = vec![1.0f32; size * size];
	let mut top = vec![0.0f32; size * size];
	let mut underside = vec![f32::MAX; size * size];
	for crown in plants.iter().filter_map(|plant| crown_of(library, plant)) {
		let reach = crown.radius + texel;
		let to_texel = |value: f32| ((value + 0.5 * domain_size) / texel - 0.5).max(0.0);
		let x0 = to_texel(crown.centre.x - reach).floor() as usize;
		let x1 = (to_texel(crown.centre.x + reach).ceil() as usize).min(size - 1);
		let y0 = to_texel(crown.centre.y - reach).floor() as usize;
		let y1 = (to_texel(crown.centre.y + reach).ceil() as usize).min(size - 1);
		for y in y0..=y1 {
			for x in x0..=x1 {
				let point = (Vec2::new(x as f32, y as f32) + 0.5) * texel - Vec2::splat(0.5 * domain_size);
				let share = 1.0 - (point.distance(crown.centre) / crown.radius).clamp(0.0, 1.0);
				if share <= 0.0 {
					continue;
				}
				let index = y * size + x;
				// Denser towards the middle of the crown.
				let cover = crown.cover * (share * (2.0 - share)).sqrt();
				open[index] *= 1.0 - cover;
				top[index] = top[index].max(crown.top);
				underside[index] = underside[index].min(crown.underside);
			}
		}
	}
	let unit = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
	let mut texels = Vec::with_capacity(size * size * 4);
	for index in 0..size * size {
		let covered = 1.0 - open[index];
		let low = if underside[index] == f32::MAX { 0.0 } else { underside[index] };
		texels.extend_from_slice(&[unit(covered), unit(top[index] / HEIGHT_SCALE), unit(low / HEIGHT_SCALE), 255]);
	}
	texels
}
