//! Rigid-body motion of thrown rocks on the CPU (a handful of bodies at most).
//!
//! Every moving rock is a body with linear and angular velocity, integrated in sub-steps:
//! gravity with buoyancy and drag in water, then contacts of its surface points
//! (`collision_shape.rs`) against the sand heightfield mirror and the other rocks, resolved with
//! sequential impulses (restitution, Coulomb friction). Sand absorbs: dry loose sand barely
//! bounces and swallows the rock deeper than damp, firm sand.
//!
//! The sand reacts through `RockImprint`s (see `sand_contact.rs`): an impact presses a crater
//! sized by the impact energy and throws sand up, a sliding or rolling rock ploughs a furrow,
//! and a rock coming to rest settles a little into loose sand. The imprints are applied to the
//! detail heights on the GPU; the body remembers the dent it made so it does not climb back out
//! onto the (coarser) heightfield mirror.

use glam::{Quat, Vec2, Vec3};

use super::archetypes::{ARCHETYPES, GRANITE_DENSITY};
use super::collision_shape::{local_distance, local_normal, CollisionShapes};
use super::sand_contact::RockImprint;
use super::RockInstance;
use crate::world::heightfield::HeightField;

const GRAVITY: f32 = 9.81;
const WATER_DENSITY: f32 = 1025.0;
const SUBSTEPS: usize = 4;
const AIR_DRAG: f32 = 0.02;
const WATER_DRAG: f32 = 2.4;
const WATER_ANGULAR_DRAG: f32 = 3.0;
const CONTACTS_PER_STEP: usize = 6;
const SOLVER_ITERATIONS: usize = 2;
const POSITION_CORRECTION: f32 = 0.8;
/// Approach speed below which contacts do not bounce (m/s).
const BOUNCE_THRESHOLD: f32 = 0.5;
const ROCK_ON_ROCK_RESTITUTION: f32 = 0.35;
const ROCK_ON_ROCK_FRICTION: f32 = 0.5;

/// Impacts: slower contacts are rolling or sliding, not impacts (m/s).
const IMPACT_SPEED: f32 = 1.0;
/// Frames without contact before a new contact counts as an impact.
const AIRBORNE_FRAMES_FOR_IMPACT: u32 = 3;
/// Bearing resistance of loose dry sand to a penetrating body (Pa).
const SAND_RESISTANCE: f32 = 55_000.0;
const EJECTA_SPEED_THRESHOLD: f32 = 2.5;
const EJECTA_SPEED_RANGE: f32 = 7.0;
const MAX_EJECTED_FRACTION: f32 = 0.35;
/// Every frame the rock touches the sand its body is stamped where it is: the sand inside it goes
/// to a rim. A touch presses a little (m, loose dry sand); sliding or rolling ploughs a furrow up
/// to `PLOUGH_SINK` deep with the sand pushed ahead of the motion from `PLOUGH_SPEED` on.
const TOUCH_SINK: f32 = 0.002;
const PLOUGH_SINK: f32 = 0.005;
const PLOUGH_SPEED: f32 = 0.15;
/// Resistance of the sand to a rock rolling or sliding through it, as a share of its weight:
/// a base rolling resistance plus ploughing that grows with the looseness of the sand.
const SAND_ROLLING_RESISTANCE: f32 = 0.15;
const SAND_PLOUGH_RESISTANCE: f32 = 0.3;
/// Share of the horizontal speed an impact into loose dry sand swallows (the rock digs in).
const IMPACT_HORIZONTAL_LOSS: f32 = 0.55;
/// Sand is plastic: it lets a rock rise off it at most this fast (m/s). Without it an irregular,
/// spinning rock levers itself up on its corners and hops along instead of digging in.
const SAND_MAX_REBOUND: f32 = 0.1;
/// Settling of a rock coming to rest in loose dry sand (m).
const SETTLE_DEPTH: f32 = 0.012;
const REST_SPEED: f32 = 0.08;
const REST_ANGULAR_SPEED: f32 = 0.3;
const REST_FRAMES: u32 = 20;
const MAX_FLIGHT_SECONDS: f32 = 25.0;

