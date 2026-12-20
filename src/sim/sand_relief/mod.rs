// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/DetailField.ts
//
//! Fine sand relief around the visitor (`shaders/sim/sand_relief/`): a height offset of about
//! 6.5 mm per texel over the spline surface of the main grid, in a window that follows the visitor
//! and wraps around at its edges. Tiles of 32 x 32 texels are worked on only when something happens
//! in them: a tool, a body, sand the main grid handed over, running water, a trail behind a stone.
//! Tiles that leave the window are kept in a bank on the GPU and come back unchanged, apart from
//! what the waves did to them meanwhile. Bodies near the visitor cut their exact print (fine body
//! map, `sand_body_fine.comp`); the sand they cut goes to the main grid as sand in transit.
//!
//! Every step, after the main grid and the particles: fine body map, save / restore / store of the
//! tiles the window moved over, announce (trails), pick, refine and store (indirect).

pub mod resources;
pub mod window;

use ash::vk;
use glam::Vec2;

use resources::{transit_side, ReliefResources, ARGS_OFFSET, BANK, TRANSIT_SOIL_HALVES};
use window::{ReliefWindow, MAX_JOBS, PAGES};

use super::dispatch::{push_full, Dispatcher};
use super::params::{bits, SimParams};
use crate::vulkan::commands::memory_barrier;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};

/// Texels per side of the relief for a main grid of `cells` per side: 26.7 m on the finer grids,
/// 13.3 m on the coarsest.
pub fn texels_for(cells: u32) -> u32 {
	if cells >= 1536 {
		4096
	} else {
		2048
	}
}

/// What the bodies near the visitor mean for the relief in this step (`sand_grid::movers`).
#[derive(Clone, Copy, Default)]
pub struct ReliefBodies {
	/// Some body lies in the fine body map.
	pub near: bool,
	/// Small bodies lying still near the visitor (uSimParams.boulders).
	pub boulders: usize,
}

struct Pipelines {
	body_fine: vk::Pipeline,
	save: vk::Pipeline,
	restore: vk::Pipeline,
	store: vk::Pipeline,
	announce: vk::Pipeline,
	pick: vk::Pipeline,
	refine: vk::Pipeline,
}

impl Pipelines {
	fn all(&self) -> [vk::Pipeline; 7] {
		[self.body_fine, self.save, self.restore, self.store, self.announce, self.pick, self.refine]
	}
}

pub struct SandRelief {
	pipelines: Pipelines,
	pub window: ReliefWindow,
	cells: u32,
	domain: f32,
	frame: u32,
	/// After a reset every tile is as good as new.
	fresher: bool,
	bodies: ReliefBodies,
	/// The fine body map held a body last step: it has to be cleared.
	had_bodies: bool,
}

