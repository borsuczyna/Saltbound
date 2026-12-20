// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/surf.wgsl, src/shaders/foam.wgsl (the parts the solver side needs)
//
// Once per frame after the solver: breaking, foam, drifting material coordinates and the surface
// that gets rendered. Along with wetting the stones, surf_damp finds the free surface above or
// below them. surf_compose smooths it lightly and extends it inside exposed stones at the contact
// line. The solver captures a bore as a step one or two cells wide, a wall of glass: compose also
// notes the steep drops per block of cells, surf_spread finds the fronts among them and marks
// where their faces go, and surf_faces redistributes the jump over a face whose width follows its
// height. On breaking waves a turbulent roller travels with the jump. faces writes its local
// intensity alongside the slopes, and the first mip, surf_reduce the mips the mesh needs far away.
// surf_foam then sheds foam from that roller into the current. None of the faces feed back into
// the solver, which never reads the drawn surface.
//
// Push constants: p0.x = front block (cells), p0.y = raft block (cells), p0.z = mip (reduce),
// p3.w = parity mask. Parameters: uSimParams.water[0] (time, dt and frame dt of the frame).
#ifndef SURF_COMMON_GLSL
#define SURF_COMMON_GLSL

#define SIM_PASS
#include "sim_images.glsl"
#include "sim_params.glsl"
#include "swash_noise.glsl"

#define DRY 0.0004
#define STONE_FILM 0.004

layout(local_size_x = 8, local_size_y = 8) in;

float pDt() { return uSimParams.water[0].a.x; }
float pDx() { return uSimParams.water[0].a.y; }
float pTime() { return uSimParams.water[0].a.z; }
float pFrameDt() { return uSimParams.water[0].a.w; }
float pG() { return uSimParams.water[0].b.y; }
float pFoamGain() { return uSimParams.water[0].c.z; }
float pFoamLife() { return uSimParams.water[0].c.w; }
uint pDriftReset() { return uint(uSimParams.water[0].d.x + 0.5); }
bool pReset() { return uSimParams.water[0].d.y > 0.5; }

int frontBlock() { return int(pc.p0.x + 0.5); }
int raftBlock() { return int(pc.p0.y + 0.5); }

// ---- The water ----

ivec2 cellCount() { return imageSize(iSimRgba32[RGBA32_WATER]); }

vec4 at(ivec2 i) {
	return imageLoad(iSimRgba32[simRead(RGBA32_WATER, PAIR_WATER)], clamp(i, ivec2(0), cellCount() - 1));
}

vec4 stateSample(vec2 uv) {
	return textureLod(uSimRgba32[simRead(RGBA32_WATER, PAIR_WATER)], uv, 0.0);
}

float faceDepth(vec4 a, vec4 b, float vel) {
	float bed = max(a.w, b.w);
	float za = a.x + a.w;
	float zb = b.x + b.w;
	float up = vel > 0.0 ? za : (vel < 0.0 ? zb : max(za, zb));
	return max(up - bed, 0.0);
}

// Like prepare, treat the bed raised by an immersed overhang as stone for wetting and the lip of
// the sheet, even with sand underneath.
bool onStone(vec4 s, ivec2 j, vec2 size) {
	return s.w > simSandHeight((vec2(j) + 0.5) / size) + 0.015;
}

// ---- Faces of fronts ----

#define FRONT_WET 0.004
// The widest face in metres.
#define FRONT_REACH 1.1
// Blocks around a block that spread looks at; enough for FRONT_REACH plus the soft edge on any quality.
#define FRONT_SPREAD 5
// Most taps along a face; beyond that they move further apart than 1.2 cells.
#define FRONT_TAPS 20
// Only drops at least this steep count; swell and the rings of a thrown pebble stay far below.
#define FRONT_SLOPE 0.2
// Levels go into atomics as the bits of a positive float, which sort like the floats themselves.
#define FRONT_LIFT 64.0

// The lip in the swash stays short. Over water the roller spreads to a mean face angle of about
// 20 degrees in developed surf.
float frontWidth(float height, float strength) {
	return clamp(mix(1.5, 2.7, strength) * height + 0.05, 2.5 * pDx(), FRONT_REACH);
}