/// How the sand under a contact answers: bounce, friction and how easily it yields.
#[derive(Clone, Copy)]
pub struct SandResponse {
	restitution: f32,
	friction: f32,
	/// 1 = loose dry sand, smaller = damp / wet sand that yields less.
	looseness: f32,
	rolling_damping: f32,
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
	let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

pub fn sand_response(field: &HeightField, point: Vec2) -> SandResponse {
	if field.water_depth_at(point) > 0.02 {
		return SandResponse { restitution: 0.02, friction: 0.5, looseness: 0.6, rolling_damping: 3.0 };
	}
	let damp = smoothstep(0.1, 0.4, field.moisture_at(point));
	SandResponse {
		restitution: 0.03 + 0.07 * damp,
		friction: 0.70 - 0.15 * damp,
		looseness: 1.0 - 0.55 * damp,
		rolling_damping: 6.0 - 3.5 * damp,
	}
}

fn sand_normal(field: &HeightField, point: Vec2) -> Vec3 {
	let offset = 0.1;
	let slope_x = field.height_at(point + Vec2::X * offset) - field.height_at(point - Vec2::X * offset);
	let slope_z = field.height_at(point + Vec2::Y * offset) - field.height_at(point - Vec2::Y * offset);
	Vec3::new(-slope_x, 2.0 * offset, -slope_z).normalize()
}

/// A crater the body made, lowering its own ground until it leaves it.
#[derive(Clone, Copy)]
struct Dent {
	center: Vec2,
	radius: f32,
	depth: f32,
}

#[derive(Clone, Copy)]
struct Contact {
	point: Vec3,
	normal: Vec3,
	depth: f32,
	on_sand: bool,
}

pub struct RockBody {
	pub instance: usize,
	velocity: Vec3,
	angular_velocity: Vec3,
	airborne_frames: u32,
	still_frames: u32,
	age: f32,
	dent: Option<Dent>,
}

#[derive(Default)]
pub struct StepReport {
	/// Some rock moved this frame (instances must be uploaded).
	pub moved: bool,
	/// Some rock came to rest this frame (static rock data such as the height map must refresh).
	pub settled: bool,
}

pub struct RockDynamics {
	shapes: CollisionShapes,
	bodies: Vec<RockBody>,
}

impl RockDynamics {
	pub fn new() -> Self {
		Self { shapes: CollisionShapes::build(), bodies: Vec::new() }
	}

	pub fn clear(&mut self) {
		self.bodies.clear();
	}

	/// Surface points of an archetype (local, unscaled), for sand contact of a held rock.
	pub fn shape_points(&self, archetype: usize) -> &[Vec3] {
		&self.shapes.points[archetype]
	}

	pub fn is_moving(&self, instance: usize) -> bool {
		self.bodies.iter().any(|body| body.instance == instance)
	}

	/// Stops simulating a rock (it was picked up).
	pub fn remove(&mut self, instance: usize) {
		self.bodies.retain(|body| body.instance != instance);
	}

	/// Sets a rock in motion (thrown or dropped).
	pub fn launch(&mut self, instance: usize, velocity: Vec3, angular_velocity: Vec3) {
		self.remove(instance);
		self.bodies.push(RockBody {
			instance,
			velocity,
			angular_velocity,
			airborne_frames: AIRBORNE_FRAMES_FOR_IMPACT,
			still_frames: 0,
			age: 0.0,
			dent: None,
		});
	}

	/// Advances every body by `dt`, moving the instances and collecting the sand imprints.
	pub fn step(&mut self, rocks: &mut [RockInstance], field: &HeightField, dt: f32, imprints: &mut Vec<RockImprint>) -> StepReport {
		let mut report = StepReport::default();
		let mut finished = Vec::new();
		for body_index in 0..self.bodies.len() {
			let instance = self.bodies[body_index].instance;
			if instance >= rocks.len() {
				finished.push(body_index);
				continue;
			}
			report.moved = true;
			let outcome = self.advance_body(body_index, rocks, field, dt, imprints);
			if outcome == BodyOutcome::Resting {
				report.settled = true;
				finished.push(body_index);
			}
		}
		for index in finished.into_iter().rev() {
			self.bodies.remove(index);
		}
		report
	}

