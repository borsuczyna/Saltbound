// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/BodyMaps.ts (what the maps hold, how fast bodies are drawn along their way)
//
// Undersides and tops of the rock instances, traced vertically through the signed distance atlas
// (swash rasterises the meshes with min blending). Shared by the wide map over the whole domain
// (sand_body_map.comp) and the fine map around the visitor (sand_body_fine.comp).
//
// A rock counts as moving while it has speed and until AFTERMATH seconds after it stopped
// (RockInstance.linearVelocity: velocity, w = seconds since it last moved, written by the physics;
// 0 on rocks that never moved). Fixed boulders (angularVelocity.w = 1) never move. Same rule as
// rock_is_moving in src/sim/sand_grid/movers.rs. Fast bodies are also drawn at several places
// along their way since the last step (uSimParams.sweeps), so that a thrown stone prints at every
// bounce and a dragged one leaves a continuous furrow.
#ifndef SAND_BODY_TRACE_GLSL
#define SAND_BODY_TRACE_GLSL

#define SIM_PASS
#include "rock_field.glsl"
#include "sim_images.glsl"
#include "sim_params.glsl"

const float BODY_AFTERMATH = 0.8;
const int BODY_VERTICAL_STEPS = 40;
const float BODY_NONE = 1000.0;
const float BODY_STILL_SPEED = 0.02;

// Height where a vertical ray from `startHeight` in `direction` (+1 up, -1 down) first meets the
// instance; `startHeight + direction * span` when it misses.
float bodyVerticalHit(int index, vec2 worldXZ, float startHeight, float direction, float span) {
	vec3 origin = vec3(worldXZ.x, startHeight, worldXZ.y);
	float hitDistance;
	bool hit = rockMarchInstance(index, origin, vec3(0.0, direction, 0.0), 0.0, span, 0.0, BODY_VERTICAL_STEPS, hitDistance);
	return hit ? startHeight + direction * hitDistance : startHeight + direction * span;
}

bool bodyFixed(int index) {
	return rockInstances[index].angularVelocity.w > 0.5;
}

bool bodyMoving(int index) {
	RockInstance rock = rockInstances[index];
	float still = rock.linearVelocity.w;
	return !bodyFixed(index) && (length(rock.linearVelocity.xyz) > BODY_STILL_SPEED || (still > 0.0 && still < BODY_AFTERMATH));
}

// Underside of instance `index` at worldXZ when it stood `back` further back on its way, BODY_NONE
// where it does not cover the point.
float bodyUnderside(int index, vec2 worldXZ, vec3 back) {
	vec3 center = rockCenter(index) - back;
	float radius = rockRadius(index);
	vec2 offset = worldXZ - center.xz;
	if (dot(offset, offset) > radius * radius) {
		return BODY_NONE;
	}
	float span = 2.0 * radius;
	float bottom = bodyVerticalHit(index, worldXZ + back.xz, center.y + back.y - radius, 1.0, span) - back.y;
	return bottom >= center.y + radius - 1.0e-3 ? BODY_NONE : bottom;
}

// Top of instance `index` at worldXZ (it covers the point).
float bodyTop(int index, vec2 worldXZ) {
	vec3 center = rockCenter(index);
	float radius = rockRadius(index);
	return bodyVerticalHit(index, worldXZ, center.y + radius, -1.0, 2.0 * radius);
}

// The lowest underside of the fast bodies at the earlier places along their way in this step (the
// last place is where they are now and drawn as usual), BODY_NONE where none passed.
float bodySweptUnderside(vec2 worldXZ) {
	float lowest = BODY_NONE;
	for (int k = 0; k < SAND_MAX_SWEEPS; k++) {
		vec4 sweep = uSimParams.sweeps[2 * k];
		int steps = int(sweep.y + 0.5);
		if (steps < 2) {
			continue;
		}
		int index = int(sweep.x + 0.5);
		vec3 way = uSimParams.sweeps[2 * k + 1].xyz;
		for (int s = 1; s < steps; s++) {
			float t = float(s) / float(steps);
			lowest = min(lowest, bodyUnderside(index, worldXZ, way * (1.0 - t)));
		}
	}
	return lowest;
}

#endif
