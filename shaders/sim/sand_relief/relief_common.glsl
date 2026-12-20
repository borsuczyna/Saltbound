// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/detail.wgsl (bindings, parameters and addressing)
//
// Fine relief around the visitor: toes, finger grooves, sharp prints and the trails behind pebbles.
// The field stores metres to add to the spline surface of the main grid. It repeats every window
// width, so moving the window only touches the strip that enters. Tiles of 32 x 32 texels are
// worked on when something happens in them. New values go to a buffer first: all tiles see the
// same old state.
//
// Bodies near the centre of the window cut the visible surface at their underside. The sand they
// cut away goes to the main grid, which puts it down around them (sand in transit, see
// sand_evolve.comp). Fixed bodies cut nothing, see sandFrozen in sand_law.glsl.
//
// Texels are counted from the world origin: texel t covers [t, t + 1) * texel, tile k the texels
// 32 k .. 32 k + 31, and both are stored at their place modulo the window (toroidal).
//
// Shared by the relief passes. Push constants: p3.w = parity mask (after this step of the sand).
#ifndef RELIEF_COMMON_GLSL
#define RELIEF_COMMON_GLSL

#define SAND_RELIEF_WRITABLE
#include "sand_grid_common.glsl"
#include "sand_relief.glsl"

layout(set=0, binding=161, r32f) uniform image2D iSandRelief[4]; // the mips of uSandFine

// Values of the tiles worked on in this step, 1024 per job, written before they are stored.
layout(std430, set=0, binding=163) buffer SandReliefFresh {
	float fresh[];
} uFresh;

// Tiles that left the window, 16 bit per texel.
#define SAND_RELIEF_BANK 8192
#define SAND_RELIEF_PAGES 768
layout(std430, set=0, binding=164) buffer SandReliefBank {
	uint head;                                       // next place, counts on and wraps
	uint pad[3];
	vec2 owner[SAND_RELIEF_BANK];                    // place -> page + 1 (+ 0.5: NEW), wiping when it was saved
	uint pages[SAND_RELIEF_PAGES * SAND_RELIEF_PAGES]; // tile of the domain -> place in the bank + 1
	uint bank[SAND_RELIEF_BANK * 512];
} uBank;

const int SAND_RELIEF_EDGE = 36;      // tile and a border of two
const uint SAND_RELIEF_AREA = 1024u;
const uint SAND_RELIEF_REGION = 1296u;

// What a job has to look at.
const uint SAND_JOB_NOW = 0x10000u;
const uint SAND_JOB_TOOL = 0x20000u;
const uint SAND_JOB_WET = 0x40000u;
const uint SAND_JOB_STONES = 0x80000u;
const uint SAND_JOB_EMBED = 0x100000u;  // fit the sand to bodies that were placed, not dropped
const uint SAND_JOB_HIDDEN = 0x200000u; // the main grid took something over or left something out

const float SAND_RELIEF_QUANTUM = 2.0e-5; // m per step in the bank: 16 bit reach +-0.655 m, for walls and towers
const float SAND_RELIEF_FLAT = 4.0e-5;    // smaller values are dropped
// Height changes in iSandFineChange and iSandCellChange: metres per step over one texel.
const float SAND_CHANGE_UNIT = 1.0e-6;

// ---- Parameters (uSimParams.relief) ----

float rDomain() { return uSimParams.relief.a.x; }
float rTexel() { return uSimParams.relief.a.y; }
float rCell() { return uSimParams.relief.a.z; }
float rDt() { return uSimParams.relief.a.w; }
float rPace() { return uSimParams.relief.b.x; }
vec2 rCentre() { return uSimParams.relief.b.yz; }
float rMapped() { return uSimParams.relief.b.w; }
ivec2 rOrigin() { return ivec2(floor(uSimParams.relief.c.xy + 0.5)); }
int rTiles() { return int(uSimParams.relief.c.z + 0.5); }
int rPages() { return int(uSimParams.relief.c.w + 0.5); }
uint rMaxJobs() { return uint(uSimParams.relief.d.x + 0.5); }
uint rBankSize() { return uint(uSimParams.relief.d.y + 0.5); }
uint rFrame() { return uint(uSimParams.relief.d.z + 0.5); }
bool rBodies() { return uSimParams.relief.d.w > 0.5; }
uint rBoulderCount() { return uint(uSimParams.relief.e.x + 0.5); }
bool rSettle() { return uSimParams.relief.e.y > 0.5; }
int rMainTiles() { return int(uSimParams.relief.e.z + 0.5); }
int rExcessWide() { return int(uSimParams.relief.e.w + 0.5); }

// ---- Addressing ----

uint reliefSlotOf(ivec2 tile) {
	ivec2 t = tile & ivec2(rTiles() - 1);
	return uint(t.y * rTiles() + t.x);
}

