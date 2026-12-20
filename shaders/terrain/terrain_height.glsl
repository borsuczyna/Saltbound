// Smooth heightfield of the main sand grid: the cubic B-spline through its cells (swash
// sample.wgsl, sandSpline in sand_relief.glsl) with its analytic slope. The fine relief near the
// visitor is added on top by sandSurface(); everything that draws or touches the sand uses the
// same spline, so the drawn surface and the simulated one agree.
#ifndef TERRAIN_HEIGHT_GLSL
#define TERRAIN_HEIGHT_GLSL

#include "terrain_common.glsl"
#include "sand_relief.glsl"

struct BaseHeight {
	float height;
	vec2 slope;      // dh/dx, dh/dz
};

BaseHeight sampleBaseHeight(vec2 worldXZ) {
	vec3 surface = sandMainSurface(worldXZ);
	BaseHeight result;
	result.height = surface.x;
	result.slope = surface.yz;
	return result;
}

#endif
