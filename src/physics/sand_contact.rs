// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/sandContact.ts

//! Contact between a body and sand, solved on the level of velocities.
//!
//! Sand is plastic. Each surface point below the undisturbed surface can carry at most a certain
//! force: proportional to the volume it has displaced (resistive force theory of granular media),
//! plus cohesion of damp sand, plus the inertia of the grains that have to get out of the way.
//! Below that limit the point does not move at all; beyond it the sand yields and the body sinks
//! until it can carry the load. Only velocities are corrected, never positions, therefore nothing
//! is ever pushed back out and a body at rest does not creep.

use glam::DVec3;

use super::math::{clamp, smoothstep};
use super::rigid::Rigid;

/// Bulk density of wet sand, kg per cubic metre.
const SAND_DENSITY: f64 = 1750.0;

pub struct SandLaw {
	/// Force per displaced volume, N/m3.
	pub stiffness: f64,
	/// Pa
	pub cohesion: f64,
	/// Pa per m/s
	pub viscosity: f64,
	/// Bearing per metre of the width of the footprint, Pa/m, see WIDTH_BEARING.
	pub width: f64,
}

/// Bearing of sand per metre of the width of the footprint, Pa/m: Terzaghi's width term
/// 0.5 gamma B N_gamma s_gamma, with the unit weight of sand (17 kN/m3), N_gamma = 35 for the
/// angle of friction of beach sand (33 degrees, Vesic) and the shape factor of a round footing,
/// 0.6. A wider footprint has to shear a bigger wedge of sand aside before it sinks. The stiffness
/// (force per displaced volume, the resistive force theory of granular media) was fitted to stones
/// of the hand, whose footprints are at most CALIBRATED wide: it holds their share of this term
/// already, and only what a wider footprint adds is added. Without it a boulder laid down on dry
/// sand sank by a fifth of its radius, where Terzaghi's bearing capacity gives 5 to 8 cm. Loose
/// sand fails by punching rather than by a full wedge (Terzaghi's local shear) and bears about a
/// third, as it does with depth (`firm` in `sand_law`).
const WIDTH_BEARING: f64 = 0.5 * SAND_DENSITY * 9.81 * 35.0 * 0.6;
/// Width of the footprints the stiffness was fitted to, m: a stone of 25 kg pressed 3 cm deep.
const CALIBRATED: f64 = 0.25;

/// Strength of sand as a function of moisture and looseness, both 0..1. Damp is firmest, flooded
/// and stirred is soup.
pub fn sand_law(moisture: f64, looseness: f64) -> SandLaw {
	let damp = smoothstep(0.1, 0.45, moisture);
	let flooded = smoothstep(0.85, 1.0, moisture);
	let firm = 1.0 - 0.7 * clamp(looseness, 0.0, 1.0);
	SandLaw {
		stiffness: (1.0e6 + 1.8e6 * damp - 1.4e6 * flooded) * firm,
		cohesion: (300.0 + 2700.0 * damp - 2500.0 * flooded) * firm,
		viscosity: 3000.0 + 12000.0 * damp - 5000.0 * flooded,
		// Flooded sand weighs only its weight under water on the wedge: 10 instead of 17 kN/m3.
		width: WIDTH_BEARING * firm * (1.0 - 0.42 * flooded),
	}
}

/// Thickness of the top layer of flooded sand that a strong current keeps moving, metres.
const SHEET: f64 = 0.012;
/// How fast a body at rest sinks into that layer, m/s: it digs itself in within a wave or two.
const CREEP: f64 = 0.005;
/// A body that slides through that layer ploughs into it: sinking speed per sliding speed.
const PLOUGH: f64 = 0.15;
/// The deepest a body digs itself in, relative to the height of its centre over its lowest point.
const BURY: f64 = 0.6;

