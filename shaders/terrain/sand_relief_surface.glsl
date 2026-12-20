// Rendering of the fine sand relief (shaders/common/sand_relief.glsl): pixel-footprint filtered
// heights and slopes, the edited-surface state (relief suppression, loose and packed sand, cavity
// occlusion) and the short sun shadow march over the relief that makes footprints and cut walls
// self-shadow.
//
// Everything fades to the spline surface of the main grid with sandFade() at the window edge, so
// outside the window these functions cost one weight test.
// Requires: sand_field.glsl for applySandDetailToField().
#ifndef SAND_RELIEF_SURFACE_GLSL
#define SAND_RELIEF_SURFACE_GLSL

#include "terrain_height.glsl"

// Relief deeper than this (m) counts as an edited surface without procedural ripples.
const float EDITED_RELIEF_FULL = 0.004;
// Cavity occlusion: occlusion per metre of depth below the neighbourhood mean.
const float CAVITY_STRENGTH = 14.0;
const float CAVITY_MAX = 0.55;
// Relief shadow march: steps, first step and growth (in relief texels).
const int RELIEF_SHADOW_STEPS = 16;
const float RELIEF_SHADOW_FIRST_STEP = 0.6;
const float RELIEF_SHADOW_STEP_GROWTH = 1.2;
const float RELIEF_SHADOW_PENUMBRA_ANGLE = 0.05;
const float RELIEF_SHADOW_MIN_PENUMBRA = 0.0035;

struct SandDetailSurface {
	float weight;    // 0 outside the window, 1 inside
	vec2 slope;      // slope of the whole surface (dh/dx, dh/dz)
	vec2 edits;      // loose, pressed
	float relief;    // 1 = procedural ripples / pocks kept, 0 = edited surface, no relief
	float moisture;  // extra moisture of freshly exposed sand
	float occlusion; // cavity occlusion of prints and holes (1 = open)
};

// ---- Heights -----------------------------------------------------------------------------------

// Fraction of procedural relief that survives on the (possibly edited) surface at xz: prints,
// holes and heaps of the fine relief, and freshly worked sand of the main grid, lose it.
float sandReliefScale(vec2 worldXZ) {
	float relief = abs(sandRelief(worldXZ, 0.0).x);
	float loose = clamp(simSandState(worldToUv(worldXZ)).w, 0.0, 1.0);
	return (1.0 - smoothstep(0.0005, EDITED_RELIEF_FULL, relief)) * (1.0 - 0.8 * smoothstep(0.3, 0.9, loose));
}

// Sand surface for geometry whose vertex spacing exceeds the relief texel: the relief is read at
// the mip of `filterRadius`, which must vary continuously with position (clipmap levels must
// agree at their seams).
float sandSurfaceHeightFiltered(vec2 worldXZ, float filterRadius) {
	return sandSurface(worldXZ, filterRadius).x;
}

// Darkening of points below the mean of their surroundings (print floors, hole bottoms).
float reliefCavityOcclusion(vec2 worldXZ, float centerHeight, float footprint) {
	float radius = max(2.5 * sandReliefTexel(), footprint);
	float sum = 0.0;
	for (int index = 0; index < 8; index++) {
		float angle = float(index) * 0.7853982 + 0.39;
		float distance = radius * (index % 2 == 0 ? 1.0 : 2.2);
		sum += sandRelief(worldXZ + distance * vec2(cos(angle), sin(angle)), footprint).x;
	}
	float depth = max(sum / 8.0 - centerHeight, 0.0);
	return 1.0 - min(depth * CAVITY_STRENGTH, CAVITY_MAX);
}

// ---- Surface state -----------------------------------------------------------------------------

SandDetailSurface sampleSandDetailSurface(vec2 worldXZ, vec2 coarseSlope, float footprint) {
	SandDetailSurface detail;
	detail.weight = sandFade(worldXZ);
	detail.slope = coarseSlope;
	vec4 state = simSandState(worldToUv(worldXZ));
	// Packing of the main grid: poured or slid sand is loose, stamped and patted sand is packed.
	detail.edits = vec2(clamp(state.w, 0.0, 1.0), clamp(-state.w, 0.0, 1.0));
	detail.relief = 1.0;
	detail.moisture = 0.0;
	detail.occlusion = 1.0;
	if (detail.weight <= 0.0) {
		return detail;
	}

	vec3 relief = sandRelief(worldXZ, footprint);
	detail.slope = coarseSlope + relief.yz;
	detail.relief = sandReliefScale(worldXZ);
	// Cut walls and hole floors lay bare the damper sand below the dry crust.
	detail.moisture = 0.35 * smoothstep(0.004, 0.03, -relief.x);

	// Cavities only read where a relief texel covers a few pixels.
	float texel = sandReliefTexel();
	float resolved = 1.0 - smoothstep(2.0 * texel, 6.0 * texel, footprint);
	if (resolved > 0.0 && sandReliefEditedAt(worldXZ)) {
		float cavity = reliefCavityOcclusion(worldXZ, relief.x, footprint);
		detail.occlusion = mix(1.0, cavity, resolved * detail.weight);
	}
	return detail;
}

