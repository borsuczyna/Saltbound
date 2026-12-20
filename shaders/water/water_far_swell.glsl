// Open-ocean swell outside the simulation domain: the same sea as the solver's rim (seaAt in
// sea_sample.glsl, swash's sea_at) evaluated for the drawn moment, so crests run continuously from
// the horizon into the simulated surface. Out where the sea deepens the swell is longer, lower and
// rounder; harmonics that the footprint cannot hold fade out and their slope variance goes to the
// glitter roughness instead of aliasing.
// Include after water_common.glsl. Usable from the vertex and fragment stages.
#ifndef WATER_FAR_SWELL_GLSL
#define WATER_FAR_SWELL_GLSL

#include "sea_sample.glsl"

const float FAR_SWELL_FADE_START = 1500.0;     // vertex displacement fade (m from the camera)
const float FAR_SWELL_FADE_END = 6000.0;
// Footprint of a vertex of the polar grid, in metres per metre of distance.
const float FAR_SWELL_VERTEX_FOOTPRINT = 0.012;

// Surface elevation (m) for the water mesh vertices.
float farSwellHeight(vec2 xz, float distanceToCamera) {
	float fade = 1.0 - smoothstep(FAR_SWELL_FADE_START, FAR_SWELL_FADE_END, distanceToCamera);
	return seaAt(SWELL_DRAWN, xz, distanceToCamera * FAR_SWELL_VERTEX_FOOTPRINT).height * fade;
}

// Surface slope (dh/dx, dh/dz) for shading. pixelStepX / pixelStepY are the world-space footprint
// derivatives of the fragment.
vec2 farSwellSlope(vec2 xz, vec2 pixelStepX, vec2 pixelStepY, float weight, inout float unresolvedVariance) {
	if (weight <= 0.0) {
		return vec2(0.0);
	}

	float footprint = max(length(pixelStepX), length(pixelStepY));
	SeaSample sea = seaAt(SWELL_DRAWN, xz, footprint);
	unresolvedVariance += sea.lost * weight * weight;
	return sea.slope * weight;
}

#endif
