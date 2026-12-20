// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/SandNext.ts
//
//! The main sand grid over the whole domain (`shaders/sim/sand_grid/`): the beach as running water,
//! the ground water, gravity, tools and bodies shape it. Work is done in tiles of 16 x 16 cells that
//! sleep while nothing changes; awake tiles are listed on the GPU and walked by an indirect
//! dispatch. The fine relief (`src/sim/sand_relief/`) refines this grid around the visitor; sand it
//! cuts reaches this grid as sand in transit.

pub mod body_regions;
mod movers;
pub mod origin;
pub mod roots;
pub mod tools;

use ash::vk;

use body_regions::{BodyChanges, BodyRegions};
use tools::SandTools;

use super::dispatch::{push_full, Dispatcher};
use super::images::{pair, GridSizes, BODY_CELLS, GROUND_CELLS};
use super::params::{bits, SimParams};
use super::sand_relief::ReliefBodies;
use crate::config::SimSettings;
use crate::vulkan::descriptors::GlobalDescriptors;
use crate::vulkan::pipeline::create_compute_pipeline;
use crate::vulkan::{Buffer, VulkanContext};
use crate::world::rocks::RockInstance;

/// Cells per side of a tile (SAND_TILE in sand_tiles.glsl).
pub const TILE: u32 = 16;
/// Most tiles: a 2048 grid (SAND_MAX_TILES).
const MAX_TILES: u64 = 16384;
/// Bytes of the tile buffer (binding 159): indirect arguments, what each tool meets, then the
/// flags, needs, list and hand-over flags of every tile.
pub const TILE_BUFFER_BYTES: u64 = 16 + 16 * 16 + 4 * MAX_TILES * 4;
/// Pairs every frame of the sand swaps once: the ground water, the height and the state.
pub const FRAME_SWAPS: u32 = pair::GROUND | pair::SAND | pair::SAND_STATE;
/// Longest step of the sand (s): after a hitch the sand does not jump.
const MAX_DT: f32 = 0.05;

struct Pipelines {
	init: vk::Pipeline,
	ground_fill: vk::Pipeline,
	body_map: vk::Pipeline,
	soak: vk::Pipeline,
	touch: vk::Pipeline,
	scan: vk::Pipeline,
	list: vk::Pipeline,
	evolve: vk::Pipeline,
	seep: vk::Pipeline,
}

impl Pipelines {
	fn all(&self) -> [vk::Pipeline; 9] {
		[
			self.init,
			self.ground_fill,
			self.body_map,
			self.soak,
			self.touch,
			self.scan,
			self.list,
			self.evolve,
			self.seep,
		]
	}
}

pub struct SandGrid {
	pipelines: Pipelines,
	/// Queue of tools, prints and heaps; fill it before `plan`.
	pub tools: SandTools,
	movers: movers::Movers,
	/// Where the body maps are drawn anew in this step.
	regions: BodyRegions,
	sizes: GridSizes,
	domain: f32,
	frame: u32,
	/// The state and the ground water must be built from the uploaded heights first.
	fresh: bool,
	/// Every tile works in the next step (after a reset).
	wake_all: bool,
	/// Bodies take the place of the sand without a rim in the next step (they were placed).
	settle: bool,
}

impl SandGrid {
	pub fn new(context: &VulkanContext, descriptors: &GlobalDescriptors, sizes: GridSizes, domain: f32) -> Self {
		debug_assert!(sizes.sand % TILE == 0 && sizes.sand <= 2048);
		let make = |name: &str| create_compute_pipeline(context, descriptors.pipeline_layout, name);
		let pipelines = Pipelines {
			init: make("sand_init.comp"),
			ground_fill: make("sand_ground_fill.comp"),
			body_map: make("sand_body_map.comp"),
			soak: make("sand_ground_soak.comp"),
			touch: make("sand_touch.comp"),
			scan: make("sand_scan.comp"),
			list: make("sand_list.comp"),
			evolve: make("sand_evolve.comp"),
			seep: make("sand_ground_seep.comp"),
		};
		Self {
			pipelines,
			tools: SandTools::default(),
			movers: movers::Movers::default(),
			regions: BodyRegions::default(),
			sizes,
			domain,
			frame: 0,
			fresh: true,
			wake_all: true,
			settle: true,
		}
	}

	/// Back to the untouched beach (the heights and the origin are uploaded anew by SimResources).
	pub fn reset(&mut self) {
		self.tools.clear();
		self.movers.clear();
		self.regions.reset();
		self.fresh = true;
		self.wake_all = true;
		self.settle = true;
	}

	/// Takes in new poses of rocks: the ones that move become movers the sand settles around.
	pub fn observe_rocks(&mut self, instances: &[RockInstance]) {
		self.movers.observe(instances);
		self.regions.observe(instances);
	}

	/// What the body maps draw anew in this step (after `plan`).
	pub fn body_changes(&self) -> &BodyChanges {
		self.regions.changes()
	}

