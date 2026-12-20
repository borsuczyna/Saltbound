// Water shading: surface seen from above (reflection + refraction + foam) and from below (Snell's window).
// Include after water_surface.glsl, water_reflection.glsl and water_refraction.glsl.
#ifndef WATER_SHADING_GLSL
#define WATER_SHADING_GLSL

#include "water_surface.glsl"
#include "water_reflection.glsl"
#include "water_refraction.glsl"

struct WaterSurfaceInput {
	vec3 position;
	vec3 normal;
	vec3 viewDir;           // from surface towards the camera
	vec2 screenUV;
	vec2 simUV;
	float simWeight;
	float depth;            // sim water depth (large outside the domain)
	float distanceToCamera;
	float foam;
	vec2 pixel;
};

// Reflection of the sky with the screen-space trace layered on top.
vec3 waterReflectedRadiance(WaterSurfaceInput surface) {
	vec3 reflected = reflect(-surface.viewDir, surface.normal);
	reflected.y = max(reflected.y, 0.02);
	reflected = normalize(reflected);

	vec3 radiance = atmoSkyRadiance(reflected);
	float jitter = waterHash(surface.pixel + G.sea.w);
	vec4 traced = waterScreenSpaceReflection(surface.position, reflected, jitter);
	return mix(radiance, traced.rgb, traced.a);
}

// Colour of the water surface seen from above, before blending with the scene at the shoreline.
vec3 waterShadeFromAbove(WaterSurfaceInput surface, out vec3 bedTerm) {
	float normalDotView = max(dot(surface.normal, surface.viewDir), 1e-3);
	float fresnel = waterFresnel(normalDotView);

	bool insideSim = surface.simWeight > 0.0;
	WaterRefraction refraction = waterRefract(surface.position, surface.normal, surface.viewDir,
		surface.screenUV, surface.simUV, surface.depth, insideSim);

	vec3 reflection = waterReflectedRadiance(surface);
	float alpha = waterGlitterRoughness(surface.distanceToCamera, surface.depth);
	vec3 glitter = waterSunGlitter(surface.normal, surface.viewDir, alpha);

	float transmission = 1.0 - fresnel;
	bedTerm = refraction.bedColor * transmission;

	vec3 color = refraction.inScatter * transmission + reflection * fresnel + glitter;
	float foamMask = surface.foam;
	vec3 foamColor = waterFoamColor(surface.normal);

	vec3 nonBed = mix(color, foamColor, foamMask);
	bedTerm *= 1.0 - foamMask;
	return nonBed;
}

// Underwater fog colour: scattered light fading with the camera depth.
vec3 waterUnderwaterFogColor() {
	float cameraDepth = max(-G.camPos.y, 0.0);
	vec3 light = waterSubsurfaceLight() * exp(-WATER_ABSORPTION * cameraDepth * 0.6);
	return WATER_SCATTER_ALBEDO * light * 1.6;
}

// Surface seen from below: refracted sky inside Snell's window, total internal reflection outside it.
vec3 waterShadeFromBelow(WaterSurfaceInput surface) {
	vec3 incident = -surface.viewDir;
	vec3 downNormal = -surface.normal;
	vec3 refractedDir = refract(incident, downNormal, WATER_IOR);
	vec3 fogColor = waterUnderwaterFogColor();

	float cosIncident = max(dot(downNormal, -incident), 0.0);
	float sinIncident = sqrt(max(1.0 - cosIncident * cosIncident, 0.0));
	float criticalSin = 1.0 / WATER_IOR;

	vec3 color = fogColor;
	if (dot(refractedDir, refractedDir) > 0.0) {
		float cosRefracted = max(dot(normalize(refractedDir), surface.normal), 0.0);
		float fresnel = waterFresnel(cosRefracted);
		vec3 sky = atmoSkyRadiance(normalize(refractedDir)) + atmoSunDisk(normalize(refractedDir));
		sky *= exp(-WATER_ABSORPTION * surface.distanceToCamera * 0.5);
		color = mix(sky, fogColor, fresnel);
	}

	float rimAngle = (sinIncident - criticalSin) * 18.0;
	float rim = exp(-rimAngle * rimAngle) * 0.5;
	color += atmoSkyRadiance(vec3(0.0, 0.05, 1.0)) * rim * 0.35 * length(fogColor);

	vec3 distanceTransmittance = exp(-WATER_ABSORPTION * surface.distanceToCamera * 0.25);
	return mix(fogColor, color, distanceTransmittance);
}

#endif