/// How deep the current keeps the sand moving around a body, metres. A pebble in the swash sinks
/// into that layer until it rests on firm sand, as real ones do, and then holds better.
pub fn sheet_of(b: &Rigid) -> f64 {
	let patch = &b.patch;
	if patch.wet < 0.25 {
		return 0.0;
	}
	let speed = patch.flow_x.hypot(patch.flow_z);
	let flow = smoothstep(0.85, 1.0, patch.moisture) * smoothstep(0.25, 0.6, patch.wet) * smoothstep(0.45, 1.2, speed);
	if flow > 0.0 {
		flow * SHEET.min(BURY * -b.lowest())
	} else {
		0.0
	}
}

/// How much more dry sand holds a body that slides over it than damp sand does: twice as much.
const DRY_PLOUGH: f64 = 1.0;

/// Sliding friction on sand. Dry sand heaps up in front of a body that slides over it, so pulling
/// a sledge over dry sand takes about twice the force that damp sand needs (Fall et al., PRL 112,
/// 175502, 2014). A heavy stone that the hands drag over damp sand therefore gets stuck where the
/// sand dries.
pub fn friction_of(b: &Rigid) -> f64 {
	b.material.on_sand * (1.0 + DRY_PLOUGH * (1.0 - smoothstep(0.08, 0.4, b.patch.moisture)))
}

/// Rolling resistance as a lever arm relative to the radius: little on firm wet sand, a lot on dry ripples.
pub fn rolling_of(b: &Rigid) -> f64 {
	let dry = 1.0 - smoothstep(0.08, 0.4, b.patch.moisture);
	b.material.rolling * (1.0 + 2.5 * dry)
}

/// One point of the sand in contact: its frame, lever, response and limits.
struct Touch {
	which: usize,
	arm: DVec3,
	/// Normal (pointing out of the sand) and two tangents.
	axes: [DVec3; 3],
	/// Angular response to a unit impulse along each axis.
	turn: [DVec3; 3],
	effective: [f64; 3],
	impulse: [f64; 3],
	limit: f64,
	goal: f64,
}

