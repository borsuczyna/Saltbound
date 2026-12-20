//! Deterministic placement of the rock field along the spawn shore: hand-composed groups that the
//! comparison presets look at, plus a scattered population with the film's size distribution
//! (many cobbles, fewer boulders, a few giants), on the dry beach, in the swash and offshore.

use glam::{Quat, Vec2, Vec3};

use super::archetypes::{RockArchetype, ARCHETYPES, GRANITE_DENSITY};
use super::RockInstance;
use crate::world::island::Island;

/// Rocks lighter than this can be lifted and thrown; heavier ones are "too heavy to lift".
pub const MOVABLE_MASS_LIMIT: f32 = 30.0;
pub const MAX_ROCKS: usize = 64;

/// Where along the shore-normal line a rock sits.
#[derive(Clone, Copy)]
pub enum Along {
	/// Metres seaward from the spawn point (negative = inland).
	Forward(f32),
	/// First point seaward of the spawn whose sand height drops below this height (m).
	SandHeight(f32),
}

/// One placement request in the shore frame of the spawn point.
#[derive(Clone, Copy)]
pub struct RockSpot {
	/// Metres along the shore (positive = to the right when facing the sea).
	pub lateral: f32,
	pub along: Along,
	/// Largest horizontal diameter (m).
	pub diameter: f32,
	pub archetype: usize,
	pub yaw_degrees: f32,
	pub tilt_degrees: f32,
	/// Fraction of the rock's height buried below the sand.
	pub embed: f32,
	/// -1 cool grey .. 1 warm.
	pub tint: f32,
	pub lichen: f32,
}

const fn spot(lateral: f32, along: Along, diameter: f32, archetype: usize, yaw_degrees: f32, embed: f32) -> RockSpot {
	RockSpot { lateral, along, diameter, archetype, yaw_degrees, tilt_degrees: 4.0, embed, tint: 0.4, lichen: 0.55 }
}

/// Composed groups: the shore in front of the spawn (sunset_shore, rocks_sunset_shore), the swash
/// rocks of rocks_swash / rock_closeup / wet_rock, the "too heavy" rock in the dry sand and the
/// submerged boulders of the underwater preset.
pub const COMPOSED_SPOTS: &[RockSpot] = &[
	// Foreground left on the damp sand and a swash pair to the right (film 1 s).
	spot(-2.6, Along::SandHeight(0.08), 0.62, 3, 25.0, 0.18),
	spot(3.4, Along::SandHeight(-0.02), 1.15, 1, -40.0, 0.22),
	spot(5.2, Along::SandHeight(-0.12), 0.75, 4, 70.0, 0.15),
	// Group on the waterline to the left (film 92 s / 306 s): a cracked pillow boulder and company.
	spot(-9.5, Along::SandHeight(0.02), 1.9, 0, 15.0, 0.20),
	spot(-7.6, Along::SandHeight(0.06), 0.55, 7, 80.0, 0.15),
	spot(-11.6, Along::SandHeight(-0.04), 1.3, 2, -20.0, 0.18),
	spot(-12.9, Along::SandHeight(0.10), 0.38, 4, 10.0, 0.15),
	// Swash rocks right in front of the close presets.
	spot(0.4, Along::SandHeight(-0.03), 1.10, 1, -10.0, 0.20),
	spot(1.6, Along::SandHeight(0.03), 0.42, 4, 35.0, 0.15),
	spot(-1.0, Along::SandHeight(0.0), 0.30, 7, 120.0, 0.12),
	// Dry beach: the "too heavy to lift" rock pressed into the sand, a few loose cobbles.
	spot(1.8, Along::Forward(-3.0), 0.55, 7, 30.0, 0.32),
	spot(-4.4, Along::Forward(-5.5), 0.75, 6, -60.0, 0.25),
	spot(4.6, Along::Forward(-7.0), 0.24, 4, 0.0, 0.10),
	spot(-1.6, Along::Forward(-1.5), 0.18, 7, 45.0, 0.10),
	// Giant half-submerged boulder offshore to the right (film 264 s) and a far-right pair.
	spot(11.0, Along::SandHeight(-0.30), 2.8, 5, 20.0, 0.18),
	spot(17.0, Along::SandHeight(0.04), 1.6, 1, 55.0, 0.20),
	spot(19.0, Along::SandHeight(-0.40), 1.2, 6, -30.0, 0.18),
	// Big cracked pillows far left (film 300 s).
	spot(-19.0, Along::SandHeight(0.05), 3.0, 0, -25.0, 0.22),
	spot(-16.4, Along::SandHeight(-0.12), 1.0, 2, 40.0, 0.18),
	// Submerged boulders with algae (film 216-232 s).
	spot(2.0, Along::SandHeight(-1.15), 2.2, 0, 10.0, 0.15),
	spot(-4.0, Along::SandHeight(-1.35), 1.6, 5, 75.0, 0.15),
	spot(6.5, Along::SandHeight(-1.6), 2.6, 1, -35.0, 0.15),
	spot(-1.0, Along::SandHeight(-1.9), 1.2, 3, 20.0, 0.12),
];

