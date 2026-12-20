// Sand lighting shared by the terrain, held clumps and sand particles, so all of them are the
// same material: rough (Oren-Nayar) diffuse, cached indirect light, wet film specular and sky
// reflection, and sparse grain glints. Returns linear HDR radiance before fog / aerial perspective.
// Requires (include before this file): terrain_lighting.glsl, path_trace.glsl, sand_material.glsl, pbr.glsl.
// Callers that write the screen-space AO target pass SandShading.ambient to sceneAmbientOutput().
#ifndef SAND_SHADING_GLSL
#define SAND_SHADING_GLSL

const float DRY_F0 = 0.04;
const float WET_F0 = 0.02;
const float FILM_MAX_DEPTH = 0.03;

struct SandLighting {
	vec3 worldPos;
	vec3 viewDir;           // from the surface towards the camera
	float viewDistance;
	vec3 heightNormal;      // smooth heightfield normal under the surface (GI lookup frame)
	float shadow;           // sun visibility from geometry (heightfield, clumps, particles, rock)
	vec3 sunVisibility;     // water column transmittance * caustics (1 above water)
	vec3 ambientVisibility; // water column transmittance for sky light (1 above water)
	float columnDepth;      // water depth above the surface (m)
	bool submerged;
};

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

struct SandShading {
	vec3 color;           // total outgoing radiance
	vec3 ambient;         // indirect diffuse part (screen-space AO darkens only this)
	float skyVisibility;  // 0..1 open sky above the surface
};

SandShading shadeSand(SandSurface surface, SandLighting lighting) {
	vec3 normal = surface.normal;
	vec3 viewDir = lighting.viewDir;
	vec3 sunDir = normalize(G.sunDir.xyz);
	vec3 sunIlluminance = atmoSunIlluminanceAtGround(sunDir.y);

	float nDotV = max(dot(normal, viewDir), 1e-3);
	float f0 = mix(DRY_F0, WET_F0, surface.wetness);
	float surfaceFresnel = fresnelSchlickScalar(nDotV, f0);

	vec3 sunLight = sunIlluminance * lighting.sunVisibility * lighting.shadow;
	float diffuseTerm = roughDiffuse(normal, viewDir, sunDir) * surface.occlusion;
	vec3 diffuse = surface.albedo / PBR_PI * sunLight * diffuseTerm * (1.0 - surfaceFresnel);
	// Diffuse indirect light: heightfield GI (shaders/lighting/terrain_lighting.glsl).
	float skyVisibility;
	vec3 ambient = terrainIndirect(lighting.worldPos, normal, lighting.heightNormal, surface.albedo, surface.occlusion, skyVisibility);
	ambient *= lighting.ambientVisibility;

	float traceWeight = glossyEnabled() && !lighting.submerged ? 1.0 - smoothstep(13.0, 23.0, lighting.viewDistance) : 0.0;

	// Specular: the glossy film sees the smooth normal, grains show through where it is thin.
	vec3 specularNormal = normalize(mix(normal, surface.specularNormal, surface.filmWeight));
	vec3 sunSpecular = sunLight * specularGgx(specularNormal, viewDir, sunDir, surface.roughness, f0);
	sunSpecular *= 1.0 - smoothstep(0.0012, 0.01, lighting.columnDepth);

	vec3 reflected = reflect(-viewDir, specularNormal);
	reflected.y = abs(reflected.y);
	float specularNDotV = max(dot(specularNormal, viewDir), 1e-3);
	float reflectionFade = 1.0 - smoothstep(FILM_MAX_DEPTH, FILM_MAX_DEPTH * 3.0, lighting.columnDepth);
	float reflectionWeight = fresnelSchlickRoughness(specularNDotV, f0, surface.roughness) * surface.wetness * reflectionFade;
	vec3 environment = atmoSkyRadiance(reflected);
	if (traceWeight > 0.0 && surface.filmWeight > 0.02) {
		vec3 gloss = normalize(mix(reflect(-viewDir, specularNormal),
				ptCosine(specularNormal, ptRandom(4.0)), surface.roughness * surface.roughness));
		vec3 traced = ptRadiance(lighting.worldPos + specularNormal * 0.018, gloss, true, 5.0);
		environment = mix(environment, traced, traceWeight * surface.filmWeight);
	}
	vec3 skyReflection = environment * reflectionWeight * mix(0.4, 1.0, skyVisibility);

	float nDotL = max(dot(normal, sunDir), 0.0);
	vec3 sparkleLight = sunLight * sandGlint(surface, viewDir, sunDir) * 0.02 * nDotL;

	SandShading shading;
	shading.color = diffuse + ambient + sunSpecular + skyReflection + sparkleLight;
	shading.ambient = ambient;
	shading.skyVisibility = skyVisibility;

	return shading;
}

#endif
