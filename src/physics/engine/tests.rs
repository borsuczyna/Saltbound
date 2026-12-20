//! A stone dropped on flat dry sand, with a fake GPU that answers the probes two frames late.

use glam::{DQuat, DVec3};

use super::{Engine, RigidDesc};
use crate::physics::hull::hull;
use crate::physics::probe_port::{ProbeAnswers, ProbeQuestions, MAP_SIZE, MAP_STRIDE, POINT_STRIDE, PROBE, QUERY_STRIDE, RAY_STRIDE};

/// Flat dry sand at height 0, the sea far below, no rock anywhere.
fn answer(questions: &ProbeQuestions) -> ProbeAnswers {
	let count = questions.point_count();
	let mut points = vec![0.0f32; count * POINT_STRIDE];
	for k in 0..count {
		let p = &mut points[k * POINT_STRIDE..(k + 1) * POINT_STRIDE];
		p[PROBE.level] = -5.0;
		p[PROBE.moisture] = 0.3;
		p[PROBE.solid_top] = -100.0;
		p[PROBE.solid_bottom] = 100.0;
	}
	let mut map = vec![0.0f32; MAP_SIZE * MAP_SIZE * MAP_STRIDE];
	for cell in map.chunks_mut(MAP_STRIDE) {
		cell[0] = -5.0;
		cell[3] = 0.3;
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

#[test]
fn a_dropped_stone_comes_to_rest_on_the_sand() {
	let corners: Vec<DVec3> = (0..8).map(|i| DVec3::new((i & 1) as f64, ((i >> 1) & 1) as f64, ((i >> 2) & 1) as f64) - 0.5).collect();
	let shape = hull(&corners, 0.2).expect("a cube has a hull");
	let mass = shape.volume * 2650.0;
	let mut engine = Engine::new(160.0);
	let rotation = DQuat::from_rotation_y(0.4) * DQuat::from_rotation_x(0.3);
	let id = engine.add(RigidDesc { shape, position: DVec3::new(3.0, 0.6, -2.0), rotation, mass, fixed: false, surface: None, loosens: false });

	let mut in_flight: Vec<ProbeAnswers> = Vec::new();
	let mut lowest_seen = f64::INFINITY;
	for _ in 0..360 {
		engine.update(1.0 / 60.0);
		let b = &engine.bodies[id];
		lowest_seen = lowest_seen.min(b.p.y + b.lowest());
		let mut questions = ProbeQuestions::default();
		engine.ask(&mut questions);
		in_flight.push(answer(&questions));
		if in_flight.len() > 2 {
			let arrived = in_flight.remove(0);
			engine.receive(std::slice::from_ref(&arrived));
		}
	}
	let b = &engine.bodies[id];
	let bottom = b.p.y + b.lowest();
	assert!(b.p.is_finite() && b.v.is_finite(), "{:?} {:?}", b.p, b.v);
	assert!(bottom > -0.06 && bottom < 0.02, "bottom {bottom}");
	assert!(lowest_seen > -0.1, "sank to {lowest_seen}");
	assert!(b.v.length() < 0.05, "still moving {:?}", b.v);
	assert!((b.p.x - 3.0).abs() < 0.5 && (b.p.z + 2.0).abs() < 0.5, "wandered to {:?}", b.p);
}
