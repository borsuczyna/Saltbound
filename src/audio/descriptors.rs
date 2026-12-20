//! CPU mirror of the acoustic descriptor layout (`shaders/audio/acoustic_layout.glsl`) and the
//! decoding of the fixed-point GPU bins into received intensities.

use glam::Vec3;

pub const SECTORS: usize = 16;
pub const RINGS: usize = 6;
pub const FEATURES: usize = 16;
pub const ACOUSTIC_BIN_COUNT: usize = SECTORS * RINGS * FEATURES;

/// Counts per unit of received intensity (2^20).
const FIXED_POINT: f32 = 1_048_576.0;

/// Radius (m) of the disc analysed cell by cell; everything beyond is sampled coarsely.
pub const NEAR_RADIUS: f32 = 20.0;

/// First ring that belongs to the far field (rings 4 and 5 lie beyond `NEAR_RADIUS`).
pub const FIRST_FAR_RING: usize = 4;

/// Representative distance (m) of every ring, used for air absorption.
pub const RING_DISTANCES: [f32; RINGS] = [1.4, 3.4, 7.3, 14.5, 30.0, 75.0];

/// Physical processes measured per bin (same order as the GLSL feature indices).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
	Breaking = 0,
	EntrainedAir = 1,
	Bore = 2,
	SheetFlow = 3,
	Backwash = 4,
	Fizz = 5,
	FoamPop = 6,
	Turbulence = 7,
	Channel = 8,
	Pour = 9,
	Lapping = 10,
	Impact = 11,
	WetArea = 12,
	ChannelSpeed = 13,
	ChannelDepth = 14,
	PourDrop = 15,
}

/// Decoded acoustic descriptor: received intensity per ring, sector and feature.
#[derive(Clone)]
pub struct AcousticField {
	pub listener: Vec3,
	values: Box<[f32; ACOUSTIC_BIN_COUNT]>,
}

impl AcousticField {
	pub fn decode(listener: Vec3, bins: &[u32]) -> Self {
		let mut values = Box::new([0.0; ACOUSTIC_BIN_COUNT]);
		for (value, &counts) in values.iter_mut().zip(bins) {
			*value = counts as f32 / FIXED_POINT;
		}

		Self { listener, values }
	}

	pub fn get(&self, ring: usize, sector: usize, feature: Feature) -> f32 {
		self.values[(ring * SECTORS + sector) * FEATURES + feature as usize]
	}

	/// Sum of one feature over every sector of a ring.
	pub fn ring_total(&self, ring: usize, feature: Feature) -> f32 {
		(0..SECTORS).map(|sector| self.get(ring, sector, feature)).sum()
	}
}

/// World-space horizontal unit vector (x, z) at the centre of `sector`.
pub fn sector_direction(sector: usize) -> glam::Vec2 {
	let azimuth = (sector as f32 + 0.5) / SECTORS as f32 * std::f32::consts::TAU - std::f32::consts::PI;
	glam::Vec2::new(azimuth.cos(), azimuth.sin())
}
