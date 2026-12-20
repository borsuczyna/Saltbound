// Rendering of the sand detail window: pixel-footprint filtered detail heights and slopes, the
// edited-surface state (relief suppression, fresh moisture, cavity occlusion) and the short sun
// shadow march over the detail heights that makes footprints and cut walls self-shadow.
//
// Everything fades to the coarse terrain with detailWeight() at the window edge, so outside the
// window these functions cost one weight test.
// Requires: sand_detail_editing.glsl (included), sand_field.glsl for applySandDetailToField().
#ifndef SAND_DETAIL_SURFACE_GLSL
#define SAND_DETAIL_SURFACE_GLSL

#include "sand_detail_editing.glsl"

// Edited surfaces (any aux channel above this) lose the procedural ripple relief.
const float EDITED_AUX_FULL = 0.45;
// Cavity occlusion: occlusion per metre of depth below the neighbourhood mean.
const float CAVITY_STRENGTH = 14.0;
const float CAVITY_MAX = 0.55;
// Detail shadow march: steps, first step and growth (in detail texels).
const int DETAIL_SHADOW_STEPS = 16;
const float DETAIL_SHADOW_FIRST_STEP = 0.6;
const float DETAIL_SHADOW_STEP_GROWTH = 1.2;
const float DETAIL_SHADOW_PENUMBRA_ANGLE = 0.05;
const float DETAIL_SHADOW_MIN_PENUMBRA = 0.0035;

struct SandDetailSurface {
	float weight;       // 0 outside the window, 1 inside
	vec2 slope;         // detail slope (dh/dx, dh/dz), already blended with the coarse slope
	vec2 edits;           // loose, pressed
	float relief;       // 1 = procedural ripples / pocks kept, 0 = edited surface, no relief
	float moisture;     // extra moisture of freshly exposed or pressed sand
	float occlusion;    // cavity occlusion of prints and holes (1 = open)
};

// ---- Heights -----------------------------------------------------------------------------------

// Fraction of procedural relief that survives on the (possibly edited) detail surface.
float detailReliefScale(vec4 aux) {
	float edited = max(max(aux.r, aux.g), aux.b);

	return 1.0 - smoothstep(0.05, EDITED_AUX_FULL, edited);
}

// Box-filtered sand surface height for geometry whose vertex spacing exceeds the detail texel.
// `filterRadius` must vary continuously with position (clipmap levels must agree at their seams).
float sandSurfaceHeightFiltered(vec2 worldXZ, float filterRadius) {
	if (detailWeight(worldXZ) <= 0.0 || filterRadius < 0.5 * detailTexelSize()) {
		return sandSurfaceHeight(worldXZ);
	}

	float offset = 0.5 * filterRadius;
	float sum = sandSurfaceHeight(worldXZ + vec2(-offset, -offset));
	sum += sandSurfaceHeight(worldXZ + vec2(offset, -offset));
	sum += sandSurfaceHeight(worldXZ + vec2(-offset, offset));
	sum += sandSurfaceHeight(worldXZ + vec2(offset, offset));

	return 0.25 * sum;
}

// Detail slope from central differences at least one texel (or one pixel footprint) apart.
vec2 detailSlopeFiltered(vec2 worldXZ, float footprint) {
	float offset = max(detailTexelSize(), 0.5 * footprint);
	float left = detailHeightLinear(worldXZ - vec2(offset, 0.0));
	float right = detailHeightLinear(worldXZ + vec2(offset, 0.0));
	float back = detailHeightLinear(worldXZ - vec2(0.0, offset));
	float front = detailHeightLinear(worldXZ + vec2(0.0, offset));

	return vec2(right - left, front - back) / (2.0 * offset);
}

// Darkening of points below the mean of their surroundings (print floors, hole bottoms).
float detailCavityOcclusion(vec2 worldXZ, float centerHeight, float footprint) {
	float texel = detailTexelSize();
	float radius = max(2.5 * texel, footprint);
	float sum = 0.0;
	for (int index = 0; index < 8; index++) {
		float angle = float(index) * 0.7853982 + 0.39;
		float distance = radius * (index % 2 == 0 ? 1.0 : 2.2);
		sum += detailHeightLinear(worldXZ + distance * vec2(cos(angle), sin(angle)));
	}
	float depth = max(sum / 8.0 - centerHeight, 0.0);

	return 1.0 - min(depth * CAVITY_STRENGTH, CAVITY_MAX);
}

// ---- Surface state -----------------------------------------------------------------------------

