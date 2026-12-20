// Geometry of a clump cut, shared by the capture and carve passes of sand_clump_cut.comp.
// Every invocation evaluates the plan from the same few surface samples, so all workgroups
// of the capture pass and the single carve workgroup agree on it bit for bit.
//
// The cut is always round: a flat disc in dry sand, a taller cylinder in wet sand. The cut bottom
// is a plane parallel to the local ground (least-squares fit of nine surface samples) one cut
// thickness below it, so the removed piece has a uniform thickness on sloped beaches.
#ifndef SAND_CLUMP_PLAN_GLSL
#define SAND_CLUMP_PLAN_GLSL

#include "sand_detail.glsl"
#include "sand_field.glsl"
#include "sand_clump.glsl"

const float CLUMP_DAMP_MOISTURE = 0.45;         // below: dry disc
const float CLUMP_WET_MOISTURE = 0.75;          // above: wet cylinder
const float CLUMP_DRY_THICKNESS_RATIO = 0.46;   // 35 cm disc -> 8 cm thick
const float CLUMP_WET_THICKNESS_RATIO = 0.62;   // 35 cm cylinder -> 11 cm thick
const float CLUMP_SURFACE_MARGIN = 1.04;        // captured square slightly larger than the footprint
const float CLUMP_MAX_PLANE_SLOPE = 0.45;
const float CLUMP_PLANE_RING = 0.7;             // fit samples at this fraction of the half extent

struct ClumpCutPlan {
	bool valid;
	vec2 centre;        // world xz
	float yaw;          // cut frame rotation about +Y (rad)
	vec4 shape;         // see SandClump.shape
	float groundHeight; // fitted ground plane height at the centre
	vec2 planeSlope;    // fitted ground plane dh/dx, dh/dz (world axes)
	float moisture;
	float extent;       // half side of the captured surface square (clump frame)
};

float clumpCutMoisture(vec2 worldXZ) {
	return max(sampleSandField(worldXZ).moisture, sandDetailAux(worldXZ).r);
}

// The detail grid must cover the whole captured square (no fade to the coarse field).
bool clumpCutInsideWindow(vec2 centre, float reach) {
	for (int corner = 0; corner < 4; corner++) {
		vec2 offset = vec2(corner & 1, corner >> 1) * 2.0 - 1.0;
		if (detailWeight(centre + offset * reach) < 0.999) {
			return false;
		}
	}

	return true;
}

ClumpCutPlan planClumpCut(vec2 centre, float radius, float yaw) {
	ClumpCutPlan plan;
	plan.centre = centre;
	plan.yaw = yaw;
	plan.moisture = clumpCutMoisture(centre);

	// Always a round cut: a flat disc in dry sand, a taller cylinder in cohesive wet sand.
	float wetness = smoothstep(CLUMP_DAMP_MOISTURE, CLUMP_WET_MOISTURE, plan.moisture);
	float thickness = mix(CLUMP_DRY_THICKNESS_RATIO, CLUMP_WET_THICKNESS_RATIO, wetness) * radius;
	plan.shape = vec4(radius, radius, thickness, SAND_CLUMP_KIND_DISC);
	plan.extent = CLUMP_SURFACE_MARGIN * max(plan.shape.x, plan.shape.y);
	plan.valid = clumpCutInsideWindow(centre, plan.extent * 1.42);

	// Least-squares plane through the centre and a ring of eight samples.
	float ringRadius = CLUMP_PLANE_RING * max(plan.shape.x, plan.shape.y);
	float heightSum = sandSurfaceHeight(centre);
	vec2 moment = vec2(0.0);
	for (int sampleIndex = 0; sampleIndex < 8; sampleIndex++) {
		float angle = float(sampleIndex) * 0.78539816;
		vec2 offset = vec2(cos(angle), sin(angle)) * ringRadius;
		float height = sandSurfaceHeight(centre + offset);
		heightSum += height;
		moment += height * offset;
	}
	plan.groundHeight = heightSum / 9.0;
	// Sum of offset.x^2 over the ring = 4 r^2 (same for z); the mean cancels by symmetry.
	vec2 slope = moment / (4.0 * ringRadius * ringRadius);
	float slopeLength = length(slope);
	plan.planeSlope = slopeLength > CLUMP_MAX_PLANE_SLOPE ? slope * (CLUMP_MAX_PLANE_SLOPE / slopeLength) : slope;

	return plan;
}

// Height of the clump bottom (= floor of the hole) below a world position.
float clumpCutBottomHeight(ClumpCutPlan plan, vec2 worldXZ) {
	return plan.groundHeight - plan.shape.z + dot(plan.planeSlope, worldXZ - plan.centre);
}

vec4 clumpCutFrame(ClumpCutPlan plan) {
	return vec4(plan.centre, plan.yaw, plan.extent);
}

#endif
