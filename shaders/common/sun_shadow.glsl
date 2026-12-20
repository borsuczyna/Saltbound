// Sun shadow of objects that the heightfield cannot see: palms, shrubs, grass and rocks.
// Contract between the flora port, which owns the shadow map (bindings 180-189, see docs/flora.md),
// and every shader that lights something outdoors (sand, soil, litter, rocks, water, particles).
//
// The map is one orthographic 2D array fitted around the camera along the sun (shadow_fit.rs):
// layer 0 holds the plants (redrawn every frame, they move in the wind), layers 1 and 2 the rocks
// with their own, coarser projection: one is finished and sampled (floraFrame.rockShadow.x), the
// other is rebuilt in bands when that projection changes; moved rocks are redrawn in place
// (rock_shadow.rs). Lookups use a normal offset and five bilinear comparisons. Beyond the map the
// plants' shadow comes from the canopy map.
//
//   float sunShadowVisibility(worldPos, normal)  plants and rocks: for surfaces that trace nothing
//   float sunShadowPlants(worldPos, normal)      plants only: for shaders that already trace the
//                                                rocks themselves (terrain, rocks, water, clumps, GI)
//   float sunShadowMapCoverage(worldPos)         1 inside the map, 0 beyond (for self-shading terms)
#ifndef SUN_SHADOW_GLSL
#define SUN_SHADOW_GLSL

#include "bindings.glsl"
#include "flora_frame.glsl"
#include "flora_canopy.glsl"

const int SUN_SHADOW_PLANTS = 0;

vec3 sunShadowCoordinates(vec3 worldPos, vec3 normal, mat4 viewProj, out float coverage) {
	vec3 sunDirection = normalize(G.sunDir.xyz);
	float texel = floraFrame.shadowParams.y;
	float facing = clamp(dot(normal, sunDirection), 0.0, 1.0);
	// Normal offset grows towards grazing light, plus half a texel towards the sun.
	vec3 offsetPos = worldPos + normal * texel * (1.0 + 2.0 * (1.0 - facing)) + sunDirection * (0.5 * texel);
	vec4 clip = viewProj * vec4(offsetPos, 1.0);
	float edge = max(abs(clip.x), abs(clip.y));
	coverage = (clip.z > 1.0 || clip.z < 0.0) ? 0.0 : 1.0 - smoothstep(0.86, 0.98, edge);
	return vec3(clip.xy * 0.5 + 0.5, clip.z);
}

float sunShadowMapCoverage(vec3 worldPos) {
	if (!floraEnabled() || floraFrame.shadowParams.z < 0.5) {
		return 0.0;
	}

	float coverage;
	sunShadowCoordinates(worldPos, vec3(0.0, 1.0, 0.0), floraFrame.shadowViewProj, coverage);
	return coverage;
}

float sunShadowLayer(vec3 coordinates, int layer) {
	float texel = 1.0 / float(textureSize(uSunShadow, 0).x);
	float layerIndex = float(layer);
	float sum = 2.0 * texture(uSunShadow, vec4(coordinates.xy, layerIndex, coordinates.z));
	sum += texture(uSunShadow, vec4(coordinates.xy + vec2(-0.9, -0.9) * texel, layerIndex, coordinates.z));
	sum += texture(uSunShadow, vec4(coordinates.xy + vec2(0.9, -0.9) * texel, layerIndex, coordinates.z));
	sum += texture(uSunShadow, vec4(coordinates.xy + vec2(-0.9, 0.9) * texel, layerIndex, coordinates.z));
	sum += texture(uSunShadow, vec4(coordinates.xy + vec2(0.9, 0.9) * texel, layerIndex, coordinates.z));
	return sum / 6.0;
}

// Fraction of the sun that reaches `worldPos` past the plants, 0..1.
float sunShadowPlants(vec3 worldPos, vec3 normal) {
	if (!floraEnabled() || floraFrame.shadowParams.z < 0.5) {
		return 1.0;
	}

	float coverage;
	vec3 coordinates = sunShadowCoordinates(worldPos, normal, floraFrame.shadowViewProj, coverage);
	float beyond = floraCanopySunVisibility(worldPos);
	if (coverage <= 0.0) {
		return beyond;
	}

	return mix(beyond, sunShadowLayer(coordinates, SUN_SHADOW_PLANTS), coverage);
}

// Fraction of the sun that reaches `worldPos` past the rocks (1 beyond the map).
float sunShadowRocks(vec3 worldPos, vec3 normal) {
	if (floraFrame.shadowParams.w < 0.5) {
		return 1.0;
	}

	float coverage;
	vec3 coordinates = sunShadowCoordinates(worldPos, normal, floraFrame.rockShadowViewProj, coverage);
	if (coverage <= 0.0) {
		return 1.0;
	}

	return mix(1.0, sunShadowLayer(coordinates, int(floraFrame.rockShadow.x + 0.5)), coverage);
}

// Fraction of the sun that reaches `worldPos` past the shadow casters, 0..1. `normal` is the
// surface normal used for the slope bias.
float sunShadowVisibility(vec3 worldPos, vec3 normal) {
	return sunShadowPlants(worldPos, normal) * sunShadowRocks(worldPos, normal);
}

#endif