SandDetailSurface sampleSandDetailSurface(vec2 worldXZ, vec2 coarseSlope, float footprint) {
	SandDetailSurface detail;
	detail.weight = detailWeight(worldXZ);
	detail.slope = coarseSlope;
	detail.edits = vec2(0);
	detail.relief = 1.0;
	detail.moisture = 0.0;
	detail.occlusion = 1.0;
	if (detail.weight <= 0.0) {
		return detail;
	}

	detail.slope = mix(coarseSlope, detailSlopeFiltered(worldXZ, footprint), detail.weight);

	vec4 aux = sandDetailAux(worldXZ);
	detail.relief = detailReliefScale(aux);
	detail.edits = aux.bg;
	// Exposed damp sand is darker; deep digs accumulate up to saturated. Pressed sand darkens a little.
	detail.moisture = 0.75 * aux.r + 0.12 * aux.g;

	// Cavities only read where a detail texel covers a few pixels.
	float resolved = 1.0 - smoothstep(2.0 * detailTexelSize(), 6.0 * detailTexelSize(), footprint);
	if (resolved > 0.0 && sandDetailEditedAt(worldXZ)) {
		float cavity = detailCavityOcclusion(worldXZ, detailHeightLinear(worldXZ), footprint);
		detail.occlusion = mix(1.0, cavity, resolved * detail.weight);
	}

	return detail;
}

#ifdef SAND_FIELD_GLSL
// Hooks the detail state into the macro sand field before the material is built.
void applySandDetailToField(inout SandField field, SandDetailSurface detail) {
	field.baseSlope = detail.slope;
	field.loose = detail.edits.x;
	field.pressed = detail.edits.y;
	field.reliefScale *= detail.relief;     // pocks and channels
	field.rippleAmplitude *= detail.relief; // wind ripples
	field.moisture = max(field.moisture, detail.moisture);
}
#endif

// ---- Sun shadow over the detail heights ------------------------------------------------------------

// Visibility of the sun over the first ~0.6 m of the detail surface (1 lit, 0 shadowed), and the
// distance the march covered so the coarse heightfield march can continue from there.
float detailSunVisibility(vec3 worldPos, vec3 sunDirection, out float coveredDistance) {
	float texel = detailTexelSize();
	vec2 slope = detailSlopeFiltered(worldPos.xz, texel);
	vec3 normal = normalize(vec3(-slope.x, 1.0, -slope.y));
	float startHeight = detailHeightLinear(worldPos.xz);
	vec3 origin = vec3(worldPos.x, startHeight, worldPos.z) + normal * (0.25 * texel);
	float elevationCos = sqrt(max(1.0 - sunDirection.y * sunDirection.y, 0.0));

	float stepLength = DETAIL_SHADOW_FIRST_STEP * texel;
	float travel = stepLength * (0.5 + hash12(worldPos.xz * 517.3));
	float visibility = 1.0;
	for (int stepIndex = 0; stepIndex < DETAIL_SHADOW_STEPS; stepIndex++) {
		vec3 samplePosition = origin + sunDirection * travel;
		float clearance = samplePosition.y - detailHeightLinear(samplePosition.xz);
		float penumbra = max(travel * DETAIL_SHADOW_PENUMBRA_ANGLE, DETAIL_SHADOW_MIN_PENUMBRA);
		visibility = min(visibility, clamp(0.5 + 0.5 * clearance * elevationCos / penumbra, 0.0, 1.0));

		stepLength *= DETAIL_SHADOW_STEP_GROWTH;
		travel += stepLength;
	}
	coveredDistance = travel;

	return visibility * visibility * (3.0 - 2.0 * visibility);
}

#ifdef TERRAIN_SHADOW_GLSL
// Sun visibility of a terrain point: the detail march near the surface, then the coarse
// heightfield march for distant occluders. Outside the window: the coarse march only.
float sandSurfaceSunShadow(vec3 worldPos) {
	vec3 sunDirection = normalize(G.sunDir.xyz);
	float weight = detailWeight(worldPos.xz);
	if (weight <= 0.0) {
		return terrainSunShadow(worldPos, heightfieldNormal(worldPos.xz));
	}

	// Only edited sand differs from the smooth surface: look at the tiles along the first 0.6 m
	// of the sun ray before paying for the fine march.
	vec2 towardsSun = normalize(sunDirection.xz + vec2(1e-5)) * 0.3;
	bool edited = sandDetailEditedAt(worldPos.xz) || sandDetailEditedAt(worldPos.xz + towardsSun)
		|| sandDetailEditedAt(worldPos.xz + 2.0 * towardsSun);
	if (!edited) {
		return terrainSunShadow(worldPos, sandSurfaceNormal(worldPos.xz));
	}

	float coveredDistance;
	float detailVisibility = detailSunVisibility(worldPos, sunDirection, coveredDistance);
	vec3 normal = sandSurfaceNormal(worldPos.xz);
	float startTravel = mix(0.0, coveredDistance, weight);
	float coarseVisibility = terrainSunShadowFrom(worldPos, normal, startTravel);

	return min(mix(1.0, detailVisibility, weight), coarseVisibility);
}
#endif

#endif
