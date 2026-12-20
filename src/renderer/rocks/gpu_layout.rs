//! Byte layout of the rock field storage buffer (binding 120), mirroring the std430 structs
//! `RockArchetype` and `RockInstance` in shaders/common/rock_field.glsl.

use bytemuck::{Pod, Zeroable};

use crate::world::rocks::archetypes::{RockArchetype, ARCHETYPES};
use crate::world::rocks::RockInstance;

pub const MAX_ARCHETYPES: usize = 8;
pub const MAX_INSTANCES: usize = 64;
const HEADER_SIZE: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuRockArchetype {
	lobe_centers: [[f32; 4]; 6],
	lobe_radii: [[f32; 4]; 6],
	cracks: [[f32; 4]; 3],
	crack_shapes: [[f32; 4]; 3],
	pits: [[f32; 4]; 4],
	counts: [f32; 4],
	form: [f32; 4],
	facets: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuRockInstance {
	center_scale: [f32; 4],
	rotation: [f32; 4],
	shape: [f32; 4],
	material: [f32; 4],
	linear_velocity: [f32; 4],
	angular_velocity: [f32; 4],
}

/// Size of the whole buffer: header, archetype table, instance table.
pub const FIELD_BUFFER_SIZE: usize = HEADER_SIZE
	+ MAX_ARCHETYPES * std::mem::size_of::<GpuRockArchetype>()
	+ MAX_INSTANCES * std::mem::size_of::<GpuRockInstance>();

impl GpuRockArchetype {
	fn new(archetype: &RockArchetype) -> Self {
		let mut gpu = Self::zeroed();
		for (slot, lobe) in archetype.lobes.iter().take(6).enumerate() {
			gpu.lobe_centers[slot] = [lobe.center[0], lobe.center[1], lobe.center[2], 0.0];
			gpu.lobe_radii[slot] = [lobe.radii[0], lobe.radii[1], lobe.radii[2], 0.0];
		}
		for (slot, crack) in archetype.cracks.iter().take(3).enumerate() {
			let normal = glam::Vec3::from(crack.normal).normalize();
			gpu.cracks[slot] = [normal.x, normal.y, normal.z, crack.offset];
			gpu.crack_shapes[slot] = [crack.half_width, crack.depth, crack.wobble, crack.shoulder];
		}
		for (slot, pit) in archetype.pits.iter().take(4).enumerate() {
			gpu.pits[slot] = [pit.center[0], pit.center[1], pit.center[2], pit.radius];
		}
		gpu.counts = [
			archetype.lobes.len().min(6) as f32,
			archetype.cracks.len().min(3) as f32,
			archetype.pits.len().min(4) as f32,
			archetype.facet_count as f32,
		];
		gpu.form = [archetype.lump_amplitude, archetype.lump_wavelength, archetype.base_height, archetype.blend_radius];
		gpu.facets = [archetype.facet_inset, archetype.facet_rounding, archetype.seed, archetype.fine_relief];
		gpu
	}
}

impl GpuRockInstance {
	fn new(instance: &RockInstance) -> Self {
		let rotation = instance.rotation.normalize();
		let motion = instance.motion;
		Self {
			center_scale: [instance.center.x, instance.center.y, instance.center.z, instance.scale],
			rotation: [rotation.x, rotation.y, rotation.z, rotation.w],
			shape: [instance.archetype as f32, instance.radius, instance.mass, instance.movable as u32 as f32],
			material: [instance.colour_seed, instance.tint, instance.lichen, instance.wetness_tile as f32],
			linear_velocity: [motion.linear.x, motion.linear.y, motion.linear.z, motion.still_seconds],
			angular_velocity: [motion.angular.x, motion.angular.y, motion.angular.z, motion.fixed as u32 as f32],
		}
	}
}

/// Serialises the archetype table and up to `MAX_INSTANCES` instances into the buffer layout.
pub fn field_buffer_bytes(instances: &[RockInstance]) -> Vec<u8> {
	let count = instances.len().min(MAX_INSTANCES);
	let mut bytes = Vec::with_capacity(FIELD_BUFFER_SIZE);
	bytes.extend_from_slice(bytemuck::bytes_of(&[count as u32, 0u32, 0u32, 0u32]));

	for slot in 0..MAX_ARCHETYPES {
		let archetype = ARCHETYPES.get(slot).map_or(GpuRockArchetype::zeroed(), GpuRockArchetype::new);
		bytes.extend_from_slice(bytemuck::bytes_of(&archetype));
	}
	for slot in 0..MAX_INSTANCES {
		let instance = instances[..count].get(slot).map_or(GpuRockInstance::zeroed(), GpuRockInstance::new);
		bytes.extend_from_slice(bytemuck::bytes_of(&instance));
	}

	debug_assert_eq!(bytes.len(), FIELD_BUFFER_SIZE);
	bytes
}