impl SandRelief {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors, cells: u32, domain: f32) -> Self {
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		Self {
			pipelines: Pipelines {
				body_fine: make("sand_body_fine.comp"),
				save: make("relief_save.comp"),
				restore: make("relief_restore.comp"),
				store: make("relief_store.comp"),
				announce: make("relief_announce.comp"),
				pick: make("relief_pick.comp"),
				refine: make("relief_refine.comp"),
			},
			window: ReliefWindow::new(texels_for(cells), domain),
			cells,
			domain,
			frame: 0,
			fresher: true,
			bodies: ReliefBodies::default(),
			had_bodies: true,
		}
	}

	/// The GPU state was cleared (`ReliefResources::initialise`): the window may jump.
	pub fn reset(&mut self) {
		self.window.reset();
		self.fresher = true;
		self.had_bodies = true;
	}

	/// Where the relief is wanted, usually below the visitor.
	pub fn follow(&mut self, at: Vec2) {
		self.window.follow(at);
	}

	/// Moves the window for this step. Call before anything reads the window.
	pub fn scroll(&mut self) {
		self.window.scroll();
	}

	/// Half of the transit grid the main grid reads in this step.
	fn transit_in(&self) -> u32 {
		self.frame & 1
	}

	/// Writes the parameters of the relief and of the transit of the main grid.
	pub fn plan(&mut self, dt: f32, settle: bool, bodies: ReliefBodies, params: &mut SimParams) {
		self.bodies = bodies;
		let window = &self.window;
		let centre = window.centre();
		let origin = window.origin();
		let flag = |on: bool| if on { 1.0 } else { 0.0 };
		let side = transit_side(self.cells) as f32;
		let relief = &mut params.relief;
		relief.a = [self.domain, window.texel, self.domain / self.cells as f32, dt];
		relief.b = [(dt * 60.0).min(1.2), centre.x, centre.y, window.mapped];
		relief.c = [origin[0] as f32, origin[1] as f32, window.tiles as f32, PAGES as f32];
		relief.d = [MAX_JOBS as f32, BANK as f32, (self.frame % 4096) as f32, flag(bodies.near)];
		relief.e = [bodies.boulders as f32, flag(settle || self.fresher), (self.cells / 16) as f32, side];
		params.sand.f = [centre.x, centre.y, 0.5 * window.mapped - 0.3, side];
		params.sand.g = [self.transit_in() as f32, 1.0, 0.0, 0.0];
	}

	/// Empties the half of the transit grid the main grid writes in this step, and the soil in it.
	/// Record before it.
	pub fn record_transit_clear(&self, dispatcher: &Dispatcher, resources: &ReliefResources) {
		let context = dispatcher.context;
		let half = resources.transit_half;
		let out = (1 - self.transit_in()) as u64;
		memory_barrier(context, dispatcher.command_buffer);
		for place in [out, out + TRANSIT_SOIL_HALVES] {
			unsafe {
				context.device.cmd_fill_buffer(dispatcher.command_buffer, resources.transit.buffer, place * half, half, 0);
			}
		}
		memory_barrier(context, dispatcher.command_buffer);
	}

	/// Records one step of the relief: after the main grid, the particles and the held sand.
	/// `parity`: the simulation core's mask after this step of the sand.
	pub fn record(&mut self, dispatcher: &Dispatcher, variant: usize, parity: u32, resources: &ReliefResources) {
		let pipelines = &self.pipelines;
		let constants = push_full([0.0; 4], [0.0; 4], [0.0; 4], [0.0, 0.0, 0.0, bits(parity)]);
		let tiles = &resources.tiles;

		if self.bodies.near || self.had_bodies {
			let side = (self.window.texels / 2).div_ceil(8);
			dispatcher.compute_default(pipelines.body_fine, variant, &constants, [side, side, 1]);
			self.had_bodies = self.bodies.near;
		}

		let moves = self.window.moves();
		if !moves.is_empty() {
			update(dispatcher, tiles, 0, bytemuck::cast_slice(moves));
		}
		update(dispatcher, tiles, ARGS_OFFSET, bytemuck::cast_slice(&[0u32, 1, 1, 0]));
		if !moves.is_empty() {
			let groups = [moves.len() as u32, 1, 1];
			dispatcher.compute_default(pipelines.save, variant, &constants, groups);
			dispatcher.compute_default(pipelines.restore, variant, &constants, groups);
			dispatcher.compute_default(pipelines.store, variant, &constants, groups);
			self.window.moved();
		}
		if self.bodies.boulders > 0 {
			dispatcher.compute_default(pipelines.announce, variant, &constants, [(self.bodies.boulders as u32).div_ceil(64), 1, 1]);
		}
		let side = (self.window.tiles as u32).div_ceil(8);
		dispatcher.compute_default(pipelines.pick, variant, &constants, [side, side, 1]);
		dispatcher.compute_indirect(pipelines.refine, variant, &constants, tiles.buffer, ARGS_OFFSET);
		dispatcher.compute_indirect(pipelines.store, variant, &constants, tiles.buffer, ARGS_OFFSET);

		self.frame = self.frame.wrapping_add(1);
		self.fresher = false;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in self.pipelines.all() {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}

/// Writes `data` into `buffer` at `offset`, between barriers.
fn update(dispatcher: &Dispatcher, buffer: &Buffer, offset: u64, data: &[u8]) {
	let context = dispatcher.context;
	memory_barrier(context, dispatcher.command_buffer);
	unsafe {
		context.device.cmd_update_buffer(dispatcher.command_buffer, buffer.buffer, offset, data);
	}
	memory_barrier(context, dispatcher.command_buffer);
}
