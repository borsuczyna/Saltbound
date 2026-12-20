//! A single large solitary wave sent on demand from the panel ("Send big wave").
//!
//! The wave is one long-crested hump (sech^2 profile) travelling with the main swell train. It is
//! launched well outside the simulation domain, so it is first seen on the open ocean, runs in from
//! the horizon and enters the solver through the wave-maker band like the regular swell. The solver
//! passes and the open-ocean surface evaluate the same profile from `gpu_parameters()`
//! (`bigWaveState` in `shaders/sim/water_swell.glsl`).

/// Distance (m) upstream of the domain edge where the crest starts when the wave is sent.
const LEAD_DISTANCE: f32 = 150.0;
/// Phase speed across the outer shelf (m/s); must match `SHELF_C` in `water_swell.glsl`.
const SHELF_SPEED: f32 = 5.9;
/// Time (in wave periods) the hump needs to leave the domain after its crest entered it.
const CLEAR_PERIODS: f32 = 6.0;

#[derive(Clone, Copy, Default)]
pub struct BigWave {
	/// Solver clock (s) at which the crest reaches the upstream edge of the domain.
	arrival_clock: f32,
	/// Crest height above the still water level (m); 0 = no wave in flight.
	height: f32,
	/// Duration of the hump passing a fixed point (s).
	period: f32,
	/// Solver clock (s) after which the wave has left the domain.
	expiry_clock: f32,
}

impl BigWave {
	/// Sends a wave of `height` (m) and `period` (s) at solver time `now`.
	pub fn launch(now: f32, height: f32, period: f32, domain_size: f32) -> Self {
		let arrival_clock = now + LEAD_DISTANCE / SHELF_SPEED;
		let crossing = domain_size * std::f32::consts::SQRT_2 / SHELF_SPEED;
		Self { arrival_clock, height, period, expiry_clock: arrival_clock + crossing + CLEAR_PERIODS * period }
	}

	/// Drops the wave once it has run through the whole domain.
	pub fn expire(&mut self, now: f32) {
		if self.height > 0.0 && now > self.expiry_clock {
			*self = Self::default();
		}
	}

	pub fn in_flight(&self) -> bool {
		self.height > 0.0
	}

	/// (arrival clock, height, period, 0) as read by the shaders.
	pub fn gpu_parameters(&self) -> [f32; 4] {
		[self.arrival_clock, self.height, self.period, 0.0]
	}
}
