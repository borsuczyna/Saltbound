// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/world/life/marram.wgsl
//
// Tussocks of beach grass, built in the vertex shader: no vertex buffer, the vertex index picks
// blade, row and edge (blade * rows * 2 + row * 2 + edge, src/world/flora/library.rs). Blades
// spread over the tussock by a low-discrepancy sequence so that the first few cover it evenly (the
// far level draws only those, wider); they arch outwards, the dead ones flop over, and the whole
// tussock leans with the bend field (wind gusts, the player, rolling stones, the swash). The foot
// follows the live sand: buried tussocks sink; dug out, a tussock is uprooted and lies on its side
// where it fell (flora_ground.glsl).
#ifndef FLORA_GRASS_BLADE_GLSL
#define FLORA_GRASS_BLADE_GLSL

#include "flora_common.glsl"
#include "flora_bend.glsl"
#include "flora_ground.glsl"
#include "sim_images.glsl"

const float GRASS_LENGTH = 0.52;      // longest blades, metres
const float GRASS_WIDTH = 0.009;      // a blade is about 9 mm across
const float GRASS_RADIUS = 0.16;      // tussock radius at scale 1
const uint GRASS_NEAR_BLADES = 28u;
const uint GRASS_NEAR_SEGMENTS = 4u;
const uint GRASS_FAR_BLADES = 10u;
const uint GRASS_FAR_SEGMENTS = 2u;

struct GrassPoint {
	vec3 position;
	vec3 normal;
	vec3 albedo;
	float along;           // 0 at the foot .. 1 at the tip
	float side;            // -1 .. 1 across the blade
	float occlusion;
	bool hidden;
};

uint grassHash(uint value) {
	value ^= value >> 16;
	value *= 0x7feb352du;
	value ^= value >> 15;
	value *= 0x846ca68bu;
	value ^= value >> 16;
	return value;
}

float grassUnit(uint value) {
	return float(grassHash(value) >> 8) / 16777216.0;
}

