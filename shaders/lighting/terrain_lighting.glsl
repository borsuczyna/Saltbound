// Diffuse indirect lighting for terrain: sky irradiance gated by heightfield visibility plus
// bounce light from the surrounding sunlit terrain, read from the irradiance cache.
// Provided for terrain.frag:
//   vec3 terrainIndirect(vec3 worldPos, vec3 normal, vec3 albedo, float ao)
// returns outgoing diffuse radiance (albedo already applied) from all non-sun light.
#ifndef TERRAIN_LIGHTING_GLSL
#define TERRAIN_LIGHTING_GLSL

#include "terrain_common.glsl"
#include "cache_lookup.glsl"

const vec3 CACHE_SAND_ALBEDO = vec3(0.60, 0.52, 0.41);
const float CACHE_TEXEL = 1.0 / 256.0;
const float SKY_DESATURATION = 0.3;        // haze and multiple scattering grey the skylight in shade
const float BOUNCE_STRENGTH = 0.9;
const float MIN_SKY_VISIBILITY = 0.32;      // shadows never go fully dark

// Albedo of terrain as seen by the bounce cache, darkened by moisture.
vec3 lightCacheAlbedo(float moisture) {
	return CACHE_SAND_ALBEDO * mix(1.0, 0.6, smoothstep(0.08, 0.5, moisture));
}

// Wide cross-shaped blur of the cache (about 4 m radius) to approximate a hemisphere integral.
vec4 outgoingLight(vec2 uv) { return lightPage(uv,0.0); }

vec4 sampleLightCache(vec2 worldXZ) {
	vec2 uv = worldToUv(worldXZ);
	vec2 spread = vec2(3.0 * CACHE_TEXEL);
	vec4 sum = outgoingLight(uv) * 2.0;

	sum += outgoingLight(uv + vec2(spread.x, 0.0));
	sum += outgoingLight(uv - vec2(spread.x, 0.0));
	sum += outgoingLight(uv + vec2(0.0, spread.y));
	sum += outgoingLight(uv - vec2(0.0, spread.y));
	sum += outgoingLight(uv + spread * 2.0) * 0.5;
	sum += outgoingLight(uv - spread * 2.0) * 0.5;
	sum += outgoingLight(uv + vec2(spread.x, -spread.y) * 2.0) * 0.5;
	sum += outgoingLight(uv - vec2(spread.x, -spread.y) * 2.0) * 0.5;

	return sum / 8.0;
}

// Colour-preserving multi-bounce approximation of ambient occlusion (Jimenez 2016).
vec3 multiBounceOcclusion(float visibility, vec3 albedo) {
	vec3 a = 2.0404 * albedo - 0.3324;
	vec3 b = -4.7951 * albedo + 0.6417;
	vec3 c = 2.7552 * albedo + 0.6903;

	return max(vec3(visibility), ((visibility * a + b) * visibility + c) * visibility);
}

vec3 terrainIndirect(vec3 worldPos, vec3 normal, vec3 albedo, float ao) {
	if (G.tracing.x > 0.5) {
		vec4 gi = lightPage(worldToUv(worldPos.xz),1.0);
		// AO and the traced hemisphere overlap. Avoid counting occlusion twice.
		float visible = min(ao,gi.a);
		return albedo * (atmoShIrradiance(normal)*multiBounceOcclusion(visible,albedo) + gi.rgb);
	}
	vec4 cache = sampleLightCache(worldPos.xz);
	float visibility = max(ao * mix(0.75, 1.0, cache.a), MIN_SKY_VISIBILITY);

	vec3 skyIrradiance = atmoShIrradiance(normal);
	float skyLuma = dot(skyIrradiance, vec3(0.2126, 0.7152, 0.0722));
	skyIrradiance = mix(skyIrradiance, vec3(skyLuma), SKY_DESATURATION);

	// Terrain fills the part of the hemisphere the sky cannot see.
	float terrainFraction = 1.0 - visibility;
	vec3 bounce = cache.rgb * terrainFraction * BOUNCE_STRENGTH;

	return albedo * (skyIrradiance * multiBounceOcclusion(visibility, albedo) + bounce);
}

#endif
