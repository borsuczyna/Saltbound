// Terrain fragment shader: layered procedural sand (see sand_material.glsl), heightfield
// sun shadows, underwater light transport and aerial perspective. Outputs HDR linear radiance.
#version 450

#include "terrain_common.glsl"
#include "terrain_shadow.glsl"
#include "handful.glsl"
#include "path_trace.glsl"
#include "terrain_lighting.glsl"
#include "sand_material.glsl"
#include "pbr.glsl"
#include "underwater.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 0) out vec4 outColor;

const float DRY_F0 = 0.04;
const float WET_F0 = 0.02;
const float FILM_MAX_DEPTH = 0.03;

vec3 debugView(int mode, SandField field, float sediment, vec3 normal) {
	if (mode == 1) {
		return vec3(field.moisture);
	}
	if (mode == 2) {
		return vec3(clamp(field.waterDepth * 4.0, 0.0, 1.0));
	}
	if (mode == 3) {
		return vec3(field.disturbance, clamp(sediment * 50.0, 0.0, 1.0), 0.0);
	}

	return normal * 0.5 + 0.5;
}

// Oren-Nayar style diffuse: rough sand flattens and brightens towards grazing / backscatter.
float roughDiffuse(vec3 normal, vec3 viewDir, vec3 sunDir) {
	const float SIGMA_SQUARED = 0.3;
	float nDotL = max(dot(normal, sunDir), 0.0);
	float nDotV = max(dot(normal, viewDir), 1e-3);
	float a = 1.0 - 0.5 * SIGMA_SQUARED / (SIGMA_SQUARED + 0.33);
	float b = 0.45 * SIGMA_SQUARED / (SIGMA_SQUARED + 0.09);
	vec3 lightPerp = normalize(sunDir - normal * nDotL + 1e-5);
	vec3 viewPerp = normalize(viewDir - normal * nDotV + 1e-5);
	float azimuth = max(dot(lightPerp, viewPerp), 0.0);
	float sinAlpha = sqrt(max(1.0 - min(nDotL, nDotV) * min(nDotL, nDotV), 0.0));
	float tanBeta = sqrt(max(1.0 - max(nDotL, nDotV) * max(nDotL, nDotV), 0.0)) / max(max(nDotL, nDotV), 1e-3);

	return nDotL * (a + b * azimuth * sinAlpha * tanBeta);
}

// ==== INDIRECT LIGHT BLOCK ====================================================
// Diffuse indirect light comes from the terrain irradiance cache (shaders/lighting/terrain_lighting.glsl).
vec3 sandIndirectLight(vec3 worldPos, vec3 normal, vec3 albedo, float ambientOcclusion, vec3 sunIlluminance, vec3 ambientVisibility) {
	return terrainIndirect(worldPos, normal, albedo, ambientOcclusion) * ambientVisibility;
}
// ==== END INDIRECT LIGHT BLOCK ================================================

