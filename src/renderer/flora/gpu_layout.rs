//! GPU layout of the vegetation buffers (bindings 180-185, 188). Mirrors
//! shaders/flora/flora_common.glsl, flora_frame.glsl, flora_bend.glsl and flora_ground.glsl.

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};

use crate::world::flora::library::FloraModel;
use crate::world::flora::species::PlantKind;
use crate::world::flora::PlantInstance;

/// Plants and tussocks one planting may hold.
pub const MAX_INSTANCES: usize = 16384;
pub const MAX_MODELS: usize = 16;
/// Mesh levels of detail per model; also the draw slots per model and pass.
pub const LEVELS: usize = 3;
/// Draw slots per model: three view levels, three shadow levels.
pub const SLOTS_PER_MODEL: usize = 2 * LEVELS;
/// Cells per side of the bend window (a power of two) and their size in metres.
pub const BEND_CELLS: u32 = 128;
pub const BEND_CELL_SIZE: f32 = 0.25;
/// Two uvec4 per cell: the lean in the wind and the lean in the water (flora_bend.glsl).
pub const BEND_CELL_BYTES: u64 = 32;
/// `FloraGround` per instance: pivot, topple, motion (flora_ground.glsl).
pub const GROUND_STATE_BYTES: u64 = 48;

/// `FloraInstance`: foot and scale, rotation, model and seed.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuInstance {
	pub position_scale: [f32; 4],
	pub rotation: [f32; 4],
	pub info: [u32; 4],
}

/// `FloraModel`: bounds, crown, shape, the first draw slots and the height levels switch by.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuModel {
	pub bounds: [f32; 4],
	pub crown: [f32; 4],
	pub shape: [f32; 4],
	pub info: [u32; 4],
}

/// `VkDrawIndexedIndirectCommand`, also `FloraDraw` in flora_frame.glsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct DrawCommand {
	pub index_count: u32,
	pub instance_count: u32,
	pub first_index: u32,
	pub vertex_offset: i32,
	pub first_instance: u32,
}

pub const DRAW_STRIDE: u32 = std::mem::size_of::<DrawCommand>() as u32;

/// The fixed part of binding 184 (flora_frame.glsl), followed by the draw commands.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FrameHeader {
	pub shadow_view_proj: [f32; 16],
	pub shadow_params: [f32; 4],
	pub frustum: [[f32; 4]; 6],
	pub view: [f32; 4],
	pub lod: [f32; 4],
	pub wind: [f32; 4],
	pub clock: [f32; 4],
	pub bend: [f32; 4],
	pub player: [f32; 4],
	pub player_velocity: [f32; 4],
	pub counts: [f32; 4],
	pub grass: [f32; 4],
	/// Projection of the finished rock layer (rock_shadow.rs), and its layer in `rock_shadow.x`.
	pub rock_shadow_view_proj: [f32; 16],
	pub rock_shadow: [f32; 4],
}

pub const HEADER_SIZE: u64 = std::mem::size_of::<FrameHeader>() as u64;
const _: () = assert!(HEADER_SIZE == 400);

pub fn kind_code(kind: PlantKind) -> u32 {
	match kind {
		PlantKind::Palm => 0,
		PlantKind::YoungPalm => 1,
		PlantKind::Shrub => 2,
		PlantKind::Grass => 3,
	}
}

pub fn gpu_instance(plant: &PlantInstance) -> GpuInstance {
	let rotation: Quat = plant.rotation.normalize();
	GpuInstance {
		position_scale: [plant.position.x, plant.position.y, plant.position.z, plant.scale],
		rotation: rotation.to_array(),
		info: [plant.model, plant.seed.to_bits(), 0, 0],
	}
}

/// `models` is the number of models: shadow slots follow the view slots of every model.
pub fn gpu_model(index: usize, model: &FloraModel, models: usize) -> GpuModel {
	let kind = model.spec.kind;
	let trunk = model.trunk.as_ref().map_or(0.0, |axis| axis.length());
	// Fronds swing by about half their length; small plants are stiff (swash plant.wgsl scales the
	// sway by size): a young palm or a shrub barely sways, its leaves still flutter. A young palm is
	// stiffest: its stem is a short bundle of leaf bases held fast in the sand.
	let (swing, stiffness) = match kind {
		PlantKind::Palm => (2.4, 1.0),
		PlantKind::YoungPalm => (0.45, 5.0),
		PlantKind::Shrub => (0.25, 3.0),
		PlantKind::Grass => (0.0, 1.0),
	};
	// Palms switch levels as if they were half as tall: their leaflets need the full mesh nearer.
	let level_height = if kind == PlantKind::Palm { model.height * 0.5 } else { model.height };
	let point = |value: Vec3, w: f32| [value.x, value.y, value.z, w];
	GpuModel {
		bounds: point(model.centre, model.radius),
		crown: point(model.crown_centre, model.crown_radius),
		shape: [model.height, swing, trunk, stiffness],
		info: [kind_code(kind), (index * LEVELS) as u32, (models * LEVELS + index * LEVELS) as u32, level_height.to_bits()],
	}
}
