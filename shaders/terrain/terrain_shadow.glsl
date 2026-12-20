// Heightfield soft shadows and horizon ambient occlusion.
// The sand heightfield is the only occluder, so a cone-style ray march toward
// the sun replaces cascaded shadow maps.
#ifndef TERRAIN_SHADOW_GLSL
#define TERRAIN_SHADOW_GLSL

#include "terrain_common.glsl"

const int SHADOW_STEPS = 48;
const float SHADOW_SOFTNESS = 6.0;        // larger = harder penumbra
const int AO_SAMPLES = 6;
const float AO_RADIUS = 2.5;              // metres

// Soft shadow factor: 1 lit, 0 occluded. Tracks min of k * clearance / distance.
float terrainSunShadow(vec3 worldPos, vec3 normal) {
	vec3 sunDirection = normalize(G.sunDir.xyz);
	vec3 origin = worldPos + normal * 0.03;
	float travel = cellSize() * 0.75;
	float stepLength = cellSize() * 0.6;
	float visibility = 1.0;

	for (int stepIndex = 0; stepIndex < SHADOW_STEPS; stepIndex++) {
		vec3 samplePos = origin + sunDirection * travel;
		vec2 uv = worldToUv(samplePos.xz);

		if (samplePos.y > MAX_TERRAIN_HEIGHT || !uvInDomain(uv)) {
			break;
		}

		float clearance = samplePos.y - texture(uT, uv).x;
		visibility = min(visibility, SHADOW_SOFTNESS * clearance / travel);

		if (visibility < 0.001) {
			return 0.0;
		}

		stepLength *= 1.12;
		travel += stepLength;
	}

	float result = clamp(visibility, 0.0, 1.0);

	return result * result * (3.0 - 2.0 * result);
}

// Horizon-style ambient occlusion from a few rings of height samples.
float terrainAmbientOcclusion(vec3 worldPos, vec3 normal) {
	float occlusion = 0.0;

	for (int sampleIndex = 0; sampleIndex < AO_SAMPLES; sampleIndex++) {
		float angle = (float(sampleIndex) + hash12(worldPos.xz * 7.1)) * 2.39996;
		float radius = AO_RADIUS * (float(sampleIndex) + 1.0) / float(AO_SAMPLES);
		vec2 offset = vec2(cos(angle), sin(angle)) * radius;
		float neighborHeight = sampleSandHeight(worldPos.xz + offset);
		vec3 toSample = vec3(offset.x, neighborHeight - worldPos.y, offset.y);
		float elevation = dot(normalize(toSample), normal);

		occlusion += max(elevation, 0.0) * (1.0 - radius / (AO_RADIUS * 1.2));
	}

	return clamp(1.0 - occlusion / float(AO_SAMPLES) * 1.6, 0.0, 1.0);
}

#endif