	/// Writes the sand's parameters, tool operations and movers for this frame. The fine body map
	/// covers `mapped` metres around `centre`; `rocks`: the rocks are on in this frame (`G.rock.w`).
	#[allow(clippy::too_many_arguments)]
	pub fn plan(
		&mut self,
		frame_dt: f32,
		settings: &SimSettings,
		sea_level: f32,
		centre: glam::Vec2,
		mapped: f32,
		rocks: bool,
		params: &mut SimParams,
	) -> ReliefBodies {
		let dt = frame_dt.clamp(0.0, MAX_DT);
		let cells = self.sizes.sand as f32;
		let dx = self.domain / cells;
		self.tools.flush(params);
		let (movers, bodies) = self.movers.plan(dt, centre, mapped, self.settle, params);
		self.regions.plan(&params.sweeps, rocks);
		let flag = |on: bool| if on { 1.0 } else { 0.0 };
		let sand = &mut params.sand;
		sand.a = [self.domain, cells, dx, dt];
		sand.b = [sea_level, settings.sand_film_time, settings.sand_transport, settings.sand_levelling];
		// The pace of sliding follows the step: swash tunes it at 60 steps per second.
		sand.c = [settings.sand_scour, settings.sand_recovery.max(1.0), (dt * 60.0).min(1.2), (12.0 * dx).min(0.28)];
		sand.d = [(26.0 * dx).min(0.9), (self.frame % 1024) as f32, flag(self.wake_all), flag(self.settle)];
		sand.e = [1.0, movers as f32, self.tools.count as f32, 0.0];
		bodies
	}

	/// Bodies take the place of the sand without a rim in the next step (after a reset).
	pub fn settling(&self) -> bool {
		self.settle
	}

	/// Records one step of the sand after the water has moved. `parity`: the simulation core's mask,
	/// updated for the pairs this step swaps.
	pub fn record(
		&mut self,
		dispatcher: &Dispatcher,
		variant: usize,
		parity: &mut u32,
		tiles: &Buffer,
		mark: &mut dyn FnMut(&'static str),
	) {
		let pipelines = &self.pipelines;
		let constants = |parity: u32| push_full([0.0; 4], [0.0; 4], [0.0; 4], [0.0, 0.0, 0.0, bits(parity)]);
		let square = |side: u32| [side.div_ceil(8), side.div_ceil(8), 1];
		let tile_count = self.sizes.sand / TILE;

		if self.fresh {
			// Tiles that never wake must look the same in both halves of every pair.
			dispatcher.compute_default(pipelines.init, variant, &constants(*parity), square(self.sizes.sand));
			dispatcher.compute_default(pipelines.ground_fill, variant, &constants(*parity), square(GROUND_CELLS));
			self.fresh = false;
		}

		self.record_body_map(dispatcher, variant, *parity);
		self.regions.recorded();
		mark("sand/bodies");

		dispatcher.compute_default(pipelines.soak, variant, &constants(*parity), square(GROUND_CELLS));
		*parity ^= pair::GROUND;
		mark("sand/ground");

		// The list of awake tiles starts empty: no groups in x, one in y and z.
		reset_arguments(dispatcher, tiles);
		if self.tools.count > 0 {
			dispatcher.compute_default(pipelines.touch, variant, &constants(*parity), [1, 1, 1]);
		}
		dispatcher.compute_default(pipelines.scan, variant, &constants(*parity), square(tile_count));
		dispatcher.compute_default(pipelines.list, variant, &constants(*parity), square(tile_count));
		dispatcher.compute_indirect(pipelines.evolve, variant, &constants(*parity), tiles.buffer, 0);
		*parity ^= pair::SAND | pair::SAND_STATE;
		mark("sand/evolve");

		let seepage = self.sizes.water / 2;
		dispatcher.compute_default(pipelines.seep, variant, &constants(*parity), square(seepage));
		mark("sand/seep");

		self.frame = self.frame.wrapping_add(1);
		self.wake_all = false;
		self.settle = false;
	}

	/// Draws the body map where it changed (body_regions.rs): the whole map after a reset.
	fn record_body_map(&self, dispatcher: &Dispatcher, variant: usize, parity: u32) {
		let side = self.sizes.sand.min(BODY_CELLS) as i32;
		let changes = self.regions.changes();
		let rects = if changes.full {
			vec![[0, 0, side, side]]
		} else {
			let texel = self.domain / side as f32;
			body_regions::texel_rects(&changes.areas, texel, -0.5 * self.domain, [0, 0], side)
		};
		body_regions::dispatch_rects(dispatcher, self.pipelines.body_map, variant, &rects, [0.0, 0.0, 0.0, bits(parity)]);
	}

	pub fn destroy(&self, context: &VulkanContext) {
		for pipeline in self.pipelines.all() {
			unsafe { context.device.destroy_pipeline(pipeline, None) };
		}
	}
}

/// Writes (0, 1, 1, 0) into the indirect arguments of sand_evolve, between barriers.
fn reset_arguments(dispatcher: &Dispatcher, tiles: &Buffer) {
	let context = dispatcher.context;
	let start: [u32; 4] = [0, 1, 1, 0];
	crate::vulkan::commands::memory_barrier(context, dispatcher.command_buffer);
	unsafe {
		context.device.cmd_update_buffer(dispatcher.command_buffer, tiles.buffer, 0, bytemuck::cast_slice(&start));
	}
	crate::vulkan::commands::memory_barrier(context, dispatcher.command_buffer);
}
