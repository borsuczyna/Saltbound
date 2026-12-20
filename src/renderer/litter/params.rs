//! The GroundParams buffer (binding 196), written with every frame from the ground cover state.
//! Layout (std430, mirrors shaders/common/ground_map.glsl): four vec4, the loose pieces (three vec4
//! each) and the table of taken items.

use crate::world::ground_cover::litter_bodies::MAX_LOOSE;
use crate::world::ground_cover::taken::TAKEN_SLOTS;
use crate::world::ground_cover::GroundFrame;

const HEADER_FLOATS: usize = 16;
const LOOSE_FLOATS: usize = MAX_LOOSE * 12;
pub const PARAMS_BYTES: usize = (HEADER_FLOATS + LOOSE_FLOATS + TAKEN_SLOTS) * 4;

/// Frame clock of the litter passes.
pub struct GroundClock {
	pub dt: f32,
	pub time: f32,
	pub frame: u32,
}

pub fn params_bytes(frame: &GroundFrame, clock: &GroundClock) -> Vec<u8> {
	let settings = &frame.settings;
	let loose = frame.loose.len().min(MAX_LOOSE);
	let mut words = vec![0u32; PARAMS_BYTES / 4];
	let header = [
		[settings.soil as u32 as f32, settings.litter_density, settings.draw_distance, settings.wash as u32 as f32],
		[clock.dt, clock.time, (clock.frame % 4096) as f32, loose as f32],
		[frame.eye.x, frame.eye.y, frame.eye.z, frame.reach],
		frame.aim.map_or([0.0; 4], |aim| [aim.x, aim.y, aim.z, 1.0]),
	];
	for (index, value) in header.iter().flatten().enumerate() {
		words[index] = value.to_bits();
	}
	for (index, piece) in frame.loose.iter().take(loose).enumerate() {
		for (offset, value) in piece.iter().enumerate() {
			words[HEADER_FLOATS + index * 12 + offset] = value.to_bits();
		}
	}
	let table = &mut words[HEADER_FLOATS + LOOSE_FLOATS..];
	let count = frame.taken.len().min(TAKEN_SLOTS);
	table[..count].copy_from_slice(&frame.taken[..count]);
	bytemuck::cast_slice(&words).to_vec()
}