#ifdef SAND_FIELD_GLSL
// Hooks the relief state into the macro sand field before the material is built.
void applySandDetailToField(inout SandField field, SandDetailSurface detail) {
	field.baseSlope = detail.slope;
	field.loose = detail.edits.x;
	field.pressed = detail.edits.y;
	field.reliefScale *= detail.relief;     // pocks and channels
	field.rippleAmplitude *= detail.relief; // wind ripples
	field.moisture = max(field.moisture, detail.moisture);
}
#endif

// ---- Sun shadow over the relief ----------------------------------------------------------------------

// Visibility of the sun over the first ~0.6 m of the surface (1 lit, 0 shadowed), and the distance
// the march covered so the coarse heightfield march can continue from there.
float reliefSunVisibility(vec3 worldPos, vec3 sunDirection, out float coveredDistance) {
	float texel = sandReliefTexel();
	vec3 normal = sandSurfaceNormal(worldPos.xz);
	float startHeight = sandQuickHeight(worldPos.xz, 0.0);
	vec3 origin = vec3(worldPos.x, startHeight, worldPos.z) + normal * (0.25 * texel);
	float elevationCos = sqrt(max(1.0 - sunDirection.y * sunDirection.y, 0.0));

	float stepLength = RELIEF_SHADOW_FIRST_STEP * texel;
	float travel = stepLength * (0.5 + hash12(worldPos.xz * 517.3));
	float visibility = 1.0;
	for (int stepIndex = 0; stepIndex < RELIEF_SHADOW_STEPS; stepIndex++) {
		vec3 samplePosition = origin + sunDirection * travel;
		float clearance = samplePosition.y - sandQuickHeight(samplePosition.xz, 0.0);
		float penumbra = max(travel * RELIEF_SHADOW_PENUMBRA_ANGLE, RELIEF_SHADOW_MIN_PENUMBRA);
		visibility = min(visibility, clamp(0.5 + 0.5 * clearance * elevationCos / penumbra, 0.0, 1.0));
		stepLength *= RELIEF_SHADOW_STEP_GROWTH;
		travel += stepLength;
	}
	coveredDistance = travel;
	return visibility * visibility * (3.0 - 2.0 * visibility);
}

#ifdef TERRAIN_SHADOW_GLSL
// Sun visibility of a terrain point: the relief march near the surface, then the coarse heightfield
// march for distant occluders. Outside the window: the coarse march only.
float sandSurfaceSunShadow(vec3 worldPos) {
	vec3 sunDirection = normalize(G.sunDir.xyz);
	float weight = sandFade(worldPos.xz);
	if (weight <= 0.0) {
		return terrainSunShadow(worldPos, sandSurfaceNormal(worldPos.xz));
	}

	// Only edited sand differs from the smooth surface: look at the tiles along the first 0.6 m of
	// the sun ray before paying for the fine march.
	vec2 towardsSun = normalize(sunDirection.xz + vec2(1e-5)) * 0.3;
	bool edited = sandReliefEditedAt(worldPos.xz) || sandReliefEditedAt(worldPos.xz + towardsSun)
		|| sandReliefEditedAt(worldPos.xz + 2.0 * towardsSun);
	vec3 normal = sandSurfaceNormal(worldPos.xz);
	if (!edited) {
		return terrainSunShadow(worldPos, normal);
	}

	float coveredDistance;
	float reliefVisibility = reliefSunVisibility(worldPos, sunDirection, coveredDistance);
	float coarseVisibility = terrainSunShadowFrom(worldPos, normal, mix(0.0, coveredDistance, weight));
	return min(mix(1.0, reliefVisibility, weight), coarseVisibility);
}
#endif

#endif
