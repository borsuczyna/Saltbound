use super::library::FloraLibrary;
use super::placement::{plant, PlantingInput};
use super::species::PlantKind;
use crate::world::island::{Island, IslandParams};

fn checksum(library: &FloraLibrary) -> u64 {
	let words: &[u32] = bytemuck::cast_slice(&library.vertices);
	words.iter().chain(library.indices.iter()).fold(0xcbf2_9ce4_8422_2325u64, |hash, word| (hash ^ *word as u64).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn library_is_deterministic() {
	let first = FloraLibrary::generate();
	let second = FloraLibrary::generate();
	assert_eq!(checksum(&first), checksum(&second));
	for model in &first.models {
		if model.spec.kind == PlantKind::Grass {
			continue;
		}
		assert!(model.lods[0].count > 0, "{} has no mesh", model.spec.name);
		let [near, middle, far] = model.lods.map(|lod| lod.count);
		assert!(near > middle && middle > far, "{} levels do not shrink", model.spec.name);
		let range = model.lods[0];
		let local = model.lods.iter().map(|lod| lod.count).sum::<u32>();
		assert!(range.first + local <= first.indices.len() as u32);
	}
	let index_limit = first.vertices.len() as u32;
	for model in &first.models {
		for lod in model.lods {
			for index in &first.indices[lod.first as usize..(lod.first + lod.count) as usize] {
				assert!(model.vertex_offset + index < index_limit);
			}
		}
	}
}

#[test]
fn mature_palms_are_tall_with_wide_crowns() {
	let library = FloraLibrary::generate();
	for model in library.models.iter().filter(|model| model.spec.kind == PlantKind::Palm) {
		assert!((8.0..16.0).contains(&model.height), "{} height {}", model.spec.name, model.height);
		assert!((3.0..7.0).contains(&model.crown_radius), "{} crown {}", model.spec.name, model.crown_radius);
		let triangles = model.lods.map(|lod| lod.count / 3);
		println!("{}: {:?} triangles", model.spec.name, triangles);
		assert!(triangles[0] < 90_000, "{} has {} triangles", model.spec.name, triangles[0]);
		assert!(triangles[1] < 12_000 && triangles[2] < 2_500, "{} far levels {:?}", model.spec.name, triangles);
	}
}

#[test]
fn planting_is_deterministic_and_follows_the_grove() {
	let library = FloraLibrary::generate();
	let island = Island::new(IslandParams { seed: 7, ..Default::default() });
	let input = PlantingInput { island: &island, rocks: &[], library: &library, seed: 7, density: 1.0 };
	let first = plant(&input);
	let second = plant(&input);
	assert_eq!(first.plants.len(), second.plants.len());
	for (a, b) in first.plants.iter().zip(&second.plants) {
		assert_eq!(a.model, b.model);
		assert_eq!(a.position, b.position);
	}

	let kind = |index: u32| library.models[index as usize].spec.kind;
	let palms: Vec<_> = first.plants.iter().filter(|p| kind(p.model) == PlantKind::Palm).collect();
	let shrubs = first.plants.iter().filter(|p| kind(p.model) == PlantKind::Shrub).count();
	let grass = first.plants.iter().filter(|p| kind(p.model) == PlantKind::Grass).count();
	assert!((25..400).contains(&palms.len()), "{} palms", palms.len());
	assert!(shrubs > 20, "{shrubs} shrubs");
	assert!(grass > 300, "{grass} tussocks");
	assert!(!first.trunks.is_empty());
	let young = first.plants.iter().filter(|p| kind(p.model) == PlantKind::YoungPalm).count();
	println!("{} palms, {young} young palms, {shrubs} shrubs, {grass} tussocks", palms.len());
	assert!(young * 4 < shrubs, "{young} young palms against {shrubs} shrubs");

	// Denser in the grove than on the open beach.
	let point = |p: &&super::PlantInstance| glam::Vec2::new(p.position.x, p.position.z);
	let in_grove = palms.iter().filter(|p| island.grove_density(point(p)) > 0.6).count();
	assert!(in_grove * 3 > palms.len(), "{in_grove} of {} palms in the grove", palms.len());
	for palm in &palms {
		assert!(island.shore_distance(point(palm)) > 6.0);
	}

	let sparse = plant(&PlantingInput { density: 0.3, ..input });
	assert!(sparse.plants.len() < first.plants.len());
}
