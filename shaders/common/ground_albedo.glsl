// Mean diffuse albedo of the ground for the GI clipmap and the reference path tracer: sand, the soil
// of the palm grove (shaders/terrain/soil_material.glsl) and the dry litter lying on it, each darker
// when wet. The detailed colours live in the terrain material; this is their average: the procedural
// soil and the photographed forest floor (floor_palette.glsl) mixed by the texture strength.
#ifndef GROUND_ALBEDO_GLSL
#define GROUND_ALBEDO_GLSL

#include "ground_soil.glsl"
#include "floor_palette.glsl"

const vec3 GROUND_SOIL_ALBEDO = vec3(0.205, 0.163, 0.125);
const vec3 GROUND_LITTER_ALBEDO = vec3(0.40, 0.31, 0.21);

// sandAlbedo: the mean sand albedo already darkened by `moisture`.
vec3 groundMeanAlbedo(vec2 worldXZ, vec3 sandAlbedo, float moisture) {
	vec2 uv = groundUv(worldXZ);
	float soil = soilShare(uv);
	float wet = smoothstep(0.08, 0.5, moisture);
	float scans = groundFloorStrength();
	vec4 cover = textureLod(uGroundMap, uv, 0.0);
	vec4 litter = textureLod(uLitterMap, uv, 0.0);
	// The scans: humus and sandy soil as the terrain shares them (without the humus noise), and the
	// share of the leaf litter it shows.
	vec3 floorSoil = mix(FLOOR_TARGET[FLOOR_HUMUS], FLOOR_TARGET[FLOOR_SANDY], floorSandyShare(soil, 0.5 + 0.5 * cover.b));
	vec3 soilAlbedo = mix(GROUND_SOIL_ALBEDO, floorSoil, scans) * mix(1.0, 0.55, wet);
	vec3 albedo = mix(sandAlbedo, soilAlbedo, soil);
	// Fine litter covers part of the ground (the same share the litter pass draws, see litter_cull).
	float meshes = clamp(0.45 * litter.r * groundLitterDensity(), 0.0, 0.5);
	float scanned = floorLitterAmount(litter, cover.b, vec2(0.0));
	float share = mix(meshes, max(meshes, 0.8 * scanned), scans);
	vec3 leaves = mix(GROUND_LITTER_ALBEDO, FLOOR_TARGET[FLOOR_LITTER], 0.5 * scans);
	return mix(albedo, leaves * mix(1.0, 0.6, wet), share);
}

#endif
