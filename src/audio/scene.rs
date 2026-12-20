//! Sound scene: the per-layer control state of the synthesiser, derived from one acoustic
//! descriptor and the current listener orientation. Computed on the game thread, handed to the
//! audio thread through the triple buffer.
//!
//! Each layer is one physical sound process. Its received intensity is a weighted sum of
//! descriptor features over the rings it listens to; its amplitude is `gain * sqrt(intensity)`
//! (incoherent sources add in power). Gains were calibrated on the wave_in / trench captures so
//! that a person standing in the swash hears roughly -18 LUFS before the master volume.

use glam::Vec2;

use super::descriptors::{AcousticField, Feature, FIRST_FAR_RING, RINGS, RING_DISTANCES, SECTORS};
use super::spatial::{ListenerFrame, SpatialImage};

/// Every synthesised water sound, in mixing order (indices into `SoundScene::layers`).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Layer {
	SurfRoar = 0,
	Breaking = 1,
	Bore = 2,
	SwashHiss = 3,
	Backwash = 4,
	Fizz = 5,
	FoamPop = 6,
	Trickle = 7,
	Pour = 8,
	Turbulence = 9,
	Impact = 10,
	Lapping = 11,
}

pub const LAYER_COUNT: usize = 12;

pub const LAYER_NAMES: [&str; LAYER_COUNT] = [
	"surf roar",
	"breaking",
	"bore",
	"swash hiss",
	"backwash",
	"fizz",
	"foam pops",
	"trickle",
	"pour",
	"turbulence",
	"impact",
	"lapping",
];

/// Which rings and features feed a layer, and its calibration gain.
struct LayerRecipe {
	first_ring: usize,
	last_ring: usize,
	features: &'static [(Feature, f32)],
	gain: f32,
}

const NEAR: (usize, usize) = (0, FIRST_FAR_RING - 1);
const FAR: (usize, usize) = (FIRST_FAR_RING, RINGS - 1);

const fn recipe(rings: (usize, usize), features: &'static [(Feature, f32)], gain: f32) -> LayerRecipe {
	LayerRecipe { first_ring: rings.0, last_ring: rings.1, features, gain }
}

const RECIPES: [LayerRecipe; LAYER_COUNT] = [
	recipe(FAR, &[(Feature::Breaking, 1.0), (Feature::EntrainedAir, 0.5), (Feature::Bore, 0.4)], 1.9),
	recipe(NEAR, &[(Feature::Breaking, 1.0), (Feature::EntrainedAir, 0.4)], 0.9),
	recipe(NEAR, &[(Feature::Bore, 1.0)], 0.35),
	recipe(NEAR, &[(Feature::SheetFlow, 1.0)], 0.03),
	recipe(NEAR, &[(Feature::Backwash, 1.0)], 0.05),
	recipe(NEAR, &[(Feature::Fizz, 1.0)], 0.012),
	recipe(NEAR, &[(Feature::FoamPop, 1.0)], 0.045),
	recipe(NEAR, &[(Feature::Channel, 1.0)], 1.2),
	recipe(NEAR, &[(Feature::Pour, 1.0)], 1.2),
	recipe(NEAR, &[(Feature::Turbulence, 1.0)], 0.035),
	recipe(NEAR, &[(Feature::Impact, 1.0)], 0.35),
	recipe(NEAR, &[(Feature::Lapping, 1.0)], 1.0),
];

/// Control state of one layer.
#[derive(Clone, Copy, Default)]
pub struct LayerControl {
	/// Received intensity (descriptor units), drives event rates.
	pub intensity: f32,
	/// Target RMS amplitude of the layer before spatialisation.
	pub level: f32,
	pub image: SpatialImage,
	/// Intensity-weighted mean distance (m) of the sources.
	pub distance: f32,
	/// Layer-specific parameters (trickle: mean speed, mean depth; pour: mean drop).
	pub parameters: [f32; 2],
}

