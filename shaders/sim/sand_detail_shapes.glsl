// Shapes of the sand detail stamps: tool brush profiles, the bare foot and the rock contact.
// Signed distances are in metres (negative inside). Used by sand_detail_stamp.comp only.
#ifndef SAND_DETAIL_SHAPES_GLSL
#define SAND_DETAIL_SHAPES_GLSL

// ---- Tool brushes ------------------------------------------------------------------------------

// Flat-bottomed cylinder: a texel is cut fully or not at all, so a hole dug over many frames has
// one clean wall instead of rings of partially dug texels (which stand as fins on cohesive walls).
float cutterWeight(float distanceToCenter, float radius) {
	return distanceToCenter <= radius ? 1.0 : 0.0;
}

// Soft dig brush: full strength inside the core, then a smooth (C1) falloff to zero at the brush
// radius, so digging over many frames opens a bowl with rounded rims instead of a sharp-edged shaft.
const float DIG_HARD_CORE = 0.35;

float digBrushWeight(float distanceToCenter, float radius) {
	return 1.0 - smoothstep(radius * DIG_HARD_CORE, radius, distanceToCenter);
}

// Smooth dome used for deposits: (1 - (r/R)^2)^2 over a footprint DEPOSIT_SPREAD times the brush
// radius (released sand lands as a dome wider than the brush), normalised by the measured sum.
const float DEPOSIT_SPREAD = 1.35;

float moundWeight(float distanceToCenter, float radius) {
	float normalised = clamp(distanceToCenter / (radius * DEPOSIT_SPREAD), 0.0, 1.0);
	float falloff = 1.0 - normalised * normalised;

	return falloff * falloff;
}

// Berm pushed up by the bulldozer: a ridge just outside the cutter, strongest in front and
// wrapping around the sides so a moving brush leaves a trench with a berm on both sides.
float bermWeight(vec2 offset, float radius, vec2 direction) {
	float distanceToCenter = length(offset);
	if (distanceToCenter < 1e-5) {
		return 0.0;
	}

	float ridgeRadius = radius * 1.14;
	float ridgeWidth = radius * 0.16;
	float across = (distanceToCenter - ridgeRadius) / ridgeWidth;
	float ridge = exp(-across * across);
	float facing = dot(offset / distanceToCenter, direction);

	return ridge * smoothstep(-0.45, 0.6, facing) * (0.35 + 0.65 * max(facing, 0.0));
}

// ---- Bare foot ---------------------------------------------------------------------------------
// Foot frame: x from the heel (0) to the toe tip (~0.252 m), y towards the big toe (medial side).
// The foot is modelled at 0.25 m and scaled to the requested length.

const float FOOT_MODEL_LENGTH = 0.25;

struct FootPart {
	float distance;   // signed distance to the nearest part (m)
	float depth;      // relative press depth of that part (heel 1)
};

float ellipseDistance(vec2 position, vec2 center, vec2 radii) {
	vec2 local = (position - center) / radii;
	float normalised = length(local);

	return (normalised - 1.0) * min(radii.x, radii.y);
}

float capsuleDistance(vec2 position, vec2 start, vec2 end, float radius) {
	vec2 along = end - start;
	float t = clamp(dot(position - start, along) / dot(along, along), 0.0, 1.0);

	return length(position - start - along * t) - radius;
}

void unionPart(inout FootPart foot, float distance, float depth) {
	if (distance < foot.distance) {
		foot.distance = distance;
		foot.depth = depth;
	}
}

// Heel, the lateral band under the arch, the ball and five separate toes.
FootPart footShape(vec2 position) {
	FootPart foot = FootPart(1e3, 0.0);

	unionPart(foot, ellipseDistance(position, vec2(0.046, -0.002), vec2(0.037, 0.031)), 1.0);
	unionPart(foot, capsuleDistance(position, vec2(0.066, -0.015), vec2(0.138, -0.023), 0.0175), 0.55);
	unionPart(foot, ellipseDistance(position, vec2(0.158, 0.002), vec2(0.034, 0.046)), 0.9);

	// Toes stand about 1.5 detail texels clear of the ball, so the ridge between them survives.
	unionPart(foot, ellipseDistance(position, vec2(0.233, 0.026), vec2(0.019, 0.017)), 0.8);
	unionPart(foot, ellipseDistance(position, vec2(0.229, -0.004), vec2(0.0135, 0.012)), 0.7);
	unionPart(foot, ellipseDistance(position, vec2(0.218, -0.024), vec2(0.013, 0.011)), 0.66);
	unionPart(foot, ellipseDistance(position, vec2(0.204, -0.040), vec2(0.012, 0.0105)), 0.62);
	unionPart(foot, ellipseDistance(position, vec2(0.186, -0.053), vec2(0.011, 0.0095)), 0.58);

	return foot;
}

// ---- Rock contact ------------------------------------------------------------------------------
// The optional reference rock (shaders/lighting/rock_geometry.glsl): three ellipsoids. Returns the
// horizontal signed distance from a point to the rock outline cut at the given height.

float ellipsoidOutlineDistance(vec2 position, float height, vec3 center, vec3 radii) {
	float level = (height - center.y) / radii.y;
	float section = sqrt(max(1.0 - level * level, 0.0));
	if (section <= 0.0) {
		return 1e3;
	}

	return ellipseDistance(position, center.xz, radii.xz * section);
}

float rockOutlineDistance(vec2 position, float height, vec3 rockCenter) {
	float distance = ellipsoidOutlineDistance(position, height, rockCenter, vec3(0.91, 0.66, 0.78));
	distance = min(distance, ellipsoidOutlineDistance(position, height, rockCenter + vec3(0.49, -0.10, 0.22), vec3(0.67, 0.49, 0.59)));
	distance = min(distance, ellipsoidOutlineDistance(position, height, rockCenter + vec3(-0.31, 0.14, -0.19), vec3(0.60, 0.61, 0.52)));

	return distance;
}

#endif
