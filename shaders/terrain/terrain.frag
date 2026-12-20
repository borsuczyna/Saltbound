// Terrain fragment shader: PBR sand with wet layering, heightfield sun shadows,
// underwater light transport and aerial perspective. Outputs HDR linear radiance.
#version 450

#include "terrain_common.glsl"
#include "terrain_shadow.glsl"
#include "sand_material.glsl"
#include "pbr.glsl"
#include "underwater.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 0) out vec4 outColor;

const float DRY_ROUGHNESS = 0.88;
const float WET_F0 = 0.02;
const float DRY_F0 = 0.04;
const float FILM_MAX_DEPTH = 0.03;

struct SurfaceState {
	vec3 normal;
	vec3 albedo;
	float roughness;
	float filmWeight;       // 0 = no standing water film, 1 = glossy film
	float wetness;          // overall darkening / gloss factor
	float sparkleMask;      // 1 for dry untouched sand
};

vec3 debugView(int mode, vec4 sandState, float waterDepth, float sediment, vec3 normal) {
	if (mode == 1) {
		return vec3(sandState.g);
	}
	if (mode == 2) {
		return vec3(clamp(waterDepth * 4.0, 0.0, 1.0));
	}
	if (mode == 3) {
		return vec3(sandState.b, clamp(sediment * 50.0, 0.0, 1.0), 0.0);
	}

	return normal * 0.5 + 0.5;
}

SurfaceState buildSurface(vec3 worldPos, vec4 sandState, float waterDepth, float viewDistance, float footprint) {
	float moisture = sandState.g;
	float disturbance = sandState.b;

	float damp = smoothstep(0.08, 0.5, moisture);
	float saturated = smoothstep(0.6, 0.95, moisture);
	float film = smoothstep(0.0003, 0.004, waterDepth);

	vec3 baseNormal = heightfieldNormal(worldPos.xz);
	float slope = 1.0 - baseNormal.y;
	float ripples = rippleStrength(moisture, disturbance, film, slope, viewDistance);
	vec2 detailSlope = rippleSlope(worldPos.xz, footprint) * ripples + grainSlope(worldPos.xz, footprint) * (1.0 - 0.7 * saturated);
	detailSlope *= 1.0 - 0.8 * film;

	SurfaceState surface;
	surface.normal = normalize(baseNormal + vec3(-detailSlope.x, 0.0, -detailSlope.y));
	surface.filmWeight = film;

	float dampTint = mix(1.0, 0.65, damp);
	float saturatedTint = mix(1.0, 0.72, saturated);
	float compaction = 1.0 - 0.18 * disturbance;
	surface.albedo = dryAlbedo(worldPos.xz, footprint) * dampTint * saturatedTint * compaction;

	float roughness = mix(DRY_ROUGHNESS, 0.6, damp);
	roughness = mix(roughness, 0.28, saturated);
	roughness = mix(roughness, 0.45, 0.3 * disturbance * (1.0 - damp));
	surface.roughness = mix(roughness, 0.05, film);
	surface.wetness = max(max(damp * 0.35, saturated), film);
	surface.sparkleMask = (1.0 - damp) * (1.0 - disturbance) * (1.0 - film);

	return surface;
}

void main() {
	vec3 worldPos = inWorldPos;
	vec3 viewVector = G.camPos.xyz - worldPos;
	float viewDistance = length(viewVector);
	vec3 viewDir = viewVector / max(viewDistance, 1e-4);
	float footprint = length(fwidth(worldPos));

	vec2 uv = worldToUv(worldPos.xz);
	vec4 sandState = texture(uT, uv);
	float waterDepth = texture(uW, uv).r;
	float sediment = texture(uS, uv).r;

	SurfaceState surface = buildSurface(worldPos, sandState, waterDepth, viewDistance, footprint);
	vec3 normal = surface.normal;

	int debugMode = int(G.misc.x + 0.5);
	if (debugMode >= 1 && debugMode <= 4) {
		outColor = vec4(debugView(debugMode, sandState, waterDepth, sediment, normal), 1.0);
		return;
	}

	vec3 sunDir = normalize(G.sunDir.xyz);
	vec3 sunIlluminance = atmoSunIlluminanceAtGround(sunDir.y);
	float shadow = terrainSunShadow(worldPos, normalize(heightfieldNormal(worldPos.xz)));
	float ambientOcclusion = terrainAmbientOcclusion(worldPos, normal);

	// Water column above the sand: attenuates and focuses the light.
	float columnDepth = waterColumnDepth(worldPos.y, waterDepth);
	bool submerged = waterDepth > MIN_WATER_DEPTH || worldPos.y < 0.0;
	vec3 sunVisibility = vec3(1.0);
	vec3 ambientVisibility = vec3(1.0);
	if (submerged) {
		sunVisibility = sunlightThroughWater(columnDepth, sunDir.y, sediment) * texture(uCaustics, uv).r;
		ambientVisibility = beerLambert(waterExtinction(sediment), columnDepth);
	}

	float nDotL = max(dot(normal, sunDir), 0.0);
	float nDotV = max(dot(normal, viewDir), 1e-3);
	float f0 = mix(DRY_F0, WET_F0, surface.wetness);
	float surfaceFresnel = fresnelSchlickScalar(nDotV, f0);

	vec3 sunLight = sunIlluminance * sunVisibility * shadow;
	vec3 diffuse = surface.albedo / PBR_PI * sunLight * nDotL * (1.0 - surfaceFresnel);
	// atmoShIrradiance already returns irradiance / pi, so it is applied without a further division.
	vec3 skyAmbient = surface.albedo * atmoShIrradiance(normal) * ambientOcclusion * ambientVisibility;
	// Warm light bounced from the sunlit sand around: lifts shadows towards warm tones as in the reference.
	vec3 groundBounce = surface.albedo * sunIlluminance * 0.05 * vec3(1.0, 0.78, 0.58) * mix(0.6, 1.0, ambientOcclusion) * ambientVisibility;
	vec3 ambient = skyAmbient + groundBounce;
	vec3 sunSpecular = sunLight * specularGgx(normal, viewDir, sunDir, surface.roughness, f0);

	vec3 reflected = reflect(-viewDir, normal);
	reflected.y = abs(reflected.y);
	float reflectionFade = 1.0 - smoothstep(FILM_MAX_DEPTH, FILM_MAX_DEPTH * 3.0, columnDepth);
	float reflectionWeight = fresnelSchlickRoughness(nDotV, f0, surface.roughness) * surface.wetness * reflectionFade;
	vec3 skyReflection = atmoSkyRadiance(reflected) * reflectionWeight * mix(0.4, 1.0, ambientOcclusion);

	float sparkle = sandSparkle(worldPos.xz, viewDir, sunDir, normal, footprint) * surface.sparkleMask;
	vec3 sparkleLight = sunLight * sparkle * 0.02 * nDotL;

	vec3 color = diffuse + ambient + sunSpecular + skyReflection + sparkleLight;

	if (cameraIsUnderwater()) {
		color = applyUnderwaterFog(color, viewDistance, atmoShIrradiance(vec3(0.0, 1.0, 0.0)));
	} else {
		vec3 inscatter;
		vec3 transmittance;
		atmoAerial(gl_FragCoord.xy * G.screen.zw, viewDistance, inscatter, transmittance);
		color = color * transmittance + inscatter;
	}

	outColor = vec4(color, 1.0);
}
