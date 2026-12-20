// Heightfield soft shadows and horizon ambient occlusion.
// The sand heightfield is the only occluder, so a cone-style ray march toward
// the sun replaces cascaded shadow maps. The penumbra widens linearly with the
// distance to the occluder; the ray start is jittered per pixel to hide step banding.
#ifndef TERRAIN_SHADOW_GLSL
#define TERRAIN_SHADOW_GLSL

#include "terrain_common.glsl"

const int SHADOW_STEPS = 64;
const float SHADOW_STEP_GROWTH = 1.085;
const float SHADOW_PENUMBRA_ANGLE = 0.06;   // radians of apparent sun size incl. haze: ~2.6 degrees
const float SHADOW_MIN_PENUMBRA = 0.06;      // metres: fine heightfield noise must not turn into speckle
const int AO_DIRECTIONS = 8;
const int AO_RADII = 4;
const float AO_RADIUS_NEAR = 0.12;           // metres
const float AO_RADIUS_GROWTH = 2.6;

// Per-pixel random value in [0,1) from a world position, stable under camera motion.
float shadowJitter(vec3 worldPos) {
	return hash12(worldPos.xz * 311.7 + worldPos.y * 17.3);
}

// Soft shadow factor: 1 lit, 0 occluded. Penumbra width = distance * SHADOW_PENUMBRA_ANGLE.
// The march starts `startTravel` metres along the sun ray (a finer march may cover the start,
// see sand_relief_surface.glsl); step lengths continue the geometric series from there.
float terrainSunShadowFrom(vec3 worldPos, vec3 normal, float startTravel) {
	vec3 sunDirection = normalize(G.sunDir.xyz);
	float cosToNormal = clamp(dot(sunDirection, normal), 0.05, 1.0);
	// Slope scaled bias: grazing sun needs more lift to avoid self shadowing.
	vec3 origin = worldPos + normal * (0.015 + 0.04 * (1.0 - cosToNormal));
	float baseStep = cellSize() * 0.5;
	float stepLength = max(baseStep, startTravel * (SHADOW_STEP_GROWTH - 1.0));
	float travel = startTravel + stepLength * (0.5 + shadowJitter(worldPos));
	float elevationCos = sqrt(max(1.0 - sunDirection.y * sunDirection.y, 0.0));
	float visibility = 1.0;

	for (int stepIndex = 0; stepIndex < SHADOW_STEPS; stepIndex++) {
		vec3 samplePos = origin + sunDirection * travel;
		vec2 uv = worldToUv(samplePos.xz);

		if (samplePos.y > MAX_TERRAIN_HEIGHT || !uvInDomain(uv)) {
			break;
		}

		float clearance = samplePos.y - simSandHeight(uv);
		// Distance from the surface to the ray, perpendicular to the sun direction.
		float perpendicular = clearance * elevationCos;
		float penumbra = max(travel * SHADOW_PENUMBRA_ANGLE, SHADOW_MIN_PENUMBRA);
		float blocked = clamp(0.5 + 0.5 * perpendicular / penumbra, 0.0, 1.0);
		visibility = min(visibility, blocked);

		if (visibility < 0.002) {
			return 0.0;
		}

		stepLength *= SHADOW_STEP_GROWTH;
		travel += stepLength;
	}

	return visibility * visibility * (3.0 - 2.0 * visibility);
}

float terrainSunShadow(vec3 worldPos, vec3 normal) {
	return terrainSunShadowFrom(worldPos, normal, 0.0);
}

// Cosine-weighted sky visibility of a heightfield point from horizon scanning: for each of
// several rotated directions the highest occluder above the tangent plane is found over
// geometrically growing radii; visibility of a direction is 1 - sin^2(horizon).
float terrainHorizonVisibility(vec3 worldPos, vec3 surfaceNormal, float radiusNear, float radiusGrowth, float noise) {
	float occlusion = 0.0;

	for (int directionIndex = 0; directionIndex < AO_DIRECTIONS; directionIndex++) {
		float angle = (float(directionIndex) + noise) * (6.2831853 / float(AO_DIRECTIONS));
		vec2 direction = vec2(cos(angle), sin(angle));
		float highest = 0.0;
		float radius = radiusNear * (0.6 + 0.8 * fract(noise * 7.13 + float(directionIndex) * 0.618));

		for (int radiusIndex = 0; radiusIndex < AO_RADII; radiusIndex++) {
			vec2 samplePos = worldPos.xz + direction * radius;
			vec3 toSample = vec3(direction.x * radius, sampleSandHeight(samplePos) - worldPos.y, direction.y * radius);
			float elevation = dot(toSample, surfaceNormal) / length(toSample);
			float falloff = 1.0 - radius / (radiusNear * pow(radiusGrowth, float(AO_RADII)) * 1.4);

			highest = max(highest, elevation * falloff);
			radius *= radiusGrowth;
		}

		occlusion += highest * highest;
	}

	return 1.0 - occlusion / float(AO_DIRECTIONS);
}

// Ambient occlusion for sky light at a surface point (uses the smooth heightfield normal).
float terrainAmbientOcclusion(vec3 worldPos, vec3 normal) {
	vec3 surfaceNormal = heightfieldNormal(worldPos.xz);
	float noise = shadowJitter(worldPos + 3.7);

	return clamp(terrainHorizonVisibility(worldPos, surfaceNormal, AO_RADIUS_NEAR, AO_RADIUS_GROWTH, noise), 0.0, 1.0);
}

#endif
