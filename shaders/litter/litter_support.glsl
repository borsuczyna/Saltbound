// How a piece of litter rests on the ground under it, and when the ground was dug away from under
// it. A rigid piece lies on the plane through its supports: along each of its axes it bridges a dip
// from end to end, and over a hump it lies on the middle and on the side that tilts it least (so a
// piece whose end lost its ground stays level on the rest). A stiff piece (chip, twig, husk, branch,
// coconut) whose ground was dug out under one of its points becomes a body that falls into the hole
// (litter_cull.comp reports it, src/world/ground_cover/litter_bodies.rs drops it).
//
// Requires sand_relief.glsl (sandSurfaceHeight) and sim_images.glsl.
#ifndef LITTER_SUPPORT_GLSL
#define LITTER_SUPPORT_GLSL

#include "litter_common.glsl"

// The ground under a point of the piece lies this far below the plane it rests on (m) ...
#define LITTER_UNDERMINED_GAP 0.035
// ... where the sand was taken away below the undisturbed beach by at least this much (m): holes
// that were dug, not the natural humps and hollows of the beach.
#define LITTER_UNDERMINED_DUG 0.02
// Pieces farther from the camera than this are left lying (m): digging happens at hand.
#define LITTER_UNDERMINED_REACH 10.0

struct LitterSupport {
	float height;          // of the plane under the middle of the piece
	vec2 slope;            // d height / dx, d height / dz of the plane
};

// (height at the middle, slope per metre) of a rigid piece on three heights along one of its axes,
// the ends `span` from the middle.
vec2 litterRestOn(float low, float middle, float high, float span) {
	float bridge = 0.5 * (low + high);
	if (middle <= bridge) {
		return vec2(bridge, (high - low) / (2.0 * span));
	}

	float towardsLow = (middle - low) / span;
	float towardsHigh = (high - middle) / span;
	return vec2(middle, abs(towardsLow) < abs(towardsHigh) ? towardsLow : towardsHigh);
}

// `along`, `across`: the piece's axes on the ground (unit, xz); `bounds` its half extents; `bed` the
// ground under its middle.
LitterSupport litterSupport(vec2 xz, vec2 along, vec2 across, vec3 bounds, float bed) {
	float spanAlong = max(bounds.x, 1.0e-3);
	float spanAcross = max(bounds.z, 1.0e-3);
	float x0 = sandSurfaceHeight(xz - along * spanAlong);
	float x1 = sandSurfaceHeight(xz + along * spanAlong);
	float z0 = sandSurfaceHeight(xz - across * spanAcross);
	float z1 = sandSurfaceHeight(xz + across * spanAcross);
	vec2 restAlong = litterRestOn(x0, bed, x1, spanAlong);
	vec2 restAcross = litterRestOn(z0, bed, z1, spanAcross);

	LitterSupport support;
	support.height = max(restAlong.x, restAcross.x);
	support.slope = along * restAlong.y + across * restAcross.y;
	return support;
}

float litterSupportPlane(LitterSupport support, vec2 middle, vec2 xz) {
	return support.height + dot(support.slope, xz - middle);
}

// Kinds that stay rigid and fall as bodies when their ground is dug away. Leaflets and fronds drape
// (gently); small leaves are too light to matter and lie on the plane.
bool litterFallsAsBody(uint kind) {
	return kind == LITTER_CHIP || kind == LITTER_TWIG || kind == LITTER_HUSK || kind == LITTER_BRANCH || kind == LITTER_COCONUT;
}

// Was the ground dug away from under a point of the piece?
bool litterUndermined(vec2 xz, vec2 along, vec2 across, vec3 bounds, LitterSupport support) {
	const int POINTS = 7;
	vec2 offsets[POINTS] = vec2[POINTS](
		vec2(0.0), vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(-0.5, 0.0), vec2(0.5, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)
	);
	for (int index = 0; index < POINTS; index++) {
		vec2 point = xz + along * (offsets[index].x * bounds.x) + across * (offsets[index].y * bounds.z);
		float gap = litterSupportPlane(support, xz, point) - sandSurfaceHeight(point);
		if (gap < LITTER_UNDERMINED_GAP) {
			continue;
		}
		vec2 uv = simUv(point);
		if (simSandOrigin(uv).x - simSandHeight(uv) > LITTER_UNDERMINED_DUG) {
			return true;
		}
	}
	return false;
}

#endif
