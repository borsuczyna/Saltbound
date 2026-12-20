// Rock contacts of the sand detail stamps (sand_detail_stamp.comp, kinds 5 and 6), shaped by the
// real rock field (shaders/common/rock_field.glsl): every instance, wherever it lies or moves.
//
// Kind 5, resting contact: where a rock meets the sand, a narrow fillet of sand is piled flush
// against its foot, a scour moat hugs the outline and the sand taken from the moat forms a low
// rim around it (reference film 23 s, 92 s). The moat is a target relative to the undisturbed
// (sim) surface, so stamping the same rock again never digs deeper.
//
// Kind 6, rock body: every texel whose sand surface lies inside the rock body - shifted down by
// `sink` - is lowered to the underside of the body; the displaced sand goes to a rim around the
// imprint (biased ahead of a sliding rock: ploughing), and for impacts a fraction is thrown up as
// particles by the stamp itself. Used for impact craters, furrows of sliding / rolling rocks,
// settling into loose sand and the hole a lifted rock leaves.
#ifndef SAND_DETAIL_ROCK_CONTACT_GLSL
#define SAND_DETAIL_ROCK_CONTACT_GLSL

#include "rock_field.glsl"

// Resting contact profile, in units of the moat width.
const float ROCK_FILLET_REACH = 0.22;
const float ROCK_FILLET_HEIGHT = 0.35;      // of the moat depth
const float ROCK_MOAT_DEEPEST = 0.32;
const float ROCK_RIM_CENTRE = 1.35;
const float ROCK_RIM_SPREAD = 0.55;
const float ROCK_COMPACTED_REACH = 0.5;
// The sand surface is probed slightly above itself, so the distance is the horizontal gap to the
// rock flank where the flank meets the sand.
const float ROCK_CONTACT_PROBE_LIFT = 0.01;

// Rock body imprint.
const int ROCK_BODY_BOTTOM_STEPS = 32;
const float ROCK_BODY_MIN_STEP = 0.003;
const float ROCK_BODY_COMPACTION = 0.6;

struct RockStampShape {
	float removal;          // metres to lower this texel (before quantisation)
	float depositWeight;    // unnormalised share of the moved sand
	float press;            // compaction (0..1)
	float wetness;          // moisture given to the sand by a wet rock (0..1)
};

// ---- Kind 5: resting contact ---------------------------------------------------------------

// Distance from the sand surface at `position` to the rock flank (m), negative under the rock.
float rockContactDistance(int index, vec2 position, float surfaceHeight) {
	return rockInstanceDistance(index, vec3(position.x, surfaceHeight + ROCK_CONTACT_PROBE_LIFT, position.y));
}

// Height of the contact profile above the undisturbed surface (fillet up, moat down).
float rockContactProfile(float distanceToRock, float moatDepth, float moatWidth) {
	float reach = distanceToRock / moatWidth;
	float filletFalloff = max(1.0 - reach / ROCK_FILLET_REACH, 0.0);
	float fillet = ROCK_FILLET_HEIGHT * moatDepth * filletFalloff * filletFalloff;
	float moatIn = smoothstep(0.0, ROCK_MOAT_DEEPEST, reach);
	float moatOut = 1.0 - smoothstep(ROCK_MOAT_DEEPEST, 1.0, reach);

	return fillet - moatDepth * moatIn * moatOut;
}

// p0.z = rock radius, p1.x = moat depth (m), p3.x = instance, p3.y = moat width (m).
RockStampShape restingContactShape(vec2 position, float height, float baseHeight, float erodible) {
	RockStampShape shape = RockStampShape(0.0, 0.0, 0.0, 0.0);
	int index = int(pc.p3.x + 0.5);
	float moatDepth = pc.p1.x;
	float moatWidth = pc.p3.y;
	float distanceToRock = rockContactDistance(index, position, baseHeight);
	if (distanceToRock <= 0.0 || distanceToRock > (ROCK_RIM_CENTRE + 3.0 * ROCK_RIM_SPREAD) * moatWidth) {
		return shape;
	}

	float target = baseHeight + rockContactProfile(distanceToRock, moatDepth, moatWidth);
	shape.removal = clamp(height - target, 0.0, erodible) * step(target, baseHeight);
	float fillet = max(target - height, 0.0) / max(moatDepth, 1.0e-3);
	float rimReach = (distanceToRock / moatWidth - ROCK_RIM_CENTRE) / ROCK_RIM_SPREAD;
	shape.depositWeight = fillet + exp(-rimReach * rimReach);
	shape.press = 1.0 - clamp(distanceToRock / (ROCK_COMPACTED_REACH * moatWidth), 0.0, 1.0);

	// A wet rock darkens the sand it touches.
	vec3 foot = rockToLocal(index, vec3(position.x, baseHeight, position.y));
	shape.wetness = rockSurfaceWetness(index, foot) * shape.press;
	return shape;
}

