// The forest floor scans (src/renderer/litter/floor, assets/ground) as the island sees them: the
// layer of each scan in the texture arrays, the colour each is graded to (the grey-brown earth and
// the straw-grey dry litter of the reference footage) and how much litter lies on the ground. Shared
// by the terrain material (shaders/terrain/floor) and the mean albedo of the GI (ground_albedo.glsl).
#ifndef FLOOR_PALETTE_GLSL
#define FLOOR_PALETTE_GLSL

#include "ground_map.glsl"

#define FLOOR_HUMUS 0   // ambientCG Ground023: humus with scattered dead leaves and twigs
#define FLOOR_LITTER 1  // Poly Haven forest_leaves_04: dense dry leaves, twigs, dead grass
#define FLOOR_SANDY 2   // Poly Haven park_dirt: sandy soil with small leaves

// Mean linear albedo each scan is graded to; the scan keeps its own contrast around it.
const vec3 FLOOR_TARGET[GROUND_FLOOR_LAYERS] = vec3[](
	vec3(0.195, 0.152, 0.113),
	vec3(0.330, 0.255, 0.170),
	vec3(0.330, 0.268, 0.198)
);

// Share of the litter layer over the ground below it, 0..1: the fine litter of the ground map (and
// some of the woody), minus what the water washed away, plus the wrack it left, times the density
// setting. The terrain shows this much of the leaf litter scan; the GI averages it.
float floorLitterAmount(vec4 litter, float canopy, vec2 wash) {
	float laid = (0.85 * litter.r + 0.3 * litter.g + 0.15 * canopy) * (1.0 - wash.x) + 0.5 * wash.y;
	return clamp(laid * groundLitterDensity(), 0.0, 1.0);
}

// Share of the sandy soil scan in the soil: near the beach, where little soil is left, and between the
// humus patches.
float floorSandyShare(float soil, float humusPatch) {
	return clamp(1.8 * (1.0 - soil) + 0.8 * (0.3 - humusPatch), 0.0, 1.0);
}

#endif
