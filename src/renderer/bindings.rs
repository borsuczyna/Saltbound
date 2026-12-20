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
		terrain: [&sim.terrain[0], &sim.terrain[1]],
		water: &sim.water,
		flux: &sim.flux,
		sediment: [&sim.sediment[0], &sim.sediment[1]],
		foam: [&sim.foam[0], &sim.foam[1]],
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
		// ---- Water ----
		water_climate: &sim.climate,
		// ---- Audio ----
		acoustic_bins,
		rocks,
		// ---- Body probes ----
		probe_questions: probes.0,
		probe_answers: probes.1,
	}
}
