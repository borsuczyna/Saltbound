//! A single large solitary wave sent on demand from the panel ("Send big wave").
//!
//! The wave is one long-crested sech^2 hump travelling on the mean heading of the swell. It is
//! launched well upstream of the simulated square, so it is first seen on the open sea and runs in
//! from the horizon. `seaAt` (shaders/common/sea_sample.glsl) adds it to the swell, so it enters the
//! solver through the same relaxation zone at the rim as the swell, and the solver then shoals,
//! breaks and runs it up the beach like any other wave.

/// Distance (m) upstream of the square where the crest starts when the wave is sent.
const LEAD_DISTANCE: f32 = 150.0;
/// Half widths behind the crest after which the hump has left the square.
const CLEAR_HALF_WIDTHS: f32 = 6.0;
const GRAVITY: f32 = 9.81;

#[derive(Clone, Copy, Default)]
pub struct BigWave {
	/// Solver time (s) at which the wave was sent.
	launch_time: f64,
	/// Crest position along the heading at launch (m, from the centre of the square).
	start: f32,
	/// Crest height above the still water level (m); 0 = no wave in flight.
	height: f32,
	/// Half width of the sech^2 hump (m).
	half_width: f32,
	/// Phase speed on the shelf (m/s), solitary-wave celerity sqrt(g (d + H)).
	celerity: f32,
	/// Crest position (m) beyond which the wave has left the square.
	exit: f32,
}

impl BigWave {
	/// Sends a wave of `height` (m) that takes about `duration` seconds to pass a point, at solver
	/// time `now`, on a heading whose upstream edge of the square lies `edge` metres from its centre.
	pub fn launch(now: f64, height: f32, duration: f32, shelf_depth: f32, edge: f32) -> Self {
		let celerity = (GRAVITY * (shelf_depth + height)).sqrt();
		// Nearly all of a sech^2 hump lies within three half widths of its crest.
		let half_width = (celerity * duration / 6.0).max(2.0);
		Self {
			launch_time: now,
			start: -(edge + LEAD_DISTANCE),
			height,
			half_width,
			celerity,
			exit: edge + CLEAR_HALF_WIDTHS * half_width,
		}
	}

	fn crest(&self, now: f64) -> f32 {
		self.start + self.celerity * (now - self.launch_time) as f32
	}

	/// Drops the wave once it has run through the whole square.
	pub fn expire(&mut self, now: f64) {
		if self.height > 0.0 && self.crest(now) > self.exit {
			*self = Self::default();
		}
	}

	pub fn in_flight(&self) -> bool {
		self.height > 0.0
	}

	pub fn height(&self) -> f32 {
		self.height
	}

	/// (crest position along the heading, height, half width, celerity) at time `now`, as `seaAt` reads it.
	pub fn stage(&self, now: f64) -> [f32; 4] {
		if !self.in_flight() {
			return [0.0; 4];
		}
		[self.crest(now), self.height, self.half_width, self.celerity]
	}
}
