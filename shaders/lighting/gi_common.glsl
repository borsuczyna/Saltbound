// Heightfield global illumination: layout of the two-level world-space clipmap.
//
// Level 0 (near) follows the camera on a texel-snapped grid of extent G.giNear.z, level 1 (far)
// covers the whole simulation domain. Both levels share one resolution.
//   uGiRadiance  layer = level                      rgb = outgoing surface radiance, a = surface height (m)
//   uGiCache     layer = level*4 + parity*2 + 0     rgb = incoming terrain radiance (irradiance / pi),
//                                                   a = sky visibility relative to an open plane
//                layer = level*4 + parity*2 + 1     xyz = bent normal of the visible sky, a = surface height (m)
// The cache is double buffered: frame parity selects the layers written this frame, the other
// parity holds the history that is reprojected and blended.
#ifndef GI_COMMON_GLSL
#define GI_COMMON_GLSL

#include "bindings.glsl"

const int GI_NEAR = 0;
const int GI_FAR = 1;
const int GI_KIND_IRRADIANCE = 0;
const int GI_KIND_DIRECTION = 1;
const float GI_PI = 3.14159265;

struct GiLevel {
	vec2 origin;        // world XZ of the grid corner
	float texelSize;    // metres per texel
	int resolution;     // texels per side
};

bool giEnabled() {
	return G.tracing.x > 0.5;
}

int giCurrentParity() {
	return int(G.giNear.w + 0.5);
}

int giResolution() {
	return textureSize(uGiRadiance, 0).x;
}

GiLevel giLevel(int level, vec2 nearOrigin) {
	int resolution = giResolution();
	if (level == GI_NEAR) {
		return GiLevel(nearOrigin, G.giNear.z / float(resolution), resolution);
	}

	return GiLevel(vec2(-0.5 * G.sim.x), G.sim.x / float(resolution), resolution);
}

vec2 giTexelCenter(GiLevel grid, ivec2 texel) {
	return grid.origin + (vec2(texel) + 0.5) * grid.texelSize;
}

vec2 giUv(GiLevel grid, vec2 worldXZ) {
	return (worldXZ - grid.origin) / (grid.texelSize * float(grid.resolution));
}

int giCacheLayer(int level, int parity, int kind) {
	return level * 4 + parity * 2 + kind;
}

// 1 well inside the near level, fading to 0 before its border where history is youngest.
float giNearWeight(vec2 nearUv) {
	vec2 edge = abs(nearUv - 0.5) * 2.0;

	return 1.0 - smoothstep(0.78, 0.94, max(edge.x, edge.y));
}

bool giUvInside(vec2 uv) {
	return all(greaterThanEqual(uv, vec2(0.0))) && all(lessThanEqual(uv, vec2(1.0)));
}

#endif