// Cubic B-spline in four bilinear taps, smooth to the second derivative.
vec4 frontSmooth(sampler2D t, vec2 uv) {
	vec2 size = vec2(textureSize(t, 0));
	vec2 p = uv * size - 0.5;
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 f2 = f * f;
	vec2 f3 = f2 * f;
	vec2 w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
	vec2 w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
	vec2 w3 = f3 / 6.0;
	vec2 w2 = 1.0 - w0 - w1 - w3;
	vec2 g0 = w0 + w1;
	vec2 g1 = w2 + w3;
	vec2 a = (i - 0.5 + w1 / g0) / size;
	vec2 c = (i + 1.5 + w3 / g1) / size;
	return (textureLod(t, vec2(a.x, a.y), 0.0) * g0.x + textureLod(t, vec2(c.x, a.y), 0.0) * g1.x) * g0.y
		+ (textureLod(t, vec2(a.x, c.y), 0.0) * g0.x + textureLod(t, vec2(c.x, c.y), 0.0) * g1.x) * g1.y;
}

// Coverage tapers the roller's strength at its edges, but not its velocity.
vec3 frontRoller(vec2 uv) {
	vec4 r = frontSmooth(uSimRgba16[simRead(RGBA16_ROLLER, PAIR_ROLLER)], uv);
	return vec3(r.xy / max(r.w, 0.01), r.z);
}

// ---- Foam drift (swash src/shaders/foam.wgsl, the solver's part) ----

#define FOAM_TURN_SPEED 1.22
#define FOAM_TURN_PERIOD 0.40
// The drift moves with the water smoothed over a few decimetres (this share of it), which brings
// the strain down to that of real swash foam, 0.3 to 0.6 per second.
#define FOAM_RAFT_FOLLOW 0.8

struct FoamTurn { vec2 a; vec2 b; vec2 weights; };

// Trace to the centres of two overlapping time intervals. Each phase is replaced only at zero
// weight, keeping travel and coordinates bounded.
FoamTurn foamTurn(vec2 p, vec2 velocity, float time, float scale, float period) {
	float t = time / period;
	float a = fract(t) - 0.5;
	float b = fract(t + 0.5) - 0.5;
	float w = smoothstep(0.0, 0.5, abs(a));
	vec2 travel = velocity * period;
	vec2 u = (p - a * travel) * scale + 31.0 * fract(floor(t) * 0.618034);
	vec2 v = (p - b * travel) * scale + 47.0 * fract(floor(t + 0.5) * 0.414214) + 71.0;
	return FoamTurn(u, v, normalize(vec2(1.0 - w, w)));
}

// Longest over shortest axis of the strain of a drift phase.
float foamStrainRatio(mat2 jac) {
	float det = jac[0].x * jac[1].y - jac[1].x * jac[0].y;
	float sum = dot(jac[0], jac[0]) + dot(jac[1], jac[1]);
	float root = sqrt(max(sum * sum - 4.0 * det * det, 0.0));
	float big = sqrt(max(0.5 * (sum + root), 1e-4));
	return big / max(sqrt(max(0.5 * (sum - root), 0.0)), 0.05 * big);
}

// Distance in metres between the drift samples that foamDriftRelax compares, for a step of dt.
float foamDriftReach(float dt) { return 0.094 * sqrt(dt * 60.0); }

// Relaxes the drift of both phases where the flow has stretched their pattern: towards the mean
// around it, harder the more a phase is drawn out, so its lace slips instead of tearing into
// threads. The reach grows with the step, so the slip per second does not depend on the frame rate.
vec4 foamDriftRelax(vec4 c, vec4 e, vec4 w, vec4 s, vec4 n, float reach) {
	vec4 gx = (e - w) / (2.0 * reach);
	vec4 gz = (s - n) / (2.0 * reach);
	float a = foamStrainRatio(mat2(vec2(1.0, 0.0) - gx.xy, vec2(0.0, 1.0) - gz.xy));
	float b = foamStrainRatio(mat2(vec2(1.0, 0.0) - gx.zw, vec2(0.0, 1.0) - gz.zw));
	vec2 k = 0.8 * smoothstep(vec2(1.6), vec2(3.0), vec2(a, b));
	return c + vec4(k.xx, k.yy) * (0.25 * (e + w + s + n) - c);
}

// Starts a drift phase anew (reset: bit 0 = A, bit 1 = B), always from zero. Foam that floats
// still or lies on the sand then carries the same pattern in both phases and stops changing.
vec4 foamDriftRestart(vec4 drift, uint reset) {
	return vec4((reset & 1u) != 0u ? vec2(0.0) : drift.xy, (reset & 2u) != 0u ? vec2(0.0) : drift.zw);
}

#endif
