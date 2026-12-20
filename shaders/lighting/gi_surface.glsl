// Heightfield global illumination: the surface the clipmap describes. Sand height from the
// simulation, raised to the top of the rock field (rock_field.glsl), with a diffuse albedo per material.
#ifndef GI_SURFACE_GLSL
#define GI_SURFACE_GLSL

#include "gi_common.glsl"
#include "terrain_common.glsl"
#include "rock_geometry.glsl"
#include "ground_albedo.glsl"

// Mean albedo of the procedural sand (sand_material.glsl) and of the rock (ptStoneColor).
const vec3 GI_SAND_ALBEDO = vec3(0.63, 0.52, 0.42);
const vec3 GI_ROCK_ALBEDO = vec3(0.225, 0.198, 0.165);
const float GI_WET_DARKENING = 0.6;

struct GiSurface {
	vec3 position;
	vec3 normal;
	vec3 albedo;
	bool rock;
};

float giSurfaceHeight(vec2 worldXZ) {
	return max(sampleSandHeight(worldXZ), rockTopHeight(worldXZ));
}

GiSurface giSurface(vec2 worldXZ, float texelSize) {
	float sandHeight = sampleSandHeight(worldXZ);
	float rockHeight = rockTopHeight(worldXZ);
	float height = max(sandHeight, rockHeight);

	// Central differences over one texel (at least one simulation cell) of the combined surface.
	float spacing = max(texelSize, cellSize());
	float left = giSurfaceHeight(worldXZ - vec2(spacing, 0.0));
	float right = giSurfaceHeight(worldXZ + vec2(spacing, 0.0));
	float back = giSurfaceHeight(worldXZ - vec2(0.0, spacing));
	float front = giSurfaceHeight(worldXZ + vec2(0.0, spacing));
	vec3 normal = normalize(vec3(left - right, 2.0 * spacing, back - front));

	bool rock = rockHeight > sandHeight;
	float moisture = simSandState(worldToUv(worldXZ)).x;
	vec3 sandAlbedo = GI_SAND_ALBEDO * mix(1.0, GI_WET_DARKENING, smoothstep(0.08, 0.5, moisture));
	vec3 albedo = rock ? GI_ROCK_ALBEDO : groundMeanAlbedo(worldXZ, sandAlbedo, moisture);

	return GiSurface(vec3(worldXZ.x, height, worldXZ.y), normal, albedo, rock);
}

#endif
