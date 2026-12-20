// Water refraction helpers: depth-aware refracted scene sampling, Beer-Lambert absorption, in-scatter, turbidity.
// Include after water_common.glsl.
#ifndef WATER_REFRACTION_GLSL
#define WATER_REFRACTION_GLSL

#include "water_common.glsl"
#include "gi_lookup.glsl"

const float WATER_OPEN_OCEAN_DEPTH = 40.0;     // assumed depth when the opaque pass shows no geometry below

struct WaterRefraction {
	vec3 bedColor;          // scene colour seen through the water, already absorbed
	vec3 inScatter;         // light scattered towards the eye inside the water column
	float pathLength;       // metres travelled under water along the refracted ray
	float bedVisibility;    // 0 open ocean, 1 solid bed visible
};

// Extra extinction (1/m) from sand stirred up where fast water meets a shallow bed (foam.z,
// surf_foam.comp), denser the thinner the water it is mixed into.
float waterTurbidity(vec2 uv, float depth) {
	float stirred = simFoam(uv).z;
	return clamp(stirred * 2.5 / max(sqrt(max(depth, 0.02)), 0.3), 0.0, 4.0);
}

vec3 waterExtinction(float turbidity) {
	return WATER_ABSORPTION + turbidity * vec3(1.0, 0.9, 0.8);
}

// Ambient + sun light available just below the surface (radiance-equivalent, Lambert-divided).
vec3 waterSubsurfaceLight() {
	vec3 sunIlluminance = atmoSunIlluminanceAtGround(G.sunDir.y);
	vec3 skyLight = atmoShIrradiance(vec3(0.0, 1.0, 0.0));
	return sunIlluminance * (max(G.sunDir.y, 0.0) / WATER_PI) * 0.6 + skyLight;
}

vec3 waterScatterColor(float turbidity) {
	return mix(WATER_SCATTER_ALBEDO, WATER_SEDIMENT_SCATTER, 0.85 * smoothstep(0.3, 2.5, turbidity));
}

vec3 waterInScatter(float pathLength, float turbidity, vec3 light) {
	vec3 extinction = waterExtinction(turbidity);
	float meanExtinction = (extinction.r + extinction.g + extinction.b) * (1.0 / 3.0);
	float amount = 1.0 - exp(-max(meanExtinction, 0.15) * pathLength * 0.9);
	return waterScatterColor(turbidity) * light * amount;
}

// Refracted screen uv, falling back to the straight view uv when the offset hits nearer geometry.
vec2 waterRefractedUV(vec3 position, vec3 refractedDir, float travelDistance, vec2 screenUV) {
	float deviceDepth;
	vec2 offsetUV = waterProjectToScreen(position + refractedDir * travelDistance, deviceDepth);
	offsetUV = clamp(offsetUV, vec2(0.002), vec2(0.998));

	float sampledDepth = textureLod(uSceneDepth, offsetUV, 0.0).r;
	if (sampledDepth >= 0.99999) return screenUV;

	vec3 sampledWorld = waterWorldFromDepth(offsetUV, sampledDepth);
	float surfaceDistance = distance(position, G.camPos.xyz);
	float sampledDistance = distance(sampledWorld, G.camPos.xyz);
	// A shoreline bank or a scoop held above water cannot form the refracted bed.
	if (sampledDistance < surfaceDistance || sampledWorld.y > position.y + 0.01) return screenUV;

	float edgeFade = smoothstep(0.0, 0.06, min(min(offsetUV.x, 1.0 - offsetUV.x), min(offsetUV.y, 1.0 - offsetUV.y)));
	return mix(screenUV, offsetUV, edgeFade);
}

WaterRefraction waterRefract(vec3 position, vec3 normal, vec3 viewDir, vec2 screenUV, vec2 simUV, float simDepth, bool insideSim) {
	WaterRefraction result;
	vec3 refractedDir = refract(-viewDir, normal, 1.0 / WATER_IOR);
	refractedDir.y = min(refractedDir.y, -0.05);
	refractedDir = normalize(refractedDir);

	float turbidity = insideSim ? waterTurbidity(simUV, simDepth) : 0.0;
	float sceneDepth = textureLod(uSceneDepth, screenUV, 0.0).r;
	bool hasBed = sceneDepth < 0.99999;
	vec3 light = waterSubsurfaceLight();
	if (insideSim && giEnabled()) {
		// Occluded sky and light bounced off the surrounding beach, in place of the open-sky SH.
		vec3 up = vec3(0.0, 1.0, 0.0);
		vec3 sheltered = giIrradiance(giSample(position), up, up);
		light += (sheltered - atmoShIrradiance(up)) * exp(-max(simDepth, 0.0));
	}

	result.bedColor = vec3(0.0);
	result.bedVisibility = 0.0;
	result.pathLength = WATER_OPEN_OCEAN_DEPTH / -refractedDir.y;

	if (hasBed) {
		vec3 bedWorld = waterWorldFromDepth(screenUV, sceneDepth);
		// Intersect the refracted ray with the local bottom plane. A grazing
		// camera ray can be metres long even in a few centimetres of water.
		float column = insideSim ? simDepth : max(position.y - bedWorld.y, 0.0);
		float travel = min(distance(bedWorld, position), column / -refractedDir.y);
		vec2 refractedUV = waterRefractedUV(position, refractedDir, travel, screenUV);

		float refractedDepth = textureLod(uSceneDepth, refractedUV, 0.0).r;
		if (refractedDepth < 0.99999) bedWorld = waterWorldFromDepth(refractedUV, refractedDepth);

		float verticalDepth = max(position.y - bedWorld.y, 0.0);
		result.pathLength = verticalDepth / -refractedDir.y;
		result.bedVisibility = 1.0;

		vec3 bedRadiance = textureLod(uSceneColor, refractedUV, 0.0).rgb;
		result.bedColor = bedRadiance * exp(-waterExtinction(turbidity) * result.pathLength);
	}

	result.inScatter = waterInScatter(result.pathLength, turbidity, light);
	return result;
}

#endif
