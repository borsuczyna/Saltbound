//! The rules that turn the island into ground cover: where sand turns to soil, how deep the soil
//! is, how dense the canopy stands and how much litter lies on the ground. Every rule reads the
//! shared grove density (`Island::grove_density`) and the distance to the waterline, so soil and
//! litter lie where the flora port plants its palms.

use glam::Vec2;

use crate::world::island::Island;
use crate::world::noise::Noise;

/// Deepest soil over the sand, metres (ground map g = depth / SOIL_DEPTH_RANGE).
pub const SOIL_DEPTH_RANGE: f32 = 0.5;

/// Storm waves and spray keep this much of the beach (m inland of the waterline) free of soil.
const BARE_BEACH: f32 = 7.0;

/// Spacing (m) of the samples that spread litter beyond the edge of the canopy.
const SPILL_REACH: f32 = 3.0;

/// Everything the ground map stores about one point, 0..1 unless noted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundSample {
	/// Share of soil at the surface (0 sand .. 1 soil).
	pub soil: f32,
	/// Thickness of the soil over the sand, metres.
	pub depth: f32,
	/// How closed the canopy above is.
	pub canopy: f32,
	/// How likely a palm stands within a few metres.
	pub palms: f32,
	/// Litter densities (items per unit of the litter layers, see `litter_kinds`).
	pub fine: f32,
	pub woody: f32,
	pub fronds: f32,
	pub coconuts: f32,
}

/// Noise fields of the ground cover, seeded from the island.
pub struct GroundRules {
	blotches: Noise,
	crumbs: Noise,
	humus: Noise,
	clusters: Noise,
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

impl GroundRules {
	pub fn new(seed: u32) -> Self {
		Self {
			blotches: Noise::new(seed ^ 0x5011),
			crumbs: Noise::new(seed ^ 0x2b1d),
			humus: Noise::new(seed ^ 0x6a7e),
			clusters: Noise::new(seed ^ 0x3c0c),
		}
	}

	/// The ground cover at `point`.
	pub fn sample(&self, island: &Island, point: Vec2) -> GroundSample {
		let shore = island.shore_distance(point);
		if shore <= 0.5 {
			return GroundSample::default();
		}

		let grove = island.grove_density(point);
		let spill = self.spill(island, point, grove);
		let slope = self.slope(island, point);
		let height = island.height(point);

		// Soil: the grove floor, with a soft blotchy edge 1-3 m wide (reference film 116 s), none on
		// steep dune faces and windy crests, none on the storm beach.
		let blotch = self.blotches.fbm(point * 0.45, 3) * 0.28 + self.crumbs.fbm(point * 1.6, 2) * 0.1;
		let sheltered = 1.0 - smoothstep(0.32, 0.7, slope) * 0.85;
		let crest = 1.0 - 0.45 * smoothstep(2.6, 4.0, height);
		let inland = smoothstep(BARE_BEACH, BARE_BEACH + 5.0, shore);
		let soil = smoothstep(0.18, 0.5, grove + blotch) * sheltered * crest * inland;

		// Deeper under the closed canopy, a thin skin at the edge of the grove.
		let humus = self.humus.fbm(point * 0.3, 2) * 0.5 + 0.5;
		let depth = soil.sqrt() * SOIL_DEPTH_RANGE * (0.12 + 0.6 * smoothstep(0.3, 1.0, grove) + 0.2 * humus);

		// Palms stand where the grove is densest; fronds and coconuts fall around them.
		let cluster = self.clusters.fbm(point * 0.35, 2) * 0.5 + 0.5;
		let palms = smoothstep(0.5, 0.92, grove) * (0.55 + 0.45 * cluster);

		// Litter: leaflets and leaves under the canopy and blown a few metres out of it, a few
		// drifted leaves on the open berm, branches and husks in clumps.
		let drift = 0.05 * smoothstep(5.0, 12.0, shore);
		let fine = (grove.powf(0.8) * (0.75 + 0.35 * humus) + 0.45 * spill + drift).min(1.0);
		let woody = (grove * (0.35 + 0.65 * cluster) + 0.12 * spill + 0.3 * drift).min(1.0);
		let fronds = (palms * (0.6 + 0.4 * humus) + 0.1 * spill).min(1.0);
		let coconuts = (palms * cluster * cluster).min(1.0);

		GroundSample { soil, depth, canopy: grove, palms, fine, woody, fronds, coconuts }
	}

	/// Canopy a few metres around: litter blows out beyond the edge of the grove.
	fn spill(&self, island: &Island, point: Vec2, here: f32) -> f32 {
		let offsets = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y];
		let around: f32 = offsets.iter().map(|offset| island.grove_density(point + *offset * SPILL_REACH)).sum();
		(0.25 * around - here).max(0.0)
	}

	/// Steepness of the sand (rise over run) over half a metre.
	fn slope(&self, island: &Island, point: Vec2) -> f32 {
		let step = 0.5;
		let dx = island.height(point + Vec2::X * step) - island.height(point - Vec2::X * step);
		let dz = island.height(point + Vec2::Y * step) - island.height(point - Vec2::Y * step);
		Vec2::new(dx, dz).length() / (2.0 * step)
	}
}
