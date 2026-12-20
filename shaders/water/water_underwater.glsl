// Underwater volume colour shared by the water surface (seen from below) and the sky pass:
// the fog every view ray converges to when it never hits geometry.
// Include after water_refraction.glsl (needs waterSubsurfaceLight).
#ifndef WATER_UNDERWATER_GLSL
#define WATER_UNDERWATER_GLSL

#include "water_refraction.glsl"

// Underwater fog colour: scattered light fading with the camera depth.
vec3 waterUnderwaterFogColor() {
	float cameraDepth = max(-G.camPos.y, 0.0);
	vec3 light = waterSubsurfaceLight() * exp(-WATER_ABSORPTION * cameraDepth * 0.6);
	return WATER_SCATTER_ALBEDO * light * 1.6;
}

// Background for rays that leave the scene without hitting anything while the camera is underwater.
vec3 waterUnderwaterBackground(vec3 viewDirection) {
	float verticalFactor = smoothstep(-0.9, -0.05, viewDirection.y);
	return waterUnderwaterFogColor() * mix(0.6, 1.0, verticalFactor);
}

#endif
