// Sunlight through thin wave crests. In the reference the steep face of a crest glows green-turquoise when
// the sun is behind it: sunlight enters the back of the crest, crosses a short path of water and is
// scattered forward out of the face towards the viewer. A thick body of water behind the face absorbs and
// spreads that light, so only thin crests glow.
// Include after water_shore.glsl.
#ifndef WATER_CREST_GLSL
#define WATER_CREST_GLSL

#include "water_shore.glsl"

const vec3 CREST_GLOW_COLOR = vec3(0.10, 0.30, 0.18);
const float CREST_MAX_DISTANCE = 90.0;          // m from the camera
const float CREST_SCATTERING = 1.6;             // 1/m: forward in-scatter along the sun path
const float CREST_EXTINCTION = 0.9;             // 1/m: loss along the sun path
const float CREST_THICK_BODY_PATH = 2.5;        // m added when the sun path never leaves the water
const float CREST_MIN_WATER_DEPTH = 0.02;       // m: a probe under dry sand (a pit wall) is not water

// Length (m) of water the sun ray crosses before reaching this point of the surface.
float crestSunPathLength(vec2 uv, float height, vec2 towardSun, float sunSlope) {
	const float probes[5] = float[5](0.12, 0.3, 0.55, 0.9, 1.4);
	float uvPerMetre = 1.0 / G.sim.x;
	float pathLength = 0.0;
	float previous = 0.0;
	float submerged = 0.0;
	for (int probe = 0; probe < 5; ++probe) {
		float distanceToSun = probes[probe];
		float rayHeight = height + distanceToSun * sunSlope;
		vec2 probeUv = uv + towardSun * (distanceToSun * uvPerMetre);
		float depth = waterSimDepth(probeUv);
		if (depth < CREST_MIN_WATER_DEPTH) {
			// The sun ray runs into dry sand (a bank or pit wall), not through a crest: no glow.
			return CREST_THICK_BODY_PATH * 4.0;
		}
		submerged = step(rayHeight, waterBedHeight(probeUv) + depth);
		pathLength += (distanceToSun - previous) * submerged;
		previous = distanceToSun;
	}
	// Still under water at the last probe: the light crossed a whole wave body, not a thin crest.
	return pathLength + CREST_THICK_BODY_PATH * submerged;
}

// Radiance added to the water surface by light leaving a thin, backlit crest.
vec3 waterCrestGlow(vec3 position, vec2 uv, vec3 normal, vec3 viewDir, float simWeight, float distanceToCamera) {
	vec3 sunDirection = G.sunDir.xyz;
	float horizontalSun = length(sunDirection.xz);
	if (simWeight <= 0.0 || sunDirection.y < 0.0 || horizontalSun < 0.05 || distanceToCamera > CREST_MAX_DISTANCE) {
		return vec3(0.0);
	}

	// Forward scattering: the viewer looks towards the sun through the face.
	float forward = max(dot(-viewDir, sunDirection), 0.0);
	float lookingAtSun = max(dot(normalize(-viewDir.xz), sunDirection.xz / horizontalSun), 0.0);
	float phase = (0.3 + 0.7 * forward * forward * forward) * lookingAtSun;
	float steepness = length(normal.xz) / max(normal.y, 1.0e-3);
	float face = smoothstep(0.08, 0.3, steepness);
	if (phase * face <= 0.01) {
		return vec3(0.0);
	}

	vec2 towardSun = sunDirection.xz / horizontalSun;
	float sunSlope = sunDirection.y / horizontalSun;
	float pathLength = crestSunPathLength(uv, position.y, towardSun, sunSlope);
	float thinCrest = (1.0 - exp(-CREST_SCATTERING * pathLength)) * exp(-CREST_EXTINCTION * pathLength);

	vec3 sunIlluminance = atmoSunIlluminanceAtGround(sunDirection.y);
	float fade = simWeight * (1.0 - smoothstep(0.6 * CREST_MAX_DISTANCE, CREST_MAX_DISTANCE, distanceToCamera));
	return sunIlluminance / WATER_PI * CREST_GLOW_COLOR * (2.2 * thinCrest * phase * face * fade);
}

#endif
