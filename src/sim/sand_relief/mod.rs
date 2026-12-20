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
use window::{ReliefWindow, MAX_JOBS, PAGES, SIDE};

use super::dispatch::{push_full, Dispatcher};
use super::params::{bits, SimParams};
use super::sand_grid::body_regions::{self, BodyChanges, TexelRect};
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
	/// First world texel (x, z) of the square the fine body map holds; None: it holds nothing yet.
	body_first: Option<[i32; 2]>,
	/// Rectangles of the fine body map to draw in this step (world texels).
	body_rects: Vec<TexelRect>,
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
			body_first: None,
			body_rects: Vec::new(),
		}
	}

	/// The GPU state was cleared (`ReliefResources::initialise`): the window may jump.
	pub fn reset(&mut self) {
		self.window.reset();
		self.fresher = true;
		self.body_first = None;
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

	/// Writes the parameters of the relief and of the transit of the main grid, and works out what
	/// of the fine body map to draw (`changes`: where the bodies changed, see body_regions.rs).
	pub fn plan(&mut self, dt: f32, settle: bool, bodies: ReliefBodies, changes: &BodyChanges, params: &mut SimParams) {
		self.bodies = bodies;
		self.plan_body_map(changes);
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

	/// The fine body map covers the middle half of the window and wraps around like the relief: it
	/// draws the strips the window moved over and the rectangles where the bodies changed.
	fn plan_body_map(&mut self, changes: &BodyChanges) {
		let window = &self.window;
		let size = (window.texels / 2) as i32;
		let origin = window.origin();
		let first = [(origin[0] + window.tiles / 2) * SIDE - size / 2, (origin[1] + window.tiles / 2) * SIDE - size / 2];
		// Rectangles still here were planned for a step that was not recorded: start over.
		let dropped = !self.body_rects.is_empty();
		self.body_rects.clear();
		let whole = [first[0], first[1], size, size];
		match self.body_first {
			Some(old) if !changes.full && !dropped && (first[0] - old[0]).abs() < size && (first[1] - old[1]).abs() < size => {
				self.body_rects.extend(entering(old, first, size));
				self.body_rects.extend(body_regions::texel_rects(&changes.areas, window.texel, 0.0, first, size));
			}
			_ => self.body_rects.push(whole),
		}
		self.body_first = Some(first);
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
	/// `parity`: the simulation core's mask after this step of the sand. `mark` names the stages for
	/// the GPU profiler (sand/fine_relief/...).
	pub fn record(
		&mut self,
		dispatcher: &Dispatcher,
		variant: usize,
		parity: u32,
		resources: &ReliefResources,
		mark: &mut dyn FnMut(&'static str),
	) {
		let pipelines = &self.pipelines;
		let constants = push_full([0.0; 4], [0.0; 4], [0.0; 4], [0.0, 0.0, 0.0, bits(parity)]);
		let tiles = &resources.tiles;

		body_regions::dispatch_rects(dispatcher, pipelines.body_fine, variant, &self.body_rects, [0.0, 0.0, 0.0, bits(parity)]);
		self.body_rects.clear();
		mark("sand/fine_relief/body_map");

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
		mark("sand/fine_relief/window");
		if self.bodies.boulders > 0 {
			dispatcher.compute_default(pipelines.announce, variant, &constants, [(self.bodies.boulders as u32).div_ceil(64), 1, 1]);
		}
		let side = (self.window.tiles as u32).div_ceil(8);
		dispatcher.compute_default(pipelines.pick, variant, &constants, [side, side, 1]);
		mark("sand/fine_relief/pick");
		dispatcher.compute_indirect(pipelines.refine, variant, &constants, tiles.buffer, ARGS_OFFSET);
		mark("sand/fine_relief/refine");
		dispatcher.compute_indirect(pipelines.store, variant, &constants, tiles.buffer, ARGS_OFFSET);
		mark("sand/fine_relief/store");

		self.frame = self.frame.wrapping_add(1);
		self.fresher = false;
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in self.pipelines.all() {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}

/// The strips of a square of `size` texels that come into it when its first texel moves from `old`
/// to `new` (both closer than `size`): a strip across x, a strip across z.
fn entering(old: [i32; 2], new: [i32; 2], size: i32) -> Vec<TexelRect> {
	let mut strips = Vec::new();
	let dx = new[0] - old[0];
	let dz = new[1] - old[1];
	if dx != 0 {
		let x = if dx > 0 { old[0] + size } else { new[0] };
		strips.push([x, new[1], dx.abs(), size]);
	}
	if dz != 0 {
		let z = if dz > 0 { old[1] + size } else { new[1] };
		strips.push([new[0], z, size, dz.abs()]);
	}
	strips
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
