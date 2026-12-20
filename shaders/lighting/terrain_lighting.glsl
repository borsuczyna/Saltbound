// Diffuse indirect lighting for terrain.
// Provided for terrain.frag:
//   vec3 terrainIndirect(worldPos, shadingNormal, heightNormal, albedo, microOcclusion, out skyVisibility)
// returns outgoing diffuse radiance (albedo applied) from all light except the sun disc.
// With global illumination on, sky visibility, bent normal and terrain bounce come from the
// heightfield clipmap (gi_lookup.glsl). Without it the sky SH is gated by a per-pixel horizon scan.
#ifndef TERRAIN_LIGHTING_GLSL
#define TERRAIN_LIGHTING_GLSL

#include "terrain_shadow.glsl"
#include "gi_lookup.glsl"
#include "flora_canopy.glsl"

// Colour-preserving multi-bounce approximation of ambient occlusion (Jimenez 2016): light
// trapped in cavities scatters between their walls, so bright albedo loses less.
vec3 multiBounceOcclusion(float visibility, vec3 albedo) {
	vec3 a = 2.0404 * albedo - 0.3324;
	vec3 b = -4.7951 * albedo + 0.6417;
	vec3 c = 2.7552 * albedo + 0.6903;

	return max(vec3(visibility), ((visibility * a + b) * visibility + c) * visibility);
}

// `skyVisibility` returns the fraction of open sky, used to occlude sky reflections.
vec3 terrainIndirect(vec3 worldPos, vec3 shadingNormal, vec3 heightNormal, vec3 albedo, float microOcclusion, out float skyVisibility) {
	vec3 cavity = multiBounceOcclusion(microOcclusion, albedo);
	if (giEnabled()) {
		GiSample gi = giSample(worldPos);
		skyVisibility = gi.skyVisibility * microOcclusion;
		return albedo * giIrradiance(gi, shadingNormal, heightNormal) * cavity;
	}

	float horizonVisibility = terrainAmbientOcclusion(worldPos, shadingNormal) * floraSkyOpenness(worldPos);
	skyVisibility = horizonVisibility * microOcclusion;

	return albedo * atmoShIrradiance(shadingNormal) * multiBounceOcclusion(horizonVisibility, albedo) * cavity;
}

// Terrain bounce alone (debug view).
vec3 terrainBounce(vec3 worldPos, vec3 albedo) {
	return giEnabled() ? albedo * giSample(worldPos).terrainRadiance : vec3(0.0);
}

#endif
