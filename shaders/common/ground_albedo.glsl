// Mean diffuse albedo of the ground for the GI clipmap and the reference path tracer: sand, the soil
// of the palm grove (shaders/terrain/soil_material.glsl) and the dry litter lying on it, each darker
// when wet. The detailed colours live in the terrain material; this is their average.
#ifndef GROUND_ALBEDO_GLSL
#define GROUND_ALBEDO_GLSL

#include "ground_soil.glsl"

const vec3 GROUND_SOIL_ALBEDO = vec3(0.205, 0.163, 0.125);
const vec3 GROUND_LITTER_ALBEDO = vec3(0.40, 0.31, 0.21);

// sandAlbedo: the mean sand albedo already darkened by `moisture`.
vec3 groundMeanAlbedo(vec2 worldXZ, vec3 sandAlbedo, float moisture) {
	vec2 uv = groundUv(worldXZ);
	float soil = soilShare(uv);
	float wet = smoothstep(0.08, 0.5, moisture);
	vec3 soilAlbedo = GROUND_SOIL_ALBEDO * mix(1.0, 0.55, wet);
	vec3 albedo = mix(sandAlbedo, soilAlbedo, soil);
	// Fine litter covers part of the ground (the same share the litter pass draws, see litter_cull).
	float cover = clamp(0.45 * textureLod(uLitterMap, uv, 0.0).r * groundLitterDensity(), 0.0, 0.5);
	return mix(albedo, GROUND_LITTER_ALBEDO * mix(1.0, 0.6, wet), cover);
}

#endif