/// Small deterministic generator (SplitMix64) so every run places the same rocks.
struct Random(u64);

impl Random {
	fn next(&mut self) -> f32 {
		self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
		let mut value = self.0;
		value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
		value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
		value ^= value >> 31;
		(value >> 40) as f32 / (1u64 << 24) as f32
	}

	fn range(&mut self, low: f32, high: f32) -> f32 {
		low + (high - low) * self.next()
	}
}

/// Shore frame of the spawn point: origin, seaward and lateral unit vectors.
pub struct ShoreFrame {
	pub origin: Vec2,
	pub seaward: Vec2,
	pub lateral: Vec2,
}

impl ShoreFrame {
	pub fn new(island: &Island) -> Self {
		let (origin, seaward) = island.find_spawn();
		Self { origin, seaward, lateral: Vec2::new(-seaward.y, seaward.x) }
	}

	pub fn point(&self, lateral: f32, forward: f32) -> Vec2 {
		self.origin + self.lateral * lateral + self.seaward * forward
	}

	/// Forward distance along the line at `lateral` where the sand first drops below `height`.
	pub fn forward_at_height(&self, island: &Island, lateral: f32, height: f32) -> f32 {
		let mut forward = -12.0;
		while forward < 60.0 {
			if island.height(self.point(lateral, forward)) <= height {
				return forward;
			}
			forward += 0.05;
		}
		forward
	}
}

pub fn place(island: &Island, seed: u32) -> Vec<RockInstance> {
	let frame = ShoreFrame::new(island);
	let mut random = Random(0x5eed_0000 ^ seed as u64);
	let mut instances: Vec<RockInstance> = Vec::new();

	for request in COMPOSED_SPOTS {
		if let Some(instance) = build_instance(island, &frame, request, &mut random, &instances) {
			instances.push(instance);
		}
	}

	// Scattered population: power-law sizes, mostly along the swash, some inland and offshore.
	let mut attempts = 0;
	while instances.len() < MAX_ROCKS - 8 && attempts < 600 {
		attempts += 1;
		let size_sample = random.next();
		let diameter = 0.16 * (1.0 / (1.0 - 0.93 * size_sample)).powf(0.75);
		let height = match random.next() {
			zone if zone < 0.55 => random.range(-0.25, 0.12),
			zone if zone < 0.80 => random.range(0.12, 0.9),
			_ => random.range(-0.9, -0.25),
		};
		let archetype = if diameter < 0.45 {
			[3, 4, 6, 7][(random.next() * 4.0) as usize % 4]
		} else {
			(random.next() * ARCHETYPES.len() as f32) as usize % ARCHETYPES.len()
		};
		let request = RockSpot {
			lateral: random.range(-34.0, 34.0),
			along: Along::SandHeight(height),
			diameter: diameter.min(2.4),
			archetype,
			yaw_degrees: random.range(0.0, 360.0),
			tilt_degrees: random.range(0.0, 9.0),
			embed: random.range(0.08, 0.3),
			tint: random.range(-0.6, 1.0),
			lichen: random.range(0.3, 0.9),
		};
		if let Some(instance) = build_instance(island, &frame, &request, &mut random, &instances) {
			instances.push(instance);
		}
	}

	for (index, instance) in instances.iter_mut().enumerate() {
		instance.wetness_tile = index as u32;
	}
	instances
}

