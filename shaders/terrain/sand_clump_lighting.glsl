// Lighting helpers for the held sand surface. Include after terrain_lighting.glsl.
// The terrain's indirect model assumes a receiver lying on the ground; held sand floats above
// it, so its sides and underside also see the sunlit beach below. This adds that bounce for
// the lower hemisphere of the normal, read from the heightfield GI surface radiance (the same
// light the terrain itself reflects).
#ifndef SAND_CLUMP_LIGHTING_GLSL
#define SAND_CLUMP_LIGHTING_GLSL

#include "gi_common.glsl"
#include "gi_lookup.glsl"

const float CLUMP_GROUND_BOUNCE = 0.9;

vec3 sandClumpGroundRadiance(vec2 worldXZ) {
	return giEnabled() ? giSurfaceRadianceAt(worldXZ, G.giNear.xy).rgb : atmoGroundRadiance();
}

vec3 sandClumpGroundBounce(vec3 worldPos, vec3 normal, vec3 albedo, float occlusion) {
	float downward = clamp(0.5 - 0.5 * normal.y, 0.0, 1.0);
	vec3 groundRadiance = sandClumpGroundRadiance(worldPos.xz);

	return albedo * groundRadiance * downward * CLUMP_GROUND_BOUNCE * occlusion;
}

#endif
