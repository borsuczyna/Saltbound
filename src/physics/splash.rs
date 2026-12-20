// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/splash.ts

//! What a stone brings to the surface on entry. The water solver handles its displaced volume
//! itself (the rock instances block and displace the water); this is the crown of spray and the
//! one outward push of the impact.

use glam::DVec3;

use super::events::{Impulse, SprayBurst, SprayKind, WaterEntry};
use super::math::clamp;

/// Drops that a stone of this radius throws up when its crown leaves with `speed`.
pub fn crown_drops(radius: f64, speed: f64) -> f64 {
	let impact = ((speed - 0.25) / 0.62).max(0.2);
	let power = if radius < 0.075 { 1.05 } else { 1.3 };
	clamp(900.0 * (radius / 0.075).powf(power) * (impact / 5.0).powf(1.2), 14.0, 6000.0)
}

/// The spray and the push of a stone breaking through the surface.
pub struct StoneSplash {
	pub burst: SprayBurst,
	pub impulse: Impulse,
}

pub fn stone_splash(e: &WaterEntry) -> StoneSplash {
	let (p, v, r) = (e.position, e.velocity, e.radius);
	let impact = v.y.hypot(0.5 * v.x.hypot(v.z));
	let speed = 0.62 * impact + 0.25;
	let tilt = DVec3::new(0.32 * v.x, speed, 0.32 * v.z);
	let feed = clamp(e.depth / (0.8 * r), 0.0, 1.0);
	let white = clamp((r / 0.12) * (impact / 5.0) * feed, 0.0, 1.0);
	StoneSplash {
		burst: SprayBurst {
			kind: SprayKind::Splash,
			position: p,
			direction: tilt.normalize(),
			speed,
			spread: 0.5,
			radius: r,
			count: crown_drops(r, speed).round() as u32,
			size: 0.0021 * (r / 0.075).sqrt(),
		},
		// One outward push. Water flows back under gravity. Digging and refilling a crater here as
		// well would change the volume and launch fresh waves behind it.
		impulse: Impulse {
			x: p.x,
			z: p.z,
			radius: (1.35 * r).max(0.085),
			lift: 0.0,
			radial: clamp(0.11 * impact, 0.06, 0.65),
			push_x: 0.12 * v.x,
			push_z: 0.12 * v.z,
			foam: 0.34 * white,
		},
	}
}
