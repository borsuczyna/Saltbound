// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Events.ts

//! Collects what a frame of physics means for ears and eyes: sounds, pushes on the water, spray.
//!
//! Only stones live on this beach, so the beach ball, the pail and the balls of sand of swash are
//! left out. Prints come from the body maps of the sand simulation; a heavy impact also throws
//! sand out of its crater (`craters`), which the sand simulation takes out of the ground and lets
//! fly (`sim::sand::craters`).
//!
//! The other lists have no consumer yet: the water solver has no impulse input and the audio has
//! no impact sounds. They are filled exactly as in swash so that either can pick them up from
//! `Engine::events` without touching the physics.

#![allow(dead_code)]

use glam::DVec3;

use super::math::{clamp, smoothstep};
use super::rigid::Rigid;
use super::splash::stone_splash;

/// Something broke through the water surface from above in this frame.
#[derive(Clone, Copy, Debug)]
pub struct WaterEntry {
	pub body: usize,
	/// On the water surface.
	pub position: DVec3,
	/// Of the body relative to the water, m/s.
	pub velocity: DVec3,
	/// Mean radius in metres, mass in kg, depth of the water in metres.
	pub radius: f64,
	pub mass: f64,
	pub depth: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpactKind {
	RockSand,
	RockRock,
	RockWater,
	Splash,
}

#[derive(Clone, Copy, Debug)]
pub struct Impact {
	pub kind: ImpactKind,
	pub position: DVec3,
	/// Loudness 0..1.
	pub energy: f64,
	pub size: f64,
	pub wetness: f64,
	/// m/s along the contact normal.
	pub speed: f64,
	/// Mass of the lighter body involved, kg.
	pub mass: f64,
	pub body: usize,
}

/// A push on the water surface: a bump (`lift`), a radial outflow, a drag along and foam.
#[derive(Clone, Copy, Debug, Default)]
pub struct Impulse {
	pub x: f64,
	pub z: f64,
	pub radius: f64,
	pub lift: f64,
	pub radial: f64,
	pub push_x: f64,
	pub push_z: f64,
	pub foam: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SprayKind {
	Sand,
	Splash,
	Drip,
}

#[derive(Clone, Copy, Debug)]
pub struct SprayBurst {
	pub kind: SprayKind,
	pub position: DVec3,
	pub direction: DVec3,
	pub speed: f64,
	pub spread: f64,
	pub radius: f64,
	pub count: u32,
	pub size: f64,
}

/// A heavy body hit the sand hard enough to throw sand out of its crater: `volume` m³ leave from
/// around its print at (x, z), `radius` the body's mean radius, with `velocity`.
#[derive(Clone, Copy, Debug)]
pub struct Crater {
	pub body: usize,
	pub x: f64,
	pub z: f64,
	pub radius: f64,
	pub volume: f64,
	pub moisture: f64,
	pub velocity: DVec3,
}

/// Share of the energy of an impact on sand that throws sand out of the crater, lifting it by about
/// the radius of the body: granular impacts spend most of their energy in friction and compaction,
/// about one per cent on that (Uehara et al., PRL 90, 194301, 2003: the crater grows with the
/// energy to the power 1/4, its volume to 3/4). Below MIN_CRATER m³ the spray of grains alone
/// shows it: pebbles and ordinary throws stay as they were.
const EJECTA: f64 = 0.01;
const MIN_CRATER: f64 = 0.01;
/// Density of the sand thrown out, kg/m³ (swash MATERIALS.sand).
const SAND_THROWN: f64 = 1700.0;
const MAX_CRATERS: usize = 8;

/// Slots of `Rigid::sounded`.
const SOUND_SAND: usize = 0;
const SOUND_SOLID: usize = 1;
const SOUND_SPLASH: usize = 3;
const MAX_IMPULSES: usize = 10;
const MAX_IMPACTS: usize = 24;
const MAX_SPRAYS: usize = 12;
/// Mass of water a splashing body sets in motion, per cubed radius.
const WATER_SHARE: f64 = 4200.0;

/// 0.1 J is barely audible, 10 J is a dull thud, 1 kJ a boulder falling from a metre.
pub fn loudness(joule: f64) -> f64 {
	clamp(0.16 + 0.2 * (joule.max(1e-6) / 0.1).log10(), 0.0, 1.0)
}

#[derive(Default)]
pub struct PhysicsEvents {
	pub impacts: Vec<Impact>,
	pub impulses: Vec<Impulse>,
	pub sprays: Vec<SprayBurst>,
	pub entries: Vec<WaterEntry>,
	pub craters: Vec<Crater>,
}

struct Sound {
	kind: ImpactKind,
	position: DVec3,
	joule: f64,
	speed: f64,
	wetness: f64,
	mass: f64,
}

impl PhysicsEvents {
	/// Start of a frame: forgets the last one.
	pub fn begin(&mut self) {
		self.impacts.clear();
		self.impulses.clear();
		self.sprays.clear();
		self.entries.clear();
		self.craters.clear();
	}