void main() {
	vec3 worldPos = inWorldPos;
	vec3 viewVector = G.camPos.xyz - worldPos;
	float viewDistance = length(viewVector);
	vec3 viewDir = viewVector / max(viewDistance, 1e-4);
	float footprint = length(fwidth(worldPos));
	// Grazing views stretch pixels along depth: individually modelled grains use the geometric mean.
	float footprintX = length(dFdx(worldPos));
	float footprintY = length(dFdy(worldPos));
	float fineFootprint = sqrt(min(footprintX, footprintY) * max(footprintX, footprintY));

	vec2 uv = worldToUv(worldPos.xz);
	float sediment = texture(uS, uv).r;

	SandField field = sampleSandField(worldPos.xz);
	SandSurface surface = buildSandSurface(field, worldPos.xz, footprint, fineFootprint);
	vec3 normal = surface.normal;

	int debugMode = int(G.misc.x + 0.5);
	if (debugMode >= 1 && debugMode <= 4) {
		outColor = vec4(debugView(debugMode, field, sediment, normal), 1.0);
		return;
	}

	vec3 sunDir = normalize(G.sunDir.xyz);
	vec3 sunIlluminance = atmoSunIlluminanceAtGround(sunDir.y);
	float shadow = terrainSunShadow(worldPos, normalize(heightfieldNormal(worldPos.xz)));
	shadow *= scoopVisibility(worldPos, sunDir) * ptRockVisibility(worldPos, sunDir);
	float ambientOcclusion = terrainAmbientOcclusion(worldPos, normal) * surface.occlusion;

	// Water column above the sand: attenuates and focuses the light.
	float columnDepth = field.waterDepth;
	bool submerged = columnDepth > MIN_WATER_DEPTH;
	vec3 sunVisibility = vec3(1.0);
	vec3 ambientVisibility = vec3(1.0);
	if (submerged) {
		sunVisibility = sunlightThroughWater(columnDepth, sunDir.y, sediment) * texture(uCaustics, uv).r;
		ambientVisibility = beerLambert(waterExtinction(sediment), columnDepth);
	}

	float nDotV = max(dot(normal, viewDir), 1e-3);
	float f0 = mix(DRY_F0, WET_F0, surface.wetness);
	float surfaceFresnel = fresnelSchlickScalar(nDotV, f0);

	vec3 sunLight = sunIlluminance * sunVisibility * shadow;
	float diffuseTerm = roughDiffuse(normal, viewDir, sunDir) * surface.occlusion;
	vec3 diffuse = surface.albedo / PBR_PI * sunLight * diffuseTerm * (1.0 - surfaceFresnel);
	vec3 ambient = sandIndirectLight(worldPos, normal, surface.albedo, ambientOcclusion, sunIlluminance, ambientVisibility);

	// Raster primary, stochastic diffuse secondary paths near the camera.
	// Keep the cached solution for the distant beach and submerged bed.
	float traceWeight = ptEnabled() && !submerged ? 1.0 - smoothstep(13.0, 23.0, viewDistance) : 0.0;
	if (traceWeight > 0.0) {
		vec3 baseNormal = normalize(vec3(-field.baseSlope.x, 1.0, -field.baseSlope.y));
		vec3 gi = ptDiffuse(worldPos, baseNormal, 0.0);
		ambient = mix(ambient, gi * surface.albedo * surface.occlusion * (1.0-surfaceFresnel), traceWeight);
	}

	// Specular: the glossy film sees the smooth normal, grains show through where it is thin.
	vec3 specularNormal = normalize(mix(normal, surface.specularNormal, surface.filmWeight));
	vec3 sunSpecular = sunLight * specularGgx(specularNormal, viewDir, sunDir, surface.roughness, f0);
	sunSpecular *= 1.0 - smoothstep(0.0012, 0.01, columnDepth);

	vec3 reflected = reflect(-viewDir, specularNormal);
	reflected.y = abs(reflected.y);
	float specularNDotV = max(dot(specularNormal, viewDir), 1e-3);
	float reflectionFade = 1.0 - smoothstep(FILM_MAX_DEPTH, FILM_MAX_DEPTH * 3.0, columnDepth);
	float reflectionWeight = fresnelSchlickRoughness(specularNDotV, f0, surface.roughness) * surface.wetness * reflectionFade;
	vec3 environment = atmoSkyRadiance(reflected);
	if (traceWeight > 0.0 && surface.filmWeight > 0.02) {
		vec3 gloss = normalize(mix(reflect(-viewDir,specularNormal),
				ptCosine(specularNormal,ptRandom(4.0)),surface.roughness*surface.roughness));
		vec3 traced = ptRadiance(worldPos + specularNormal*0.018,gloss,true,5.0);
		environment = mix(environment,traced,traceWeight*surface.filmWeight);
	}
	vec3 skyReflection = environment * reflectionWeight * mix(0.4, 1.0, ambientOcclusion);

	float nDotL = max(dot(normal, sunDir), 0.0);
	vec3 sparkleLight = sunLight * sandGlint(surface, viewDir, sunDir) * 0.02 * nDotL;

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