/// Changes v and w of the body so that it respects the sand during the next `h` seconds.
/// Returns the sum of normal impulses in newton seconds.
pub fn solve_sand(b: &mut Rigid, inverse_mass: f64, h: f64, iterations: usize) -> f64 {
	let mean = b.shape.mean_radius;
	let ceiling = b.patch.top + 0.02;
	let law = sand_law(b.patch.moisture, b.patch.looseness);
	let sheet = sheet_of(b);
	let friction = friction_of(b);
	let p = b.p;
	let inverse = b.inverse;
	let sand_bounce = b.material.sand_bounce;

	let mut touches: Vec<Touch> = Vec::with_capacity(b.shape.contact.count());
	let mut sink: f64 = 0.0;
	let mut fastest: f64 = 0.0;
	for i in 0..b.shape.contact.count() {
		let local = b.shape.contact.position[i];
		let r_vec = b.r * local;
		if p.y + r_vec.y > ceiling {
			b.normal_force[i] = 0.0;
			continue;
		}
		let normal = b.r * b.shape.contact.normal[i];
		let point = p + r_vec;
		let mapped = b.patch.at(point.x, point.z);
		let (gx, gz) = (b.patch.gx, b.patch.gz);
		let free = b.patch.free(point.x, point.z);
		let velocity = b.v + b.w.cross(r_vec);
		let deep = mapped.max(free) - point.y - 0.5 * h * velocity.y;
		if deep <= 0.0 {
			b.normal_force[i] = 0.0;
			continue;
		}

		// Is there still sand right below the point? The map is coarse compared with a stone, so
		// steep flanks get more tolerance, and a body at rest remembers its own gaps.
		let down = -normal.y;
		let hold = if b.rest_known {
			1.0 - smoothstep(0.004, 0.012, point.y - mapped - b.rest[i])
		} else {
			let flank = ((1.0 - normal.y * normal.y).max(0.0).sqrt() / down.max(0.3)).min(2.0);
			let slack = clamp(0.06 * mean, 0.004, 0.015) + 0.02 * flank;
			1.0 - smoothstep(slack, 2.0 * slack, point.y - mapped)
		};
		if hold <= 0.001 {
			b.normal_force[i] = 0.0;
			continue;
		}

		// The sand pushes along its own normal at first touch and more and more along the body's when buried.
		let printed = smoothstep(0.004, 0.02, free - mapped);
		let sx = gx + (b.patch.base_x - gx) * printed;
		let sz = gz + (b.patch.base_z - gz) * printed;
		let gn = 1.0 / (1.0 + sx * sx + sz * sz).sqrt();
		let k = 0.5 * smoothstep(0.0, 0.35 * mean, deep);
		let push = (DVec3::new(-sx * gn, gn, -sz * gn) * (1.0 - k) - normal * k).normalize();
		let facing = -push.dot(normal);
		if facing < 0.08 {
			b.normal_force[i] = 0.0;
			continue;
		}

		let into = -velocity.dot(push);
		let area = b.shape.contact.area[i];
		let bearing = area * facing * (0.25 + 0.75 * down * down.abs() * if down > 0.0 { 1.0 } else { 0.0 });
		let knee = bearing / (2.0 * std::f64::consts::PI * mean);
		let volume = if deep < knee {
			std::f64::consts::PI * mean * deep * deep
		} else {
			bearing * (deep - 0.5 * knee)
		};
		let footprint = bearing.min(2.0 * std::f64::consts::PI * mean * deep);
		// Width of the footprint of the whole body: the chord of its mean sphere at the depth it has sunk to.
		let sunk = b.sink.max(deep).min(mean);
		let width = 2.0 * (sunk * (2.0 * mean - sunk)).sqrt();
		let mut carry = law.stiffness * volume + (law.cohesion + law.width * (width - CALIBRATED).max(0.0)) * footprint;
		// Sand at rest holds more than sand that is already flowing.
		carry *= 1.0 + 0.35 * (1.0 - smoothstep(0.002, 0.02, into));
		// No viscosity at creeping speed: sand either holds or gives way.
		if into > 0.0 {
			carry += (law.viscosity * (into - 0.02).max(0.0) + SAND_DENSITY * into * into) * footprint;
		}
		carry *= hold;

		sink = sink.max(deep);
		fastest = fastest.max(into);
		let bounce = sand_bounce
			* (0.45 + 0.55 * smoothstep(0.1, 0.5, b.patch.moisture))
			* (1.0 - 0.5 * b.patch.looseness);

		// Contact frame and effective masses.
		let tangent = if push.x.abs() < 0.7 {
			DVec3::new(0.0, push.z, -push.y)
		} else {
			DVec3::new(-push.z, 0.0, push.x)
		}
		.normalize();
		let bitangent = push.cross(tangent);
		let axes = [push, tangent, bitangent];
		let mut turn = [DVec3::ZERO; 3];
		let mut effective = [0.0; 3];
		for e in 0..3 {
			let t = r_vec.cross(axes[e]);
			let u = inverse * t;
			turn[e] = u;
			effective[e] = 1.0 / (inverse_mass + t.dot(u));
		}
		let mut goal = if bounce > 0.0 && into > 0.35 { bounce * into } else { 0.0 };
		// Sand that the current keeps moving gives way below the body until it reaches firm sand,
		// slowly at rest and faster while the body slides through it.
		if deep < sheet && down > 0.0 {
			let along = velocity.dot(push);
			let slide = (velocity.length_squared() - along * along).max(0.0).sqrt();
			goal -= (CREEP + PLOUGH * slide) * down * down * (1.0 - smoothstep(0.6 * sheet, sheet, deep));
		}

		// Warm start with the forces of the last step.
		let limit = carry * h;
		let f = b.friction_force[i];
		let j0 = (b.normal_force[i] * h).min(limit);
		let rub = friction * j0;
		let mut j1 = f.dot(tangent) * h;
		let mut j2 = f.dot(bitangent) * h;
		let l = j1.hypot(j2);
		if l > rub {
			let s = if l > 0.0 { rub / l } else { 0.0 };
			j1 *= s;
			j2 *= s;
		}
		if j0 > 0.0 {
			let impulse = push * j0 + tangent * j1 + bitangent * j2;
			b.v += impulse * inverse_mass;
			b.w += turn[0] * j0 + turn[1] * j1 + turn[2] * j2;
		}
		touches.push(Touch { which: i, arm: r_vec, axes, turn, effective, impulse: [j0, j1, j2], limit, goal });
	}

	b.contacts = touches.len();
	b.sink = sink;
	b.approach = fastest;
	if touches.is_empty() {
		b.load = 0.0;
		b.roll_torque = DVec3::ZERO;
		return 0.0;
	}

	let mut v = b.v;
	let mut w = b.w;

	// Rolling and spinning friction: the sand dents under the load. Part of the iteration, because
	// taking away spin afterwards would leave a creeping body behind.
	let lever = rolling_of(b) * mean;
	let inertia = 3.0 / (inverse.x_axis.x + inverse.y_axis.y + inverse.z_axis.z);
	let mut roll = b.roll_torque * h;
	w += inverse * roll;

	for _ in 0..iterations {
		let sum: f64 = touches.iter().map(|touch| touch.impulse[0]).sum();
		let mut next = roll - w * inertia;
		let length = next.length();
		let strongest = lever * sum;
		if length > strongest {
			next *= strongest / length;
		}
		let change = next - roll;
		roll = next;
		w += inverse * change;
		for touch in &mut touches {
			let r = touch.arm;
			// Friction first, limited by the normal impulse known so far.
			let u = v + w.cross(r);
			let (o1, o2) = (touch.impulse[1], touch.impulse[2]);
			let mut j1 = o1 - touch.effective[1] * u.dot(touch.axes[1]);
			let mut j2 = o2 - touch.effective[2] * u.dot(touch.axes[2]);
			let most = friction * touch.impulse[0];
			let l = j1.hypot(j2);
			if l > most {
				let s = most / l;
				j1 *= s;
				j2 *= s;
			}
			touch.impulse[1] = j1;
			touch.impulse[2] = j2;
			let (d1, d2) = (j1 - o1, j2 - o2);
			v += (touch.axes[1] * d1 + touch.axes[2] * d2) * inverse_mass;
			w += touch.turn[1] * d1 + touch.turn[2] * d2;

			let u = v + w.cross(r);
			let o0 = touch.impulse[0];
			let j0 = clamp(o0 + touch.effective[0] * (touch.goal - u.dot(touch.axes[0])), 0.0, touch.limit);
			touch.impulse[0] = j0;
			let d0 = j0 - o0;
			v += touch.axes[0] * d0 * inverse_mass;
			w += touch.turn[0] * d0;
		}
	}

	let mut total = 0.0;
	for touch in &touches {
		total += touch.impulse[0];
		b.normal_force[touch.which] = touch.impulse[0] / h;
		b.friction_force[touch.which] = (touch.axes[1] * touch.impulse[1] + touch.axes[2] * touch.impulse[2]) / h;
	}
	b.load = total / h;
	b.roll_torque = roll / h;
	b.v = v;
	b.w = w;
	total
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn damp_sand_is_firmest() {
		let dry = sand_law(0.0, 0.0);
		let damp = sand_law(0.5, 0.0);
		let flooded = sand_law(1.0, 0.0);
		assert!(damp.stiffness > flooded.stiffness && flooded.stiffness > dry.stiffness);
		assert!(flooded.width < dry.width);
		assert!(damp.cohesion > dry.cohesion);
		assert!(sand_law(0.5, 1.0).stiffness < damp.stiffness);
	}
}
