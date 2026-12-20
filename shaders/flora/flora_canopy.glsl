// The canopy map of the vegetation (binding 187, src/renderer/flora/canopy.rs): over the
// simulation domain, how much of the sky the crowns cover (r), the height of the crown tops (g)
// and of their undersides (b), both / FLORA_CANOPY_HEIGHT_SCALE. Lights what the shadow map and
// the heightfield cannot see: the sky light under the grove (ground, global illumination) and the
// sun far from the camera, beyond the shadow map.
#ifndef FLORA_CANOPY_GLSL
#define FLORA_CANOPY_GLSL

#include "flora_frame.glsl"

const float FLORA_CANOPY_HEIGHT_SCALE = 20.0;
// Leaves let some sky through and scatter light down: a closed canopy keeps this share.
const float FLORA_CANOPY_SKY_LEAK = 0.28;
// The sun through a closed canopy, far from the camera (crowns are open, the shadow map is not there).
const float FLORA_CANOPY_SUN_LEAK = 0.22;
const float FLORA_CANOPY_MEAN_HEIGHT = 9.5;

vec4 floraCanopyAt(vec2 worldXZ) {
	vec2 uv = worldXZ / G.sim.x + 0.5;
	if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) {
		return vec4(0.0);
	}

	return textureLod(uFloraCanopy, uv, 0.0);
}

// Share of the open sky a point sees past the crowns above it: 1 in the open and above the canopy.
float floraSkyOpenness(vec3 worldPos) {
	if (!floraEnabled()) {
		return 1.0;
	}

	vec4 canopy = floraCanopyAt(worldPos.xz);
	float top = canopy.g * FLORA_CANOPY_HEIGHT_SCALE;
	float underside = canopy.b * FLORA_CANOPY_HEIGHT_SCALE;
	float below = 1.0 - smoothstep(underside, max(top, underside + 0.1), worldPos.y);
	return 1.0 - canopy.r * (1.0 - FLORA_CANOPY_SKY_LEAK) * below;
}

// Sun reaching a point past the crowns, from the canopy map: the crown cover where the sun ray
// crosses the mean canopy height.
float floraCanopySunVisibility(vec3 worldPos) {
	vec3 sunDirection = normalize(G.sunDir.xyz);
	float rise = FLORA_CANOPY_MEAN_HEIGHT - worldPos.y;
	if (rise <= 0.0 || sunDirection.y <= 0.02) {
		return 1.0;
	}

	float travel = min(rise / sunDirection.y, 60.0);
	vec3 crossing = worldPos + sunDirection * travel;
	vec4 canopy = floraCanopyAt(crossing.xz);
	float underside = canopy.b * FLORA_CANOPY_HEIGHT_SCALE;
	float below = 1.0 - smoothstep(underside - 0.5, underside + 1.0, worldPos.y);
	return 1.0 - canopy.r * (1.0 - FLORA_CANOPY_SUN_LEAK) * below;
}

#endif
