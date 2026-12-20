// What the sand and the water look like at a point, for the probes of the body physics
// (shaders/physics/*). The signatures are a contract between the sim port and the bodies
// port, see docs/swash_port.md; the sim port replaces the bodies of these functions when the
// sand and water state change, never their signatures.
#ifndef GROUND_QUERY_GLSL
#define GROUND_QUERY_GLSL

#include "bindings.glsl"
#include "sand_detail.glsl"

vec2 groundUv(vec2 worldXZ) {
	return worldXZ / G.sim.x + 0.5;
}

// Visible sand surface including the fine relief, m.
float groundSandHeight(vec2 worldXZ) {
	return sandSurfaceHeight(worldXZ);
}

// d height / dx, d height / dz of the visible sand surface.
vec2 groundSandGradient(vec2 worldXZ) {
	return sandSurfaceSlope(worldXZ);
}

// x moisture 0..1, y film 0..1, z ripple amplitude 0..1, w packing -1 (stamped) .. 1 (poured).
vec4 groundSandState(vec2 worldXZ) {
	vec4 terrain = textureLod(uT, groundUv(worldXZ), 0.0);

	return vec4(terrain.g, 0.0, 0.0, terrain.b * 2.0 - 1.0);
}

// x depth m, y velocity x m/s, z velocity z m/s, w water surface height m.
vec4 groundWater(vec2 worldXZ) {
	vec2 uv = groundUv(worldXZ);
	vec4 water = textureLod(uW, uv, 0.0);
	float bed = textureLod(uT, uv, 0.0).r;

	return vec4(water.r, water.g, water.b, bed + water.r);
}

// d surface / dx, d surface / dz.
vec2 groundWaterSlope(vec2 worldXZ) {
	float delta = G.sim.z;
	float east = groundWater(worldXZ + vec2(delta, 0.0)).w;
	float west = groundWater(worldXZ - vec2(delta, 0.0)).w;
	float north = groundWater(worldXZ + vec2(0.0, delta)).w;
	float south = groundWater(worldXZ - vec2(0.0, delta)).w;

	return vec2(east - west, north - south) / (2.0 * delta);
}

#endif