	fn sound(&mut self, b: &mut Rigid, slot: usize, time: f64, gap: f64, s: Sound) {
		let energy = loudness(s.joule);
		if energy < 0.06 || time - b.sounded[slot] < gap || self.impacts.len() >= MAX_IMPACTS {
			return;
		}
		b.sounded[slot] = time;
		self.impacts.push(Impact {
			kind: s.kind,
			position: s.position,
			energy,
			size: 2.0 * b.shape.mean_radius,
			wetness: clamp(s.wetness, 0.0, 1.0),
			speed: s.speed,
			mass: s.mass,
			body: b.id,
		});
	}

	/// A body came down on sand with `speed` along the normal.
	pub fn hit_sand(&mut self, b: &mut Rigid, time: f64, speed: f64) {
		if speed < 0.25 {
			return;
		}
		let p = b.p;
		let patch = &b.patch;
		let under = if patch.wet > 0.4 {
			clamp((patch.surface(p.x, p.z, time) - patch.base) / (2.0 * b.shape.mean_radius), 0.0, 1.0)
		} else {
			0.0
		};
		let joule = 0.5 * b.mass * speed * speed * (1.0 - 0.7 * under);
		let at = DVec3::new(p.x, patch.base, p.z);
		let moisture = patch.moisture;
		let mass = b.mass;
		self.sound(b, SOUND_SAND, time, 0.09, Sound { kind: ImpactKind::RockSand, position: at, joule, speed, wetness: moisture, mass });
		if speed > 1.2 && under < 0.5 && self.sprays.len() < MAX_SPRAYS {
			let r = b.shape.mean_radius;
			let force = smoothstep(1.2, 6.0, speed);
			// A boulder throws a curtain of sand where a pebble throws a pinch: the sand thrown grows
			// with the sand the impact pushes aside, its print, so with the size; and it goes the way
			// the body was going, as the sand in front of a ploughing stone does.
			let big = (r / 0.15).clamp(1.0, 4.0);
			let flat = b.v.x.hypot(b.v.z);
			let lean = if flat > 0.3 { (flat / speed.max(1.0)).min(0.6) } else { 0.0 };
			let n = lean.hypot(1.0);
			let direction = if flat > 0.3 {
				DVec3::new((b.v.x / flat) * lean / n, 1.0 / n, (b.v.z / flat) * lean / n)
			} else {
				DVec3::new(0.0, 1.0 / n, 0.0)
			};
			self.sprays.push(SprayBurst {
				kind: SprayKind::Sand,
				position: at,
				direction,
				speed: 0.35 * speed + 0.3,
				spread: 0.75,
				count: clamp(force * 260.0 * (r / 0.1).sqrt() * big * (1.0 - 0.55 * moisture), 0.0, 420.0 * big).round() as u32,
				size: 0.0012 + 0.0016 * moisture,
				radius: 0.9 * r,
			});
			let volume = (EJECTA * joule / (SAND_THROWN * super::GRAVITY * r)).min(std::f64::consts::PI * r * r * r);
			if volume > MIN_CRATER && self.craters.len() < MAX_CRATERS {
				let up = clamp(0.35 * speed, 1.0, 5.0);
				let velocity = DVec3::new(0.5 * b.v.x, up, 0.5 * b.v.z);
				self.craters.push(Crater { body: b.id, x: p.x, z: p.z, radius: r, volume, moisture, velocity });
			}
		}
	}

	/// Two bodies met. `b` is the one that brought the energy.
	pub fn hit_solid(&mut self, b: &mut Rigid, other_mass: f64, time: f64, speed: f64, at: DVec3, reduced: f64) {
		if speed < 0.12 {
			return;
		}
		let joule = 0.5 * reduced * speed * speed;
		let wetness = b.wetness.max(if b.patch.moisture > 0.8 { 1.0 } else { 0.0 });
		let mass = b.mass.min(other_mass);
		self.sound(b, SOUND_SOLID, time, 0.07, Sound { kind: ImpactKind::RockRock, position: at, joule: joule * 2.0, speed, wetness, mass });
	}