// `minimumWidth` keeps blades at least half a pixel (view) or one texel (shadow) wide.
GrassPoint grassPoint(uint visibleIndex, uint vertexIndex, float time, vec3 eye, float pixelAngle, float minimumTexel) {
	uvec2 visible = floraVisible[visibleIndex];
	FloraInstance instance = floraInstances[visible.x];
	bool far = floraEntryLevel(visible.y) == 1u;
	uint segments = far ? GRASS_FAR_SEGMENTS : GRASS_NEAR_SEGMENTS;
	uint rows = segments + 1u;
	uint blade = vertexIndex / (rows * 2u);
	uint row = (vertexIndex / 2u) % rows;
	float side = float(vertexIndex % 2u) * 2.0 - 1.0;
	float along = float(row) / float(segments);

	float scale = instance.positionScale.w;
	uint seed = floatBitsToUint(floraInstanceSeed(instance)) ^ (visible.x * 0x9e3779b9u);
	uint bladeSeed = grassHash(seed * 31u + blade * 0x9e3779b9u);

	// The live sand under the tussock: buried ones sink in. An uprooted tussock is built upright on
	// its fallen foot and laid over with it; sand poured over it buries it there.
	FloraPose pose = floraGroundPose(visible.x, instance);
	vec2 foot = instance.positionScale.xz;
	vec2 uv = simUv(foot);
	float sand = simSandHeight(uv);
	float original = simSandOrigin(uv).x;
	float footHeight = pose.rooted > 0.5 ? sand - 0.03 : pose.pivot.y;
	pose.pivot = vec3(foot.x, footHeight, foot.y);
	float buried = pose.rooted > 0.5
		? clamp((sand - original) / (0.45 * scale), 0.0, 1.0)
		: clamp((sand - pose.pivot.y - 0.03) / (0.3 * scale), 0.0, 1.0);

	GrassPoint point;
	point.hidden = buried > 0.95;
	point.along = along;
	point.side = side;

	float angle = 6.2831853 * fract(float(blade) * 0.7548776662 + grassUnit(seed)) + (grassUnit(bladeSeed) - 0.5) * 0.3;
	vec2 away = vec2(cos(angle), sin(angle));
	float rim = pow(fract(float(blade) * 0.5698402910 + 0.5), 0.7) * (0.55 + 0.45 * grassUnit(bladeSeed + 1u));
	vec3 base = vec3(foot.x + away.x * GRASS_RADIUS * scale * rim, footHeight, foot.y + away.y * GRASS_RADIUS * scale * rim);
	bool dead = grassUnit(bladeSeed + 2u) < 0.2;
	float bladeLength = GRASS_LENGTH * scale * (0.5 + 0.5 * grassUnit(bladeSeed + 4u)) * (1.0 - 0.3 * rim) * (1.0 - buried);
	float arch = 0.25 + 0.75 * rim + 0.3 * grassUnit(bladeSeed + 5u) + (dead ? 0.9 : 0.0);

	// Lean of the field: wind gusts, the player, rolling stones and the drag of the swash, which
	// lays the blades flat in a strong uprush. Each blade gives by its own amount. A lying tussock
	// keeps its shape.
	vec2 lean = (floraBendAt(foot) + floraWaterBendAt(foot)) * pose.rooted;
	float give = 1.0 + 0.45 * grassUnit(bladeSeed + 6u);
	vec2 bend = away * arch + lean * give;
	float bendAngle = min(length(bend), 2.2);
	vec2 bendDirection = length(bend) > 1.0e-4 ? normalize(bend) : away;
	vec3 bendAxis = vec3(bendDirection.x, 0.0, bendDirection.y);
	vec3 across = vec3(-bendDirection.y, 0.0, bendDirection.x);

	// Constant curvature: the blade turns by `bendAngle` from foot to tip.
	float turned = bendAngle * along;
	vec3 tangent = bendAxis * sin(turned) + vec3(0.0, cos(turned), 0.0);
	vec3 offset = bendAngle > 1.0e-3
		? bladeLength / bendAngle * (bendAxis * (1.0 - cos(turned)) + vec3(0.0, sin(turned), 0.0))
		: vec3(0.0, bladeLength * along, 0.0);
	vec3 position = base + offset;

	// Quiver of the outer part of the blade, across it, growing with the lean.
	float leanAmount = length(lean) + 0.25 * floraFrame.wind.z;
	float beat = 6.2831853 * (1.5 + 0.7 * grassUnit(seed + 21u)) * (dead ? 1.1 : 1.0);
	float phase = 6.2831853 * grassUnit(seed + 22u) + 0.9 * (grassUnit(bladeSeed + 7u) - 0.5);
	float quiver = sin(time * beat + phase) + 0.4 * sin(time * beat * 1.73 + 2.1 * phase);
	float outer = smoothstep(0.45, 1.0, along);
	float gusty = leanAmount * inversesqrt(1.0 + leanAmount * leanAmount / 0.1225);
	position += across * quiver * bladeLength * gusty * 0.08 * outer * outer;

	// The far level draws the first blades, wider, so the tussock keeps its cover.
	float share = far ? 1.0 + (float(GRASS_NEAR_BLADES) / float(GRASS_FAR_BLADES) - 1.0) * 0.7 : 1.0;
	float width = GRASS_WIDTH * share;
	if (pixelAngle > 0.0) {
		width = max(width, 0.5 * pixelAngle * distance(eye, position) * min(share, 1.0));
	} else {
		width = max(width, minimumTexel);
	}
	width *= 1.0 - 0.8 * smoothstep(0.4, 1.0, along);
	position += across * (0.5 * side * width);

	point.position = floraPosePoint(pose, pose.pivot, position);
	point.normal = floraRotate(pose.tilt, normalize(cross(across, tangent)));
	if (point.hidden) {
		point.position = vec3(foot.x, sand - 1.0, foot.y);
	}

	// Fresh green with yellowing straw tips; dead blades straw throughout; sandy at the foot.
	vec3 green = mix(vec3(0.075, 0.15, 0.035), vec3(0.13, 0.2, 0.05), grassUnit(seed + 11u));
	vec3 straw = mix(vec3(0.36, 0.31, 0.19), vec3(0.45, 0.39, 0.25), grassUnit(seed + 12u));
	float dryTip = smoothstep(0.7, 1.0, along) * (0.25 + 0.6 * grassUnit(bladeSeed + 8u));
	vec3 albedo = mix(green, straw, dead ? 1.0 : dryTip);
	point.albedo = mix(albedo, vec3(0.38, 0.32, 0.22), 1.0 - smoothstep(0.0, 0.12, along));
	point.occlusion = mix(0.35, 1.0, smoothstep(0.0, 0.6, along)) * mix(0.7, 1.0, rim);
	return point;
}

#endif
