// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/physics/Ground.ts (ProbePort, ProbeAnswers, layouts), src/sim/Probes.ts (sizes)

//! The link between the solver and the GPU probes: the questions of one frame and the answers
//! that come back two or three frames later. The GPU side is `physics::probe_gpu` with the
//! shaders in `shaders/physics/`; the layouts here mirror `shaders/physics/probes_common.glsl`.

use glam::DVec3;

/// Order of the numbers in one point answer.
pub struct ProbeLayout {
	pub level: usize,
	pub depth: usize,
	pub flow_x: usize,
	pub flow_z: usize,
	pub sand: usize,
	pub slope_x: usize,
	pub slope_z: usize,
	pub moisture: usize,
	pub foam: usize,
	pub breaking: usize,
	pub level_slope_x: usize,
	pub level_slope_z: usize,
	pub rise: usize,
	pub looseness: usize,
	pub solid_top: usize,
	pub solid_bottom: usize,
}

pub const PROBE: ProbeLayout = ProbeLayout {
	level: 0,
	depth: 1,
	flow_x: 2,
	flow_z: 3,
	sand: 4,
	slope_x: 5,
	slope_z: 6,
	moisture: 7,
	foam: 8,
	breaking: 9,
	level_slope_x: 10,
	level_slope_z: 11,
	rise: 12,
	looseness: 13,
	solid_top: 14,
	solid_bottom: 15,
};

/// Floats per point answer, per ray answer and per cell of the overview map.
pub const POINT_STRIDE: usize = 16;
pub const RAY_STRIDE: usize = 16;
pub const MAP_STRIDE: usize = 8;
/// Floats per point query: x, z, gradient reach, tag.
pub const QUERY_STRIDE: usize = 4;
/// Floats per ray query: origin, longest distance, direction, tag.
pub const RAY_QUERY_STRIDE: usize = 8;

pub const MAX_POINTS: usize = 1024;
pub const MAX_RAYS: usize = 4;
/// Cells of the overview map along one side (half a metre on the 160 m domain), and how many
/// frames a full refresh takes.
pub const MAP_SIZE: usize = 320;
pub const MAP_STEP: usize = 32;
/// Edge length of the cells in which solids are resolved, metres (the probes trace the rock
/// field exactly; this only sets the margin of the ring around a body).
pub const SOLID_CELL: f64 = 0.04;

/// Questions collected during one frame: rays first, then points.
#[derive(Clone, Default)]
pub struct ProbeQuestions {
	/// The engine time the answers will describe.
	pub time: f64,
	pub points: Vec<f32>,
	pub rays: Vec<f32>,
}

impl ProbeQuestions {
	/// Points that still fit into this frame.
	pub fn room(&self) -> usize {
		MAX_POINTS - self.point_count()
	}

	pub fn point_count(&self) -> usize {
		self.points.len() / QUERY_STRIDE
	}

	pub fn ray_count(&self) -> usize {
		self.rays.len() / RAY_QUERY_STRIDE
	}

	/// Asks for the ground at a point. `reach` is the distance over which gradients are measured.
	pub fn point(&mut self, x: f64, z: f64, reach: f64, tag: i32) -> bool {
		if self.point_count() >= MAX_POINTS {
			return false;
		}
		self.points.extend_from_slice(&[x as f32, z as f32, reach as f32, tag as f32]);
		true
	}

	/// `direction` must have unit length.
	pub fn ray(&mut self, origin: DVec3, direction: DVec3, max_distance: f64, tag: i32) -> bool {
		if self.ray_count() >= MAX_RAYS {
			return false;
		}
		self.rays.extend_from_slice(&[
			origin.x as f32,
			origin.y as f32,
			origin.z as f32,
			max_distance as f32,
			direction.x as f32,
			direction.y as f32,
			direction.z as f32,
			tag as f32,
		]);
		true
	}
}

/// One frame of answers.
#[derive(Clone, Default)]
pub struct ProbeAnswers {
	/// The time that was stamped on the questions: the state they describe.
	pub time: f64,
	pub count: usize,
	/// x, z, gradient reach, tag for every point.
	pub queries: Vec<f32>,
	/// POINT_STRIDE floats per point, see PROBE.
	pub points: Vec<f32>,
	pub rays: usize,
	pub ray_queries: Vec<f32>,
	/// Per ray: hit (1 sand, 2 water, 0 none), distance, x, y, z, normal xyz, water depth there, ...
	pub ray_hits: Vec<f32>,
	/// Rows first, first + step, ... of the overview map.
	pub map: Vec<f32>,
	pub map_first: usize,
	pub map_step: usize,
	pub map_size: usize,
}
