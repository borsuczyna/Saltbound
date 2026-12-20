// Horizon-based integration of the cosine-weighted hemisphere over a heightfield.
//
// The hemisphere is cut into vertical slices through world up. Within a slice side, directions
// are parameterised by theta, the angle from the zenith (0 = up, pi/2 = horizontal, up to pi
// below the horizon). With gamma the angle of the slice-projected normal from the zenith, the
// projected solid angle of an arc [a, b] is (Jimenez et al. 2016, GTAO)
//     integral cos(theta - gamma) sin(theta) dtheta
//         = 1/4 (cos(2a - gamma) - cos(2b - gamma)) + 1/2 (b - a) sin(gamma),
// which sums to 1 over all slices and both sides of an unoccluded hemisphere.
//
// Marching outwards, every sample that rises above the current horizon occludes the arc between
// its elevation and the old horizon, and that arc receives the sample's outgoing radiance: a
// visibility bitmask with infinite thickness, which is exact for a heightfield.
#ifndef GI_HORIZON_GLSL
#define GI_HORIZON_GLSL

#include "gi_common.glsl"

const float GI_HALF_PI = 1.57079633;

float giArcWeight(float fromAngle, float toAngle, float gamma) {
	float bands = cos(2.0 * fromAngle - gamma) - cos(2.0 * toAngle - gamma);

	return max(0.25 * bands + 0.5 * (toAngle - fromAngle) * sin(gamma), 0.0);
}

// Accumulated result of all slice sides, in projected solid angle units.
struct GiGather {
	float skyWeight;          // visible sky
	float openSkyWeight;      // sky an unoccluded plane with the same normal would see
	float totalWeight;        // whole cosine lobe
	vec3 terrainRadiance;     // radiance * weight of occluding terrain and distant ground
	vec3 bentDirection;       // weight-scaled mean direction of the visible sky
};

GiGather giGatherEmpty() {
	return GiGather(0.0, 0.0, 0.0, vec3(0.0), vec3(0.0));
}

// Direction in the slice plane at angle theta from the zenith towards `side`.
vec3 giSliceDirection(vec2 side, float theta) {
	float horizontal = sin(theta);

	return vec3(side.x * horizontal, cos(theta), side.y * horizontal);
}

// Closes one slice side after its march: everything above the horizon is open. The part of it
// below the horizontal plane looks past the march radius at distant terrain (`farRadiance`).
void giCloseSide(inout GiGather gather, vec2 side, float horizon, float lobeEnd, float gamma, float projectedLength, vec3 farRadiance) {
	float skyEnd = min(horizon, GI_HALF_PI);
	float skyWeight = giArcWeight(0.0, skyEnd, gamma) * projectedLength;
	float farWeight = giArcWeight(skyEnd, horizon, gamma) * projectedLength;
	float openSkyWeight = giArcWeight(0.0, min(lobeEnd, GI_HALF_PI), gamma) * projectedLength;

	gather.skyWeight += skyWeight;
	gather.openSkyWeight += openSkyWeight;
	gather.terrainRadiance += farRadiance * farWeight;
	gather.bentDirection += giSliceDirection(side, 0.5 * skyEnd) * skyWeight;
}

#endif
