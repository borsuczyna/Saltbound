// Water shading: surface seen from above (reflection + refraction + foam) and from below (Snell's window).
// Include after water_surface.glsl, water_reflection.glsl and water_refraction.glsl.
#ifndef WATER_SHADING_GLSL
#define WATER_SHADING_GLSL

#include "water_surface.glsl"
#include "sun_shadow.glsl"
#include "sand_particles.glsl"
#include "path_trace.glsl"
#include "water_reflection.glsl"
#include "water_refraction.glsl"
#include "water_underwater.glsl"
#include "water_foam.glsl"
#include "water_crest.glsl"

// Share of the light scattered by the milky veil that leaves the water towards the viewer.
const float WATER_VEIL_SCATTER_WEIGHT = 0.6;
const float WATER_VEIL_DENSITY = 1.5;           // in-scatter growth per unit aeration
// Light leaving the veil has crossed some water, so it is milky turquoise rather than foam white.
const vec3 WATER_VEIL_TINT = vec3(0.80, 0.97, 0.95);
const float WATER_VEIL_BED_EXTINCTION = 2.4;    // the veil hides the bed, but stays translucent
const float WATER_CONTACT_LINE_DARKENING = 0.45;

struct WaterSurfaceInput {
	vec3 position;
	vec3 normal;
	vec3 viewDir;           // from surface towards the camera
	vec2 screenUV;
	vec2 simUV;
	float simWeight;
	float depth;            // sim water depth (large outside the domain)
	float distanceToCamera;
	WaterFoam foam;
	vec2 pixel;
};

// Reflection of the sky with the screen-space trace layered on top.
vec3 waterReflectedRadiance(WaterSurfaceInput surface) {
	vec3 reflected = reflect(-surface.viewDir, surface.normal);
	// Trace the actual reflection direction (including downward rays on
	// waves). Skip the emitting water interface on the first segment.
	if (glossyEnabled() && surface.distanceToCamera < 32.0) {
		vec3 hitLight = ptRadiance(surface.position + surface.normal*0.018,reflected,false,2.0);
		float fade = smoothstep(23.0,32.0,surface.distanceToCamera);
		return mix(hitLight,ptSky(reflected),fade);
	}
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
	vec3 glitter = waterSunGlitter(surface.normal, surface.viewDir, alpha)
			* sandParticleSunVisibility(surface.position, G.sunDir.xyz) * ptRockVisibility(surface.position, G.sunDir.xyz)
			* sunShadowPlants(surface.position, surface.normal);

	float transmission = 1.0 - fresnel;
	bedTerm = refraction.bedColor * transmission;

	vec3 color = refraction.inScatter * transmission + reflection * fresnel + glitter;
	// Bubbles scatter skylight and diffuse sunlight over a broad lobe.
	vec3 foamNormal = normalize(mix(surface.normal, vec3(0.0, 1.0, 0.0), 0.45));
	vec3 foamColor = waterFoamColor(foamNormal);

	// Milky veil: air in the water column hides the bed and scatters light back up, as a soft volume.
	float aeration = surface.foam.aeration;
	float veilScattering = 1.0 - exp(-WATER_VEIL_DENSITY * aeration);
	bedTerm *= exp(-WATER_VEIL_BED_EXTINCTION * aeration);
	color += foamColor * WATER_VEIL_TINT * (WATER_VEIL_SCATTER_WEIGHT * veilScattering * transmission);

	// Thin crests glow when the sun is behind them.
	color += waterCrestGlow(surface.position, surface.simUV, surface.normal, surface.viewDir, surface.simWeight,
			surface.distanceToCamera) * transmission * (1.0 - veilScattering);

	float foamMask = surface.foam.coverage;
	vec3 nonBed = mix(color, foamColor, foamMask);
	bedTerm *= 1.0 - foamMask;

	// Dark meniscus just inside an advancing contact line.
	float darkening = 1.0 - WATER_CONTACT_LINE_DARKENING * surface.foam.contactLine * (1.0 - foamMask);
	bedTerm *= darkening;
	return nonBed * darkening;
}

// Unpolarised Fresnel reflectance for light travelling from water (n = 1.333) towards air.
// Reaches exactly 1 at and beyond the critical angle, so total internal reflection fades in smoothly.
float waterFresnelFromBelow(float cosIncident) {
	float sinIncident = sqrt(max(1.0 - cosIncident * cosIncident, 0.0));
	float sinTransmitted = WATER_IOR * sinIncident;
	if (sinTransmitted >= 1.0) {
		return 1.0;
	}

	float cosTransmitted = sqrt(1.0 - sinTransmitted * sinTransmitted);
	float perpendicular = (WATER_IOR * cosIncident - cosTransmitted) / (WATER_IOR * cosIncident + cosTransmitted);
	float parallel = (cosIncident - WATER_IOR * cosTransmitted) / (cosIncident + WATER_IOR * cosTransmitted);
	return 0.5 * (perpendicular * perpendicular + parallel * parallel);
}

// Surface seen from below: refracted sky inside Snell's window, a mirror of the underwater
// scene (in-scattered fog, brighter towards the horizon) outside it, joined by the exact Fresnel curve.
vec3 waterShadeFromBelow(WaterSurfaceInput surface) {
	vec3 incident = -surface.viewDir;
	vec3 downNormal = -surface.normal;
	vec3 fogColor = waterUnderwaterFogColor();

	float cosIncident = clamp(dot(downNormal, surface.viewDir), 0.0, 1.0);
	float reflectance = waterFresnelFromBelow(cosIncident);

	// Mirror: rays that bounce back down see the water column; near-horizontal ones see far, brighter water.
	vec3 mirrorDir = reflect(incident, downNormal);
	float horizonGlow = smoothstep(-0.95, -0.02, mirrorDir.y);
	float shimmer = 0.88 + 0.24 * waterValueNoise(surface.position.xz * 0.9 + vec2(G.camPos.w * 0.15));
	vec3 mirror = fogColor * mix(0.55, 1.55, horizonGlow) * shimmer;

	vec3 color = mirror;
	vec3 refractedDir = refract(incident, downNormal, WATER_IOR);
	if (dot(refractedDir, refractedDir) > 0.0) {
		vec3 skyDir = normalize(refractedDir);
		vec3 sky = atmoSkyRadiance(skyDir) + atmoSunDisk(skyDir);
		sky *= exp(-WATER_ABSORPTION * min(surface.distanceToCamera, 40.0) * 0.5);
		color = mix(sky, mirror, reflectance);
	}

	// Far away the surface dissolves into the water fog.
	vec3 distanceTransmittance = exp(-WATER_ABSORPTION * surface.distanceToCamera * 0.08);
	return mix(fogColor, color, distanceTransmittance);
}

#endif