// ---- Kind 6: rock body imprint ---------------------------------------------------------------

// Underside of the rock body (lowered by `sink`) in the vertical column at `position`, searched
// downwards from `top`. Returns `top` when the sand surface there is outside the body.
float rockBodyUnderside(int index, vec2 position, float top, float sink) {
	vec3 shift = vec3(0.0, sink, 0.0);
	float level = top;
	float distanceToSurface = rockInstanceDistance(index, vec3(position.x, level, position.y) + shift);
	if (distanceToSurface >= 0.0) {
		return top;
	}

	for (int stepIndex = 0; stepIndex < ROCK_BODY_BOTTOM_STEPS && distanceToSurface < 0.0; stepIndex++) {
		level -= max(-distanceToSurface, ROCK_BODY_MIN_STEP);
		distanceToSurface = rockInstanceDistance(index, vec3(position.x, level, position.y) + shift);
	}

	return level;
}

// Lowest point of the (unshifted) rock body in the column at `position`, marched down from the
// height of its centre. `covered` is false where that column misses the body's core.
float rockBodyBottom(int index, vec2 position, out bool covered) {
	float level = rockCenter(index).y;
	float distanceToSurface = rockInstanceDistance(index, vec3(position.x, level, position.y));
	covered = distanceToSurface < 0.0;
	for (int stepIndex = 0; stepIndex < ROCK_BODY_BOTTOM_STEPS && distanceToSurface < 0.0; stepIndex++) {
		level -= max(-distanceToSurface, ROCK_BODY_MIN_STEP);
		distanceToSurface = rockInstanceDistance(index, vec3(position.x, level, position.y));
	}

	return level;
}

// How far the body reaches below the detail surface at this texel (negative = above it).
// The CONTACT pass keeps the deepest value: the CPU rests rocks on the coarse heightfield, and
// the imprint is anchored to the real detail surface so every touch leaves its trace.
float rockBodyReach(vec2 position, float height, out bool covered) {
	int index = int(pc.p3.x + 0.5);

	return height - rockBodyBottom(index, position, covered);
}

// p0.xy = rock centre xz, p0.z = rock radius, p1.x = sink (m), p1.yz = motion direction,
// p3.x = instance, p3.w = plough bias (0 = rim all around, 1 = berm ahead of the motion).
// `anchor` lowers the body onto the detail surface when it hovers above it (CONTACT pass).
RockStampShape rockBodyShape(vec2 position, float height, float erodible, float anchor) {
	RockStampShape shape = RockStampShape(0.0, 0.0, 0.0, 0.0);
	int index = int(pc.p3.x + 0.5);
	float sink = pc.p1.x + anchor;
	float radius = pc.p0.z;

	float underside = rockBodyUnderside(index, position, height, sink);
	if (underside < height) {
		shape.removal = min(height - underside, erodible);
		shape.press = ROCK_BODY_COMPACTION;
		return shape;
	}

	float distanceToRock = rockInstanceDistance(index, vec3(position.x, height + sink, position.y));
	float rimOffset = 0.15 * radius + 0.02;
	float rimWidth = 0.15 * radius + 0.015;
	float rimReach = (distanceToRock - rimOffset) / rimWidth;
	float ahead = dot(normalize(position - pc.p0.xy + 1.0e-6), pc.p1.yz);
	float plough = mix(1.0, 0.15 + 1.7 * max(ahead, 0.0), pc.p3.w);
	shape.depositWeight = distanceToRock > 0.0 ? exp(-rimReach * rimReach) * plough : 0.0;
	return shape;
}

#endif