	fn advance_body(
		&mut self,
		body_index: usize,
		rocks: &mut [RockInstance],
		field: &HeightField,
		dt: f32,
		imprints: &mut Vec<RockImprint>,
	) -> BodyOutcome {
		let instance = self.bodies[body_index].instance;
		let rock = rocks[instance];
		let mass = rock.mass.max(0.1);
		let inertia = 0.4 * mass * (0.75 * rock.radius).powi(2);
		let points = &self.shapes.points[rock.archetype];
		let step = dt / SUBSTEPS as f32;

		let mut body_state = BodyState { center: rock.center, rotation: rock.rotation, velocity: Vec3::ZERO, angular_velocity: Vec3::ZERO };
		{
			let body = &self.bodies[body_index];
			body_state.velocity = body.velocity;
			body_state.angular_velocity = body.angular_velocity;
		}
		let dent = self.bodies[body_index].dent;

		let mut touched_sand = false;
		let mut impact_speed: f32 = 0.0;
		let mut impact_response = None;
		for _ in 0..SUBSTEPS {
			apply_forces(&mut body_state, field, rock.radius, step);
			body_state.center += body_state.velocity * step;
			body_state.rotation = (Quat::from_scaled_axis(body_state.angular_velocity * step) * body_state.rotation).normalize();

			let contacts = gather_contacts(&body_state, &rock, points, rocks, instance, field, dent);
			let mut deepest: Option<Contact> = None;
			for _ in 0..SOLVER_ITERATIONS {
				for contact in &contacts {
					let response = if contact.on_sand {
						sand_response(field, Vec2::new(contact.point.x, contact.point.z))
					} else {
						SandResponse { restitution: ROCK_ON_ROCK_RESTITUTION, friction: ROCK_ON_ROCK_FRICTION, looseness: 0.0, rolling_damping: 0.0 }
					};
					let approach = resolve_contact(&mut body_state, contact, mass, inertia, response);
					if contact.on_sand && approach > impact_speed {
						impact_speed = approach;
						impact_response = Some(response);
					}
				}
			}
			if contacts.iter().any(|contact| contact.on_sand) {
				body_state.velocity.y = body_state.velocity.y.min(SAND_MAX_REBOUND);
			}
			for contact in &contacts {
				touched_sand |= contact.on_sand;
				if deepest.map_or(true, |current| contact.depth > current.depth) {
					deepest = Some(*contact);
				}
			}
			if let Some(contact) = deepest {
				body_state.center += contact.normal * contact.depth * POSITION_CORRECTION;
				if contact.on_sand {
					let response = sand_response(field, Vec2::new(contact.point.x, contact.point.z));
					body_state.angular_velocity *= (-response.rolling_damping * step).exp();
					apply_sand_resistance(&mut body_state, contact.normal, response, rock.radius, step);
				}
			}
		}

		let body = &mut self.bodies[body_index];
		body.velocity = body_state.velocity;
		body.angular_velocity = body_state.angular_velocity;
		body.age += dt;
		rocks[instance].center = body_state.center;
		rocks[instance].rotation = body_state.rotation;

		let center = body_state.center;
		let horizontal = Vec2::new(body.velocity.x, body.velocity.z);
		let direction = horizontal.normalize_or_zero();
		let submerged = field.water_depth_at(Vec2::new(center.x, center.z)) > 0.02;

		// Impact: a crater sized by the energy of the approach, sand thrown up above a speed.
		if impact_speed > IMPACT_SPEED && body.airborne_frames >= AIRBORNE_FRAMES_FOR_IMPACT {
			let response = impact_response.unwrap_or(sand_response(field, Vec2::new(center.x, center.z)));
			let energy = 0.5 * mass * impact_speed * impact_speed;
			let area = std::f32::consts::PI * (0.5 * rock.radius).powi(2);
			let sink = (response.looseness * energy / (area * SAND_RESISTANCE)).clamp(0.004, 0.45 * rock.radius);
			let ejected = if submerged {
				0.0
			} else {
				((impact_speed - EJECTA_SPEED_THRESHOLD) / EJECTA_SPEED_RANGE).clamp(0.0, MAX_EJECTED_FRACTION) * response.looseness
			};
			imprints.push(RockImprint {
				instance,
				center,
				radius: rock.radius,
				sink,
				direction,
				plough: 0.3,
				ejected_fraction: ejected,
				eject_speed: 0.35 * impact_speed,
			});
			body.dent = Some(Dent { center: Vec2::new(center.x, center.z), radius: 0.8 * rock.radius, depth: sink });
			let kept = 1.0 - IMPACT_HORIZONTAL_LOSS * response.looseness;
			body.velocity.x *= kept;
			body.velocity.z *= kept;
			body.angular_velocity *= kept * kept;
		} else if touched_sand {
			imprints.push(contact_imprint(instance, &rocks[instance], horizontal, sand_response(field, Vec2::new(center.x, center.z))));
		}
		body.airborne_frames = if touched_sand { 0 } else { body.airborne_frames + 1 };

		// Rest: still for a while on the sand, or out of time.
		let still = touched_sand && body.velocity.length() < REST_SPEED && body.angular_velocity.length() < REST_ANGULAR_SPEED;
		body.still_frames = if still { body.still_frames + 1 } else { 0 };
		let lost = center.y < -30.0 || body.age > MAX_FLIGHT_SECONDS;
		if body.still_frames >= REST_FRAMES || lost {
			let response = sand_response(field, Vec2::new(center.x, center.z));
			let settle = if submerged { 0.0 } else { SETTLE_DEPTH * response.looseness * (rock.radius / 0.15).sqrt().min(2.0) };
			rocks[instance].center.y -= settle;
			imprints.push(RockImprint {
				instance,
				center: rocks[instance].center,
				radius: rock.radius,
				sink: 0.0,
				direction: Vec2::ZERO,
				plough: 0.0,
				ejected_fraction: 0.0,
				eject_speed: 0.0,
			});
			return BodyOutcome::Resting;
		}
		BodyOutcome::Moving
	}
}

#[derive(PartialEq, Eq)]
enum BodyOutcome {
	Moving,
	Resting,
}

struct BodyState {
	center: Vec3,
	rotation: Quat,
	velocity: Vec3,
	angular_velocity: Vec3,
}

/// Gravity, buoyancy and drag; the submerged share comes from the water depth under the rock.
fn apply_forces(state: &mut BodyState, field: &HeightField, radius: f32, step: f32) {
	let point = Vec2::new(state.center.x, state.center.z);
	let submerged = field.water_surface_at(point).map_or(0.0, |surface| {
		let reach = 0.7 * radius;
		((surface - (state.center.y - reach)) / (2.0 * reach)).clamp(0.0, 1.0)
	});
	let buoyancy = submerged * WATER_DENSITY / GRANITE_DENSITY;
	state.velocity.y -= GRAVITY * (1.0 - buoyancy) * step;
	state.velocity *= (-(AIR_DRAG + submerged * WATER_DRAG) * step).exp();
	state.angular_velocity *= (-submerged * WATER_ANGULAR_DRAG * step).exp();
}

/// The trace of a rock touching the sand this frame: its body pressed in a little, a furrow with
/// the sand ploughed ahead when it slides or rolls. Also used for a rock dragged by the hand.
pub fn contact_imprint(instance: usize, rock: &RockInstance, horizontal_velocity: Vec2, response: SandResponse) -> RockImprint {
	let motion = smoothstep(0.0, PLOUGH_SPEED, horizontal_velocity.length());
	RockImprint {
		instance,
		center: rock.center,
		radius: rock.radius,
		sink: (TOUCH_SINK + (PLOUGH_SINK - TOUCH_SINK) * motion) * response.looseness,
		direction: horizontal_velocity.normalize_or_zero(),
		plough: motion,
		ejected_fraction: 0.0,
		eject_speed: 0.0,
	}
}

/// How deep the rock's surface points reach below the sand heightfield (negative = clear of it).
pub fn sand_penetration(rock: &RockInstance, points: &[Vec3], field: &HeightField) -> f32 {
	points
		.iter()
		.map(|local| {
			let point = rock.center + rock.rotation * (*local * rock.scale);
			field.height_at(Vec2::new(point.x, point.z)) - point.y
		})
		.fold(f32::NEG_INFINITY, f32::max)
}

/// Rolling resistance and ploughing: the sand brakes the motion along its surface and the spin
/// of the rock (as a rim speed), never past rest.
fn apply_sand_resistance(state: &mut BodyState, normal: Vec3, response: SandResponse, radius: f32, step: f32) {
	let deceleration = GRAVITY * (SAND_ROLLING_RESISTANCE + SAND_PLOUGH_RESISTANCE * response.looseness);
	let tangential = state.velocity - normal * state.velocity.dot(normal);
	let speed = tangential.length();
	if speed > 1.0e-5 {
		let kept = (speed - deceleration * step).max(0.0) / speed;
		state.velocity -= tangential * (1.0 - kept);
	}
	let spin = state.angular_velocity.length();
	if spin > 1.0e-5 {
		let rim_radius = (0.75 * radius).max(0.02);
		state.angular_velocity *= (spin - deceleration * step / rim_radius).max(0.0) / spin;
	}
}

/// Surface points of the body below the sand (lowered inside its own dent) or inside other rocks.
fn gather_contacts(
	state: &BodyState,
	rock: &RockInstance,
	points: &[Vec3],
	rocks: &[RockInstance],
	instance: usize,
	field: &HeightField,
	dent: Option<Dent>,
) -> Vec<Contact> {
	let mut contacts: Vec<Contact> = Vec::new();
	let neighbours: Vec<usize> = (0..rocks.len())
		.filter(|&other| other != instance && rocks[other].center.distance(state.center) < rocks[other].radius + rock.radius)
		.collect();

	for local in points {
		let point = state.center + state.rotation * (*local * rock.scale);
		let ground_point = Vec2::new(point.x, point.z);
		let mut ground = field.height_at(ground_point);
		if let Some(dent) = dent {
			if ground_point.distance(dent.center) < dent.radius {
				ground -= dent.depth;
			}
		}
		if point.y < ground {
			contacts.push(Contact { point, normal: sand_normal(field, ground_point), depth: ground - point.y, on_sand: true });
		}

		for &other in &neighbours {
			let other_rock = &rocks[other];
			let archetype = &ARCHETYPES[other_rock.archetype];
			let other_local = other_rock.rotation.inverse() * (point - other_rock.center) / other_rock.scale;
			let distance = local_distance(archetype, other_local) * other_rock.scale;
			if distance < 0.0 {
				let normal = other_rock.rotation * local_normal(archetype, other_local);
				contacts.push(Contact { point, normal, depth: -distance, on_sand: false });
			}
		}
	}

	contacts.sort_by(|a, b| b.depth.total_cmp(&a.depth));
	contacts.truncate(CONTACTS_PER_STEP);
	contacts
}

/// Sequential impulse for one contact. Returns the approach speed it removed (m/s).
fn resolve_contact(state: &mut BodyState, contact: &Contact, mass: f32, inertia: f32, response: SandResponse) -> f32 {
	let arm = contact.point - state.center;
	let normal = contact.normal;
	let contact_velocity = state.velocity + state.angular_velocity.cross(arm);
	let normal_speed = contact_velocity.dot(normal);
	if normal_speed >= 0.0 {
		return 0.0;
	}

	let arm_cross_normal = arm.cross(normal);
	let normal_mass = 1.0 / mass + arm_cross_normal.length_squared() / inertia;
	let restitution = if -normal_speed > BOUNCE_THRESHOLD { response.restitution } else { 0.0 };
	let impulse = -(1.0 + restitution) * normal_speed / normal_mass;
	state.velocity += normal * impulse / mass;
	state.angular_velocity += arm_cross_normal * impulse / inertia;

	let contact_velocity = state.velocity + state.angular_velocity.cross(arm);
	let tangential = contact_velocity - normal * contact_velocity.dot(normal);
	let slip = tangential.length();
	if slip > 1.0e-5 {
		let tangent = tangential / slip;
		let arm_cross_tangent = arm.cross(tangent);
		let tangent_mass = 1.0 / mass + arm_cross_tangent.length_squared() / inertia;
		let friction = (slip / tangent_mass).min(response.friction * impulse);
		state.velocity -= tangent * friction / mass;
		state.angular_velocity -= arm_cross_tangent * friction / inertia;
	}
	-normal_speed
}