ivec2 reliefTileAt(ivec2 slot) {
	ivec2 o = rOrigin();
	return o + ((slot - o) & ivec2(rTiles() - 1));
}

bool reliefInWindow(ivec2 tile) {
	ivec2 r = tile - rOrigin();
	return all(greaterThanEqual(r, ivec2(0))) && all(lessThan(r, ivec2(rTiles())));
}

vec2 reliefTexelWorld(ivec2 t) { return (vec2(t) + 0.5) * rTexel(); }
vec2 reliefUv(vec2 xz) { return xz / rDomain() + 0.5; }
vec2 reliefBodyUv(vec2 xz) { return (xz - rCentre()) / rMapped() + 0.5; }
ivec2 reliefTexelSlot(ivec2 t) { return t & ivec2(rTiles() * SAND_RELIEF_SIDE - 1); }

// Index of a tile within the domain, or -1 outside.
int reliefPage(ivec2 tile) {
	ivec2 t = tile + rPages() / 2;
	return all(greaterThanEqual(t, ivec2(0))) && all(lessThan(t, ivec2(rPages()))) ? t.y * rPages() + t.x : -1;
}

vec2 reliefTileCentre(ivec2 tile) { return (vec2(tile) + 0.5) * float(SAND_RELIEF_SIDE) * rTexel(); }

// ---- What the passes read of the main grid ----

// The main grid after this step, and before it.
int reliefHeightNow() { return simRead(R32_SAND, PAIR_SAND); }
int reliefHeightOld() { return simWrite(R32_SAND, PAIR_SAND); }
vec3 reliefSpline(vec2 p) { return sandSpline(uSimR32[reliefHeightNow()], p, rDomain()); }
vec3 reliefSplineOld(vec2 p) { return sandSpline(uSimR32[reliefHeightOld()], p, rDomain()); }
vec3 reliefSplineHidden(vec2 p) { return sandSpline(uSimRg32[RG32_HIDDEN], p, rDomain()); }
float reliefHeightLinear(vec2 uv) { return textureLod(uSimR32[reliefHeightNow()], uv, 0.0).x; }
float reliefHeightOldLinear(vec2 uv) { return textureLod(uSimR32[reliefHeightOld()], uv, 0.0).x; }

// ---- The fine body map (sand_body_fine.comp) ----
//
// It wraps around: world texel t is stored at t modulo its size. reliefBodyUv tells whether a place
// lies in it (0..1 over the mapped square around the centre); the readers take world positions.

ivec2 reliefBodySlot(ivec2 t) { return t & (textureSize(uSimRgba16[RGBA16_BODIES_FINE], 0) - 1); }

// The four texels from world texel `base`, in the order of textureGather: (0,1) (1,1) (1,0) (0,0).
vec4 reliefBodyQuad(ivec2 base, int channel) {
	return vec4(
		texelFetch(uSimRgba16[RGBA16_BODIES_FINE], reliefBodySlot(base + ivec2(0, 1)), 0)[channel],
		texelFetch(uSimRgba16[RGBA16_BODIES_FINE], reliefBodySlot(base + ivec2(1, 1)), 0)[channel],
		texelFetch(uSimRgba16[RGBA16_BODIES_FINE], reliefBodySlot(base + ivec2(1, 0)), 0)[channel],
		texelFetch(uSimRgba16[RGBA16_BODIES_FINE], reliefBodySlot(base), 0)[channel]);
}

// Position of xz among the texel centres of the fine body map, in world texels.
vec2 reliefBodyTexel(vec2 xz) { return xz / rTexel() - 0.5; }

// Underside of the bodies in the fine map at xz: (share of the four texels that hold one, height).
vec2 reliefUnderside(vec2 xz) {
	vec2 p = reliefBodyTexel(xz);
	return sandUndersideOf(reliefBodyQuad(ivec2(floor(p)), 0), fract(p));
}

// Top of the fixed bodies at xz, as reliefUnderside looks at it: the highest in the four texels
// around it, metres above the undisturbed beach, -1000 where there is none.
float reliefFixedTop(vec2 xz) {
	vec4 g = reliefBodyQuad(ivec2(floor(reliefBodyTexel(xz))), 1);
	float v = min(min(g.x, g.y), min(g.z, g.w));
	return v < 500.0 ? -v : -1000.0;
}

// The lowest underside of the bodies in the four texels around xz (1000 where there is none).
float reliefLowestUnderside(vec2 xz) {
	vec4 g = reliefBodyQuad(ivec2(floor(reliefBodyTexel(xz))), 0);
	return min(min(g.x, g.y), min(g.z, g.w));
}

// ---- Transit ----

// Place of cell c in the half of the transit grid that the next step of the main grid reads.
int reliefExcessAt(ivec2 c) { return sandExcessOut(c); }

#endif
