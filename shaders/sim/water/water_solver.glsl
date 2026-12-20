// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/water.wgsl
//
// Shallow water on a staggered grid after Stelling & Duinmeijer (2003): momentum conserving
// upwind advection, upwinded face depth, explicit pressure. Handles bores, run-up and drying
// without special cases.
//
// state: x = depth h, y = velocity through the +x face, z = velocity through the +z face,
//        w = effective bed (sand plus immersed rock thickness, or the top of a grounded foot)
//
// Shared by water_prepare.comp, water_momentum.comp and water_continuity.comp.
// Push constants: p3.z = substep, p3.w = parity mask.
#ifndef WATER_SOLVER_GLSL
#define WATER_SOLVER_GLSL

#define SIM_PASS
#include "sim_images.glsl"
#include "sim_params.glsl"

#define DRY 0.0004
// Metres per second that a film or a puddle on a stone dries up: a film that is too thin to run off
// is gone within seconds, a puddle in a hollow of the stone within a minute or two.
#define STONE_DRYING 0.00005
// Courant number of the gravity waves above which the momentum step lets them run slower than they
// should: the forward-backward scheme on this grid holds up to 1/sqrt(2). The time step
// (src/sim/water/mod.rs) keeps every wave below 0.62 of a cell; only water deeper than the step was
// made for meets this, for the frame or two until the step has followed.
#define WAVE_COURANT 0.66
// Cells per step that the flow may cross at most: in thin water as much as the swash needs, in
// deep water less. Deep water at 0.45 piled its fronts up into walls one cell wide; at 0.3 they
// stay smooth. The time step follows the fastest deep water, so this limit only holds for the
// frame or two until it has.
#define FLOW_COURANT_THIN 0.45
#define FLOW_COURANT_DEEP 0.3

layout(local_size_x = 8, local_size_y = 8) in;

// ---- Parameters of this substep ----

int waterStep() { return int(pc.p3.z + 0.5); }
float pDt() { return uSimParams.water[waterStep()].a.x; }
float pDx() { return uSimParams.water[waterStep()].a.y; }
float pFrameDt() { return uSimParams.water[waterStep()].a.w; }
float pSeaLevel() { return uSimParams.water[waterStep()].b.x; }
float pG() { return uSimParams.water[waterStep()].b.y; }
float pManning() { return uSimParams.water[waterStep()].b.z; }
float pCalm() { return uSimParams.water[waterStep()].b.w; }
float pRim() { return uSimParams.water[waterStep()].c.x; }
float pRimRate() { return uSimParams.water[waterStep()].c.y; }
bool pReset() { return uSimParams.water[waterStep()].d.y > 0.5; }
float pSeep() { return uSimParams.water[waterStep()].d.w; }

float deepShare(float h) { return smoothstep(0.6, 1.5, h); }

// ---- State ----

ivec2 waterSize() { return imageSize(iSimRgba32[RGBA32_WATER]); }

vec4 loadState(ivec2 i) {
	return imageLoad(iSimRgba32[simRead(RGBA32_WATER, PAIR_WATER)], clamp(i, ivec2(0), waterSize() - 1));
}

void storeState(ivec2 i, vec4 s) {
	imageStore(iSimRgba32[simWrite(RGBA32_WATER, PAIR_WATER)], i, s);
}

float loadPress(ivec2 i) {
	return imageLoad(iSimR32[simRead(R32_LOAD, PAIR_LOAD)], clamp(i, ivec2(0), waterSize() - 1)).x;
}

// Depth that can actually pass a face, taken from the upstream side.
float faceDepth(vec4 a, vec4 b, float vel) {
	float bed = max(a.w, b.w);
	float za = a.x + a.w;
	float zb = b.x + b.w;
	float up = vel > 0.0 ? za : (vel < 0.0 ? zb : max(za, zb));
	return max(up - bed, 0.0);
}

// Gravity on the face between two cells: the true one, except where the water there is so deep
// that its waves would cross more than WAVE_COURANT of a cell in a step. There they run as fast
// as the step allows instead of blowing up.
float faceGravity(vec4 a, vec4 b, float k) {
	float h = max(max(a.x + a.w, b.x + b.w) - max(a.w, b.w), 1e-4);
	return min(pG(), WAVE_COURANT * WAVE_COURANT / (k * k * h));
}

// Neither a NaN nor an infinity: whatever number the hardware gives, these have all bits of the
// exponent set.
bool finiteValue(float x) { return (floatBitsToUint(x) & 0x7f800000u) != 0x7f800000u; }

vec2 cellPosition(ivec2 i, float dx, float n) {
	return (vec2(i) + 0.5 - 0.5 * n) * dx;
}

#endif
