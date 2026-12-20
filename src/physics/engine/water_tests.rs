//! Stones on flat sand that the swash floods: a fake GPU answers the probes two frames late with
//! a sheet of water of a given depth running along +x. Light stones are dragged off, heavy ones
//! stay, and a stone that fell asleep on the dry sand wakes when the water reaches it.

use glam::{DQuat, DVec3};

use super::{Engine, RigidDesc};
use crate::physics::hull::{directions, hull};
use crate::physics::probe_port::{ProbeAnswers, ProbeQuestions, MAP_SIZE, MAP_STRIDE, POINT_STRIDE, PROBE, QUERY_STRIDE, RAY_STRIDE};
use crate::physics::rigid::ROCK;

/// Water over flat sand at height 0: depth in metres, current along +x in m/s.
#[derive(Clone, Copy)]
struct Sheet {
	depth: f32,
	flow: f32,
}

const DRY: Sheet = Sheet { depth: 0.0, flow: 0.0 };

fn answer(questions: &ProbeQuestions, sheet: Sheet) -> ProbeAnswers {
	let wet = sheet.depth > 0.0;
	let level = if wet { sheet.depth } else { 0.0 };
	let moisture = if wet { 1.0 } else { 0.3 };
	let count = questions.point_count();
	let mut points = vec![0.0f32; count * POINT_STRIDE];
	for p in points.chunks_mut(POINT_STRIDE) {
		p[PROBE.level] = level;
		p[PROBE.depth] = sheet.depth;
		p[PROBE.flow_x] = sheet.flow;
		p[PROBE.moisture] = moisture;
		p[PROBE.solid_top] = -100.0;
		p[PROBE.solid_bottom] = 100.0;
	}
	let mut map = vec![0.0f32; MAP_SIZE * MAP_SIZE * MAP_STRIDE];
	for cell in map.chunks_mut(MAP_STRIDE) {
		cell[0] = level;
		cell[1] = sheet.depth;
		cell[3] = moisture;
		cell[4] = sheet.flow;
	}
	let rays = questions.ray_count();
	ProbeAnswers {
		time: questions.time,
		count,
		queries: questions.points[..count * QUERY_STRIDE].to_vec(),
		points,
		rays,
		ray_queries: questions.rays.clone(),
		ray_hits: vec![0.0; rays * RAY_STRIDE],
		map,
		map_first: 0,
		map_step: 1,
		map_size: MAP_SIZE,
	}
}

/// A flattish pebble of `mass` kg: an ellipsoid of axes 1 : 0.6 : 0.8, as a hull of 48 points.
fn pebble(engine: &mut Engine, mass: f64, at: DVec3) -> usize {
	let unit = 4.0 / 3.0 * std::f64::consts::PI * 0.5 * 0.3 * 0.4;
	let size = (mass / ROCK.density / unit).cbrt();
	let points: Vec<DVec3> = directions(48).into_iter().map(|d| d * DVec3::new(0.5, 0.3, 0.4)).collect();
	let shape = hull(&points, size).expect("an ellipsoid has a hull");
	let mass = shape.volume * ROCK.density;
	let position = at + DVec3::Y * (0.3 * size + 0.02);
	engine.add(RigidDesc { shape, position, rotation: DQuat::from_rotation_y(0.3), mass, fixed: false, surface: None, loosens: false })
}

struct Run {
	engine: Engine,
	in_flight: Vec<ProbeAnswers>,
}

impl Run {
	fn new() -> Self {
		Self { engine: Engine::new(160.0), in_flight: Vec::new() }
	}

	fn frames(&mut self, count: usize, sheet: Sheet) {
		for _ in 0..count {
			self.engine.update(1.0 / 60.0);
			let mut questions = ProbeQuestions::default();
			self.engine.ask(&mut questions);
			self.in_flight.push(answer(&questions, sheet));
			if self.in_flight.len() > 2 {
				let arrived = self.in_flight.remove(0);
				self.engine.receive(std::slice::from_ref(&arrived));
			}
		}
	}
}

/// Settles a pebble of `mass` kg on dry sand, then floods it with `sheet` for three seconds.
/// Returns whether it slept before the water came and how far it went along the current.
fn flood(mass: f64, sheet: Sheet) -> (bool, f64) {
	let mut run = Run::new();
	let id = pebble(&mut run.engine, mass, DVec3::new(2.0, 0.0, -1.0));
	run.frames(240, DRY);
	let asleep = run.engine.bodies[id].asleep;
	let start = run.engine.bodies[id].p;
	run.frames(180, sheet);
	let b = &run.engine.bodies[id];
	assert!(b.p.is_finite() && b.v.is_finite(), "{:?} {:?}", b.p, b.v);
	(asleep, b.p.x - start.x)
}

/// The tongue of a broken wave running up the beach.
const UPRUSH: Sheet = Sheet { depth: 0.12, flow: 2.2 };

#[test]
fn uprush_drags_a_light_stone_off() {
	let (asleep, moved) = flood(2.0, UPRUSH);
	assert!(asleep, "the pebble never fell asleep on the dry sand");
	assert!(moved > 0.3, "a 2 kg stone moved only {moved} m in 2.2 m/s uprush");
}

#[test]
fn uprush_takes_a_small_pebble_along() {
	let (_, moved) = flood(0.3, UPRUSH);
	assert!(moved > 0.3, "a 0.3 kg pebble moved only {moved} m in 2.2 m/s uprush");
}

/// Below the threshold of motion (Shields: a 2 kg cobble needs about 2 m/s) the stone stays.
#[test]
fn gentle_uprush_leaves_a_cobble() {
	let (_, moved) = flood(2.0, Sheet { depth: 0.12, flow: 1.5 });
	assert!(moved.abs() < 0.05, "a 2 kg stone moved {moved} m in 1.5 m/s uprush");
}

#[test]
fn uprush_leaves_a_boulder_where_it_is() {
	let (_, moved) = flood(200.0, UPRUSH);
	assert!(moved.abs() < 0.05, "a 200 kg stone moved {moved} m in 2.2 m/s uprush");
}

#[test]
fn backwash_drags_a_light_stone_seawards() {
	let (_, moved) = flood(2.0, Sheet { depth: 0.08, flow: -1.8 });
	assert!(moved < -0.3, "a 2 kg stone moved only {moved} m in 1.8 m/s backwash");
}

#[test]
fn still_water_does_not_move_a_stone() {
	let (_, moved) = flood(2.0, Sheet { depth: 0.2, flow: 0.0 });
	assert!(moved.abs() < 0.02, "a 2 kg stone moved {moved} m in still water");
}

