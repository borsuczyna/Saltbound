// Terrain shared helpers: heightfield sampling, normals, lighting constants.
// Requires the global descriptor set (bindings.glsl) and the atmosphere module.
#ifndef TERRAIN_COMMON_GLSL
#define TERRAIN_COMMON_GLSL

#include "sim_common.glsl"
#include "atmosphere.glsl"

const float MAX_TERRAIN_HEIGHT = 6.0;

vec2 worldToUv(vec2 worldXZ) {
	return worldXZ / G.sim.x + 0.5;
}

bool uvInDomain(vec2 uv) {
	return all(greaterThanEqual(uv, vec2(0.0))) && all(lessThanEqual(uv, vec2(1.0)));
}

// Bilinear sand height at a world XZ position.
float sampleSandHeight(vec2 worldXZ) {
	return texture(uT, worldToUv(worldXZ)).x;
}

// Normal from central differences of the bilinear height, +-1 cell.
vec3 heightfieldNormal(vec2 worldXZ) {
	float offset = cellSize();
	float left = sampleSandHeight(worldXZ - vec2(offset, 0.0));
	float right = sampleSandHeight(worldXZ + vec2(offset, 0.0));
	float back = sampleSandHeight(worldXZ - vec2(0.0, offset));
	float front = sampleSandHeight(worldXZ + vec2(0.0, offset));

	return normalize(vec3(left - right, 2.0 * offset, back - front));
}

// Cheap integer hash noise helpers shared by detail shaders.
float hash12(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * 0.1031);
	q += dot(q, q.yzx + 33.33);

	return fract((q.x + q.y) * q.z);
}

vec2 hash22(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
	q += dot(q, q.yzx + 33.33);

	return fract((q.xx + q.yz) * q.zy);
}

// Smooth value noise in [0,1].
float valueNoise(vec2 p) {
	vec2 cell = floor(p);
	vec2 local = fract(p);
	vec2 blend = local * local * (3.0 - 2.0 * local);

	float bottom = mix(hash12(cell), hash12(cell + vec2(1.0, 0.0)), blend.x);
	float top = mix(hash12(cell + vec2(0.0, 1.0)), hash12(cell + vec2(1.0, 1.0)), blend.x);

	return mix(bottom, top, blend.y);
}

#endif
