//! Collects every GPU resource into the structure that fills the global descriptor set.

use super::atmosphere::AtmosphereResources;
use super::globals::GLOBALS_STRIDE;
use super::global_illumination::GlobalIllumination;
use super::rocks::RockResources;
use super::ocean::OceanResources;
use super::targets::RenderTargets;
use crate::sim::SimResources;
use crate::vulkan::buffer::Buffer;
use crate::vulkan::descriptors::BindingSources;

pub fn sources<'a>(
	globals: &'a Buffer,
	atmosphere: &'a AtmosphereResources,
	global_illumination: &'a GlobalIllumination,
	ocean: &'a OceanResources,
	sim: &'a SimResources,
	targets: &'a RenderTargets,
	acoustic_bins: &'a Buffer,
	rocks: &'a RockResources,
	probes: (&'a Buffer, &'a Buffer),
	ground: &'a super::litter::resources::GroundResources,
	flora: &'a super::flora::FloraResources,
) -> BindingSources<'a> {
	BindingSources {
		beach: &sim.beach,
		globals,
		globals_range: GLOBALS_STRIDE,
		sky_view: &atmosphere.sky_view,
		transmittance: &atmosphere.transmittance,
		multi_scatter: &atmosphere.multi_scatter,
		aerial: &atmosphere.aerial,
		sky_sh: &atmosphere.sky_sh,
		ocean_h0: &ocean.h0,
		ocean_spectrum: &ocean.spectrum,
		ocean_displacement: &ocean.displacement,
		ocean_normal: &ocean.normal,
		counters: &sim.counters,
		scene_color: &targets.scene_color,
		scene_depth: &targets.scene_depth,
		caustics: &sim.caustics,
		post_a: &targets.post_a,
		post_b: &targets.post_b,
		// ---- A4 ----
		gi_radiance: &global_illumination.radiance,
		gi_cache: &global_illumination.cache,
		scene_ambient: &targets.ambient,
		scene_hdr: &targets.hdr,
		// ---- A5 ----
		taa_history: &targets.taa_history,
		taa_history_next: &targets.taa_history_next,
		taa_depth: &targets.taa_depth,
		taa_output: &targets.taa_output,
		// ---- /A5 ----
		sand: &sim.sand,
		relief: &sim.relief,
		// ---- Simulation core ----
		sim_params: &sim.params,
		sand_tiles: &sim.sand_tiles,
		sim_images: &sim.images,
		// ---- Audio ----
		acoustic_bins,
		rocks,
		// ---- Body probes ----
		probe_questions: probes.0,
		probe_answers: probes.1,
		// ---- Ground cover ----
		ground,
		// ---- Vegetation ----
		flora,
	}
}