fn build_instance(
	island: &Island,
	frame: &ShoreFrame,
	request: &RockSpot,
	random: &mut Random,
	existing: &[RockInstance],
) -> Option<RockInstance> {
	let archetype: &RockArchetype = &ARCHETYPES[request.archetype];
	let forward = match request.along {
		Along::Forward(forward) => forward,
		Along::SandHeight(height) => frame.forward_at_height(island, request.lateral, height),
	};
	let site = frame.point(request.lateral, forward);

	let extent = archetype.horizontal_extent();
	let scale = request.diameter / (2.0 * extent[0].max(extent[1]));
	let footprint = [extent[0] * scale, extent[1] * scale];
	let radius = archetype.bounding_radius() * scale;

	// Keep a gap to every rock already placed (composed groups may touch, the scatter may not).
	let footprint_radius = footprint[0].max(footprint[1]);
	for other in existing {
		let gap = Vec2::new(other.center.x, other.center.z).distance(site);
		if gap < footprint_radius + other.footprint[0].max(other.footprint[1]) + 0.15 {
			return None;
		}
	}

	let yaw = request.yaw_degrees.to_radians();
	let tilt_axis = Vec3::new(random.range(-1.0, 1.0), 0.0, random.range(-1.0, 1.0)).normalize_or_zero();
	let tilt = Quat::from_axis_angle(if tilt_axis == Vec3::ZERO { Vec3::X } else { tilt_axis }, request.tilt_degrees.to_radians());
	let rotation = tilt * Quat::from_rotation_y(yaw);

	// Rest on the low side of the footprint, then sink by the requested fraction of the height.
	let ground = resting_ground(island, site, footprint, yaw);
	let height = (archetype.top_height() - archetype.base_height) * scale;
	let center_y = ground - request.embed * height - archetype.base_height * scale;

	let volume = archetype.approximate_volume() * scale * scale * scale;
	let mass = volume * GRANITE_DENSITY;
	Some(RockInstance {
		archetype: request.archetype,
		center: Vec3::new(site.x, center_y, site.y),
		rotation,
		scale,
		radius,
		mass,
		movable: mass < MOVABLE_MASS_LIMIT,
		colour_seed: random.next(),
		tint: request.tint,
		lichen: request.lichen,
		footprint,
		yaw,
		embed_depth: request.embed * height,
		wetness_tile: 0,
		motion: super::RockMotion { fixed: mass >= MOVABLE_MASS_LIMIT, ..Default::default() },
	})
}

/// Sand height the rock settles to: between the lowest and the mean height under its footprint.
fn resting_ground(island: &Island, site: Vec2, footprint: [f32; 2], yaw: f32) -> f32 {
	let mut lowest = island.height(site);
	let mut sum = lowest;
	let samples = 12;
	for sample in 0..samples {
		let angle = sample as f32 / samples as f32 * std::f32::consts::TAU;
		let local = Vec2::new(angle.cos() * footprint[0], angle.sin() * footprint[1]) * 0.8;
		let rotated = Vec2::new(local.x * yaw.cos() + local.y * yaw.sin(), -local.x * yaw.sin() + local.y * yaw.cos());
		let height = island.height(site + rotated);
		lowest = lowest.min(height);
		sum += height;
	}
	let mean = sum / (samples + 1) as f32;
	0.5 * (lowest + mean)
}
