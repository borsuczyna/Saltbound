// Underwater light transport: Beer-Lambert absorption through the water column
// and camera-in-water fog. Units: meters, 1/m.
#ifndef UNDERWATER_GLSL
#define UNDERWATER_GLSL

#include "terrain_common.glsl"

const vec3 WATER_ABSORPTION = vec3(0.45, 0.07, 0.04);
const vec3 WATER_SCATTER_COLOR = vec3(0.02, 0.09, 0.10);
const float SEDIMENT_TURBIDITY = 40.0;     // extra extinction per metre of suspended sand
const float MIN_WATER_DEPTH = 0.002;

// Extinction coefficient (1/m) including sediment turbidity.
vec3 waterExtinction(float suspendedSediment) {
	return WATER_ABSORPTION + vec3(suspendedSediment * SEDIMENT_TURBIDITY);
}

vec3 beerLambert(vec3 extinction, float pathLength) {
	return exp(-extinction * max(pathLength, 0.0));
}

// Vertical water column above the sand: the sea (below level 0) or the sim water layer.
float waterColumnDepth(float surfaceHeight, float waterDepth) {
	return max(max(-surfaceHeight, 0.0), waterDepth);
}

// Transmittance of sunlight from the water surface down to the sand along the sun ray.
vec3 sunlightThroughWater(float columnDepth, float sunY, float suspendedSediment) {
	float slantPath = columnDepth / max(sunY, 0.15);

	return beerLambert(waterExtinction(suspendedSediment), slantPath);
}

// Camera underwater: attenuate surface colour and add in-scattered light.
vec3 applyUnderwaterFog(vec3 color, float viewDistance, vec3 ambientLight) {
	vec3 transmittance = beerLambert(WATER_ABSORPTION + vec3(0.02), viewDistance);
	vec3 inscatter = WATER_SCATTER_COLOR * ambientLight * (vec3(1.0) - transmittance);

	return color * transmittance + inscatter;
}

bool cameraIsUnderwater() {
	return G.sea.y > 0.5;
}

#endif