	/// The body broke through the surface with `speed` (m/s downwards, relative to the water).
	/// Pushes water aside and throws drops, both growing with size and speed.
	pub fn enter_water(&mut self, b: &mut Rigid, time: f64, speed: f64) {
		if speed < 0.5 || time - b.sounded[SOUND_SPLASH] < 0.16 {
			return;
		}
		let p = b.p;
		let r = b.shape.mean_radius;
		let level = b.patch.surface(p.x, p.z, time);
		let depth = b.patch.deep.max(0.01);
		let at = DVec3::new(p.x, level, p.z);
		let joule = 0.5 * b.mass.min(WATER_SHARE * r.powi(3)) * speed * speed;
		// A shallow film cannot rise into a crown.
		let body = smoothstep(0.01, 0.6 * r + 0.02, depth);
		let kind = if speed > 2.2 || b.mass > 8.0 { ImpactKind::Splash } else { ImpactKind::RockWater };
		let mass = b.mass;
		self.sound(b, SOUND_SPLASH, time, 0.16, Sound { kind, position: at, joule: joule * (0.35 + 0.65 * body), speed, wetness: 1.0, mass });
		b.sounded[SOUND_SPLASH] = time;

		let velocity = DVec3::new(b.v.x - b.patch.flow_x, b.v.y - b.patch.water_rise, b.v.z - b.patch.flow_z);
		let entry = WaterEntry { body: b.id, position: at, velocity, radius: r, mass, depth };
		self.entries.push(entry);
		let splash = stone_splash(&entry);
		if self.impulses.len() < MAX_IMPULSES {
			self.impulses.push(splash.impulse);
		}
		if self.sprays.len() < MAX_SPRAYS {
			self.sprays.push(splash.burst);
		}
	}

	/// The body left the water upwards: the hole it leaves closes.
	pub fn leave_water(&mut self, b: &Rigid, speed: f64) {
		let r = b.shape.mean_radius;
		if self.impulses.len() < MAX_IMPULSES {
			self.impulses.push(Impulse {
				x: b.p.x,
				z: b.p.z,
				radius: 1.2 * r,
				radial: -0.25 * clamp(speed, 0.0, 2.0),
				foam: 0.25 * smoothstep(0.03, 0.1, r),
				..Impulse::default()
			});
		}
	}

	/// Water runs off a body that came out of the sea: first a gush, then single drops for a few seconds.
	pub fn drip(&mut self, b: &mut Rigid, dt: f64) {
		if self.sprays.len() >= MAX_SPRAYS {
			return;
		}
		let r = b.shape.mean_radius;
		let t = b.dry;
		b.owed += b.drenched
			* (r / 0.1).powf(1.6)
			* (420.0 * (-t / 0.28).exp() + 46.0 * (-t / 1.5).exp() + 7.0 * (-t / 6.0).exp())
			* dt;
		let count = b.owed.floor();
		if count < 1.0 {
			return;
		}
		b.owed -= count;
		let speed = b.speed();
		let direction = if speed > 0.02 { b.v / speed } else { DVec3::NEG_Y };
		self.sprays.push(SprayBurst {
			kind: SprayKind::Drip,
			position: b.p,
			direction,
			speed: speed.max(0.02),
			spread: clamp(1.0 - t / 0.8, 0.0, 0.8),
			count: count as u32,
			size: 0.0024,
			radius: r,
		});
	}

	/// A body that moves through water drags some of it along.
	pub fn stir(&mut self, b: &Rigid, dt: f64) {
		if self.impulses.len() >= MAX_IMPULSES {
			return;
		}
		let patch = &b.patch;
		let r = (1.3 * b.shape.mean_radius).max(0.1);
		let water = std::f64::consts::PI * r * r * patch.deep.max(0.03) * 1025.0;
		let k = -dt / water;
		let push_x = clamp(b.drag.x * k, -0.5, 0.5);
		let push_z = clamp(b.drag.z * k, -0.5, 0.5);
		if push_x.abs() + push_z.abs() < 0.004 {
			return;
		}
		let speed = (b.v.x - patch.flow_x).hypot(b.v.z - patch.flow_z);
		self.impulses.push(Impulse { x: b.p.x, z: b.p.z, radius: r, push_x, push_z, foam: 0.05 * smoothstep(0.8, 2.5, speed), ..Impulse::default() });
	}
}

