// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/probes.wgsl

// Answers questions from the CPU about sand and water: single points, rays, and a coarse map of
// the whole domain that is refreshed a few rows per frame (src/physics/probe_gpu.rs). The world is
// sampled only through shaders/common/ground_query.glsl (sand and water, owned by the sim port)
// and shaders/common/rock_field.glsl (rock geometry).
//
// Layout of the questions (binding 170, vec4): PROBE_MAX_RAYS rays (origin + max distance,
// direction + tag), then the points (x, z, gradient reach, tag).
// Layout of the answers (binding 171, vec4): rays (4 each), map rows (2 per cell), points (4 each).
//
// Push constants:
//   p0 = (points, rays, first map row, 0)
//   p1 = (PROBE_MAX_RAYS, map size, map step, film)
#ifndef PROBES_COMMON_GLSL
#define PROBES_COMMON_GLSL

#include "ground_query.glsl"
#include "rock_field.glsl"

layout(set=0, binding=170, std430) readonly buffer ProbeQuestionBuffer {
	vec4 probeQueries[];
};

layout(set=0, binding=171, std430) buffer ProbeAnswerBuffer {
	vec4 probeAnswers[];
};

uint probeRayLimit() {
	return uint(pc.p1.x);
}

uint probeMapSize() {
	return uint(pc.p1.y);
}

uint probeMapStep() {
	return uint(pc.p1.z);
}

// Water shallower than this does not stop a ray, metres.
float probeFilm() {
	return pc.p1.w;
}

uint probeMapBase() {
	return probeRayLimit() * 4u;
}

uint probePointBase() {
	uint rows = probeMapSize() / probeMapStep();
	return probeMapBase() + rows * probeMapSize() * 2u;
}

float probeSand(vec2 p) {
	return groundSandHeight(p);
}

// x level, y depth of the water.
vec2 probeWater(vec2 p) {
	vec4 water = groundWater(p);
	return vec2(water.w, max(water.x, 0.0));
}

// Water cells are coarser than sand cells; slopes of the water surface are measured over at least
// one and a half of them.
float probeWaterReach(float reach) {
	return max(reach, 1.5 * G.sim.z);
}

#endif