/// Everything the synthesiser needs for one control update.
#[derive(Clone, Copy, Default)]
pub struct SoundScene {
	pub layers: [LayerControl; LAYER_COUNT],
	/// 1 when the listener's ears are below the water surface.
	pub underwater: f32,
}

impl SoundScene {
	/// Builds the scene heard from `field.listener` facing horizontally along `forward` (x, z).
	pub fn from_field(field: &AcousticField, forward: Vec2, underwater: bool) -> Self {
		let listener = ListenerFrame::from_forward(forward);
		let mut scene = Self { underwater: if underwater { 1.0 } else { 0.0 }, ..Default::default() };
		for (index, recipe) in RECIPES.iter().enumerate() {
			scene.layers[index] = Self::layer(field, recipe, &listener);
		}

		let trickle = &mut scene.layers[Layer::Trickle as usize];
		let channel = Self::near_total(field, Feature::Channel).max(1.0e-12);
		trickle.parameters = [
			Self::near_total(field, Feature::ChannelSpeed) / channel,
			Self::near_total(field, Feature::ChannelDepth) / channel,
		];
		let pour = &mut scene.layers[Layer::Pour as usize];
		let pour_total = Self::near_total(field, Feature::Pour).max(1.0e-12);
		pour.parameters = [Self::near_total(field, Feature::PourDrop) / pour_total, 0.0];
		scene
	}

	/// Developer trace (`SALTBOUND_AUDIO_TRACE=1`): per-ring intensity of every audible layer and
	/// the world sector it mostly comes from.
	pub fn trace(field: &AcousticField) -> String {
		let mut lines = String::new();
		for (index, recipe) in RECIPES.iter().enumerate() {
			let mut rings = [0.0f32; RINGS];
			let mut sectors = [0.0f32; SECTORS];
			for ring in recipe.first_ring..=recipe.last_ring {
				for (sector, energy) in sectors.iter_mut().enumerate() {
					let value: f32 =
						recipe.features.iter().map(|&(feature, weight)| weight * field.get(ring, sector, feature)).sum();
					rings[ring] += value;
					*energy += value;
				}
			}
			let total: f32 = rings.iter().sum();
			if total <= 1.0e-9 {
				continue;
			}
			let loudest = (0..SECTORS).max_by(|a, b| sectors[*a].total_cmp(&sectors[*b])).unwrap_or(0);
			let direction = super::descriptors::sector_direction(loudest);
			lines += &format!(
				"  {:<11} {:.2e} rings [{}] from ({:+.2}, {:+.2})\n",
				super::scene::LAYER_NAMES[index],
				total,
				rings.iter().map(|value| format!("{value:.1e}")).collect::<Vec<_>>().join(" "),
				direction.x,
				direction.y
			);
		}
		lines
	}

	fn near_total(field: &AcousticField, feature: Feature) -> f32 {
		(NEAR.0..=NEAR.1).map(|ring| field.ring_total(ring, feature)).sum()
	}

	fn layer(field: &AcousticField, recipe: &LayerRecipe, listener: &ListenerFrame) -> LayerControl {
		let mut sector_energy = [0.0f32; SECTORS];
		let mut distance_weighted = 0.0;
		let mut total = 0.0;
		for ring in recipe.first_ring..=recipe.last_ring {
			for (sector, energy) in sector_energy.iter_mut().enumerate() {
				let value: f32 =
					recipe.features.iter().map(|&(feature, weight)| weight * field.get(ring, sector, feature)).sum();
				*energy += value;
				total += value;
				distance_weighted += value * RING_DISTANCES[ring];
			}
		}

		LayerControl {
			intensity: total,
			level: recipe.gain * total.max(0.0).sqrt(),
			image: SpatialImage::from_sectors(&sector_energy, listener),
			distance: if total > 1.0e-12 { distance_weighted / total } else { RING_DISTANCES[recipe.first_ring] },
			parameters: [0.0; 2],
		}
	}
}
