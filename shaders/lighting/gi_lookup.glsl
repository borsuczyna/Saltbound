// Heightfield global illumination: reading the clipmap from shading code.
//   GiSample giSample(vec3 worldPos)                         cached gather at a terrain position
//   vec3 giIrradiance(GiSample, shadingNormal, cacheNormal)  diffuse irradiance / pi (sky + terrain)
//   vec4 giSurfaceRadianceAt(vec2 worldXZ, vec2 nearOrigin)  outgoing terrain radiance (rgb) and height (a)
//   vec3 giObjectIrradiance(vec3 position, vec3 normal)      irradiance / pi of objects on the sand
#ifndef GI_LOOKUP_GLSL
#define GI_LOOKUP_GLSL

#include "gi_common.glsl"
#include "atmosphere.glsl"
#include "sim_images.glsl"

struct GiSample {
	vec3 terrainRadiance;   // light arriving from terrain and distant ground, as irradiance / pi
	float skyVisibility;    // visible sky relative to an open plane with the same normal
	vec3 bentNormal;        // mean direction of the visible sky
	float height;           // surface height the gather was computed for
};

GiSample giFetch(int level, int parity, vec2 uv) {
	float irradianceLayer = float(giCacheLayer(level, parity, GI_KIND_IRRADIANCE));
	float directionLayer = float(giCacheLayer(level, parity, GI_KIND_DIRECTION));
	vec4 irradiance = textureLod(uGiCache, vec3(uv, irradianceLayer), 0.0);
	vec4 direction = textureLod(uGiCache, vec3(uv, directionLayer), 0.0);

	return GiSample(irradiance.rgb, irradiance.a, direction.xyz, direction.w);
}

GiSample giMix(GiSample from, GiSample to, float amount) {
	return GiSample(
		mix(from.terrainRadiance, to.terrainRadiance, amount),
		mix(from.skyVisibility, to.skyVisibility, amount),
		mix(from.bentNormal, to.bentNormal, amount),
		mix(from.height, to.height, amount)
	);
}

GiSample giSampleAt(vec2 worldXZ, int parity, vec2 nearOrigin) {
	GiLevel far = giLevel(GI_FAR, nearOrigin);
	GiSample result = giFetch(GI_FAR, parity, clamp(giUv(far, worldXZ), vec2(0.0), vec2(1.0)));

	GiLevel near = giLevel(GI_NEAR, nearOrigin);
	vec2 nearUv = giUv(near, worldXZ);
	float nearWeight = giNearWeight(nearUv);
	if (nearWeight > 0.0) {
		result = giMix(result, giFetch(GI_NEAR, parity, nearUv), nearWeight);
	}

	result.bentNormal = normalize(result.bentNormal + vec3(0.0, 1.0e-4, 0.0));

	return result;
}

GiSample giSample(vec3 worldPos) {
	return giSampleAt(worldPos.xz, giCurrentParity(), G.giNear.xy);
}

// The cache was gathered for the heightfield normal. Finer shading relief tilts the bent normal
// by the same amount; terrain light is low frequency and kept as is.
vec3 giIrradiance(GiSample gi, vec3 shadingNormal, vec3 cacheNormal) {
	vec3 bentNormal = normalize(gi.bentNormal + shadingNormal - cacheNormal);

	return atmoSkyIrradiance(bentNormal) * gi.skyVisibility + gi.terrainRadiance;
}

vec4 giSurfaceRadianceAt(vec2 worldXZ, vec2 nearOrigin) {
	GiLevel near = giLevel(GI_NEAR, nearOrigin);
	vec2 nearUv = giUv(near, worldXZ);
	float margin = 0.5 / float(near.resolution);
	if (all(greaterThan(nearUv, vec2(margin))) && all(lessThan(nearUv, vec2(1.0 - margin)))) {
		return textureLod(uGiRadiance, vec3(nearUv, float(GI_NEAR)), 0.0);
	}

	vec2 farUv = giUv(giLevel(GI_FAR, nearOrigin), worldXZ);
	if (!giUvInside(farUv)) {
		return vec4(atmoGroundRadiance(), -1.0);
	}

	return textureLod(uGiRadiance, vec3(farUv, float(GI_FAR)), 0.0);
}

// Objects resting on the sand: the part of the cosine lobe below the horizon sees the sand
// around them (including their own shadow on it), the upper part sees the sky with the
// occlusion of the terrain underneath.
vec3 giObjectIrradiance(vec3 position, vec3 normal) {
	GiSample gi = giSample(position);
	float groundShare = clamp(0.5 - 0.5 * normal.y, 0.0, 1.0);

	float horizontalLength = length(normal.xz);
	vec2 outward = horizontalLength > 1.0e-3 ? normal.xz / horizontalLength : vec2(0.0);
	float sandHeight = simSandHeight(position.xz / G.sim.x + 0.5);
	float reach = 0.35 + max(position.y - sandHeight, 0.0);
	vec3 nearGround = giSurfaceRadianceAt(position.xz + outward * reach, G.giNear.xy).rgb;
	vec3 farGround = giSurfaceRadianceAt(position.xz + outward * reach * 3.0, G.giNear.xy).rgb;
	vec3 groundRadiance = 0.6 * nearGround + 0.4 * farGround;

	return atmoSkyIrradiance(normal) * gi.skyVisibility + groundRadiance * groundShare;
}

#endif
