// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/grid.wgsl (parameters, bindings and helpers of the grid passes)
//
// The sand surface on the main grid. Work is done in tiles of 16 x 16 cells that sleep when nothing
// changes. A tile reads a border of four cells, runs four explicit steps in workgroup memory and
// writes its own cells: the result equals four passes over the whole grid. Both sides of a face
// evaluate the same flux, so sand is neither made nor lost.
//
// Bodies: sand pressed below a body pushes out towards the edges of its print. On the main grid the
// excess above its underside (plus the bearing) supplies that pressure. Near the visitor, what
// remains after the slides of a step stays in transit (uTransit), out of sight, and is put down
// around the body over the next steps, ahead of a body that moves and beside it, never into the
// furrow it leaves (sandAhead, sandOnward). It leaves the body only as transit and lands on open sand
// no steeper than the angle of repose (sandLands). The fine relief cuts the exact print (see
// shaders/sim/sand_relief) and hands what it cuts back to this grid through the same transit. Fixed
// bodies print nothing: the sand they stand in is frozen (sandFrozen in sand_law.glsl).
//
// Shared by sand_init, sand_touch, sand_scan, sand_list and sand_evolve. Push constants: p3.w =
// parity mask.
#ifndef SAND_GRID_COMMON_GLSL
#define SAND_GRID_COMMON_GLSL

#define SIM_PASS
#include "sim_images.glsl"
#include "sim_params.glsl"
#include "swash_noise.glsl"
#include "sand_law.glsl"
#include "ground_soil.glsl"
#include "soil_law.glsl"
#include "sand_shapes.glsl"
#include "sand_tiles.glsl"

// ---- Parameters (uSimParams.sand) ----

float pDomain() { return uSimParams.sand.a.x; }
float pSize() { return uSimParams.sand.a.y; }
float pDx() { return uSimParams.sand.a.z; }
float pDt() { return uSimParams.sand.a.w; }
float pSeaLevel() { return uSimParams.sand.b.x; }
float pFilmTime() { return uSimParams.sand.b.y; }
float pTransport() { return uSimParams.sand.b.z; }
float pLevelling() { return uSimParams.sand.b.w; }
float pScour() { return uSimParams.sand.c.x; }
float pRecovery() { return uSimParams.sand.c.y; }
float pPace() { return uSimParams.sand.c.z; }
float pReach() { return uSimParams.sand.c.w; }
float pWake() { return uSimParams.sand.d.x; }
uint pFrame() { return uint(uSimParams.sand.d.y + 0.5); }
bool pWakeAll() { return uSimParams.sand.d.z > 0.5; }
bool pSettle() { return uSimParams.sand.d.w > 0.5; }
bool pBodies() { return uSimParams.sand.e.x > 0.5; }
uint pMoverCount() { return uint(uSimParams.sand.e.y + 0.5); }
vec2 pMap() { return uSimParams.sand.f.xy; }
float pMapHalf() { return uSimParams.sand.f.z; }
int pExcessWide() { return int(uSimParams.sand.f.w + 0.5); }
// Half of the transit grid this step reads (the other one it writes).
int pTransitIn() { return int(uSimParams.sand.g.x + 0.5); }
bool pRelief() { return uSimParams.sand.g.y > 0.5; }

// ---- Sand in transit ----

// Two halves of a toroidal grid of excessWide^2 cells around the fine body map, in steps of
// 1 / SAND_EXCESS metres over one cell (integer atomics, nothing is lost by rounding). Behind them two
// more halves of the same layout hold the soil in transit: the same steps weighted by the soil share
// of the sand they belong to, so the sand keeps its soil on the way (sandTransitSoil).
layout(std430, set=0, binding=165) buffer SandTransit {
	int excess[];
} uTransit;

const float SAND_EXCESS = 16777216.0;

int sandExcessSlot(ivec2 c) {
	int m = pExcessWide() - 1;
	return (c.y & m) * pExcessWide() + (c.x & m);
}

int sandExcessIn(ivec2 c) { return uTransit.excess[pTransitIn() * pExcessWide() * pExcessWide() + sandExcessSlot(c)]; }
int sandExcessOut(ivec2 c) { return (1 - pTransitIn()) * pExcessWide() * pExcessWide() + sandExcessSlot(c); }

// Place of the soil of a place of the transit grid (sandExcessOut or the read half).
int sandExcessSoil(int place) { return place + 2 * pExcessWide() * pExcessWide(); }

// Soil share of the sand in transit that reaches cell c in this step (of what is taken back where it
// is less than none), 0 where none.
float sandTransitSoil(ivec2 c) {
	int sand = sandExcessIn(c);
	if (sand == 0) {
		return 0.0;
	}
	int soil = uTransit.excess[sandExcessSoil(pTransitIn() * pExcessWide() * pExcessWide() + sandExcessSlot(c))];
	return clamp(float(soil) / float(sand), 0.0, 1.0);
}

// Books `amount` (in units of SAND_EXCESS) with the soil share `soil` at a place of the transit grid.
void sandTransitAdd(int place, int amount, float soil) {
	atomicAdd(uTransit.excess[place], amount);
	int share = int(round(float(amount) * clamp(soil, 0.0, 1.0)));
	if (share != 0) {
		atomicAdd(uTransit.excess[sandExcessSoil(place)], share);
	}
}

// ---- The grid ----

int sandSize() { return int(pSize() + 0.5); }
ivec2 sandLast() { return ivec2(sandSize() - 1); }
int sandHeightIn() { return simRead(R32_SAND, PAIR_SAND); }
int sandStateIn() { return simRead(RGBA16_SAND_STATE, PAIR_SAND_STATE); }
int groundIn() { return simRead(RGBA32_GROUND, PAIR_GROUND); }

float loadHeight(ivec2 c) { return texelFetch(uSimR32[sandHeightIn()], clamp(c, ivec2(0), sandLast()), 0).x; }
vec4 loadState(ivec2 c) { return texelFetch(uSimRgba16[sandStateIn()], clamp(c, ivec2(0), sandLast()), 0); }
float sampleHeight(vec2 uv) { return textureLod(uSimR32[sandHeightIn()], uv, 0.0).x; }
vec4 sampleState(vec2 uv) { return textureLod(uSimRgba16[sandStateIn()], uv, 0.0); }
// Ground: x water table, y foot of the slopes around, z wiping so far, w loss against the origin.
vec4 sampleGround(vec2 uv) { return textureLod(uSimRgba32[groundIn()], uv, 0.0); }
// Origin: x undisturbed height, y distance to the mean shoreline (positive inland).
vec2 sampleOrigin(vec2 uv) { return textureLod(uSimRg32[RG32_ORIGIN], uv, 0.0).xy; }
float sampleDepth(vec2 uv) { return textureLod(uSimRgba32[simRead(RGBA32_WATER, PAIR_WATER)], uv, 0.0).x; }
vec2 sampleFlow(vec2 uv) { return textureLod(uSimRgba16[RGBA16_FLOW], uv, 0.0).xy; }

vec2 sandCellWorld(ivec2 c) { return ((vec2(c) + 0.5) / pSize() - 0.5) * pDomain(); }
vec2 sandCellUv(ivec2 c) { return (vec2(c) + 0.5) / pSize(); }

// Where the beach dries sooner or later, 0..1, and the uneven edge of the damp band, m.
float sandPatches(vec2 p) {
	return clamp(0.5 + 0.42 * gnoise(p * 1.3 + 7.0) + 0.30 * gnoise(p * 5.2) + 0.16 * gnoise(p * 19.0), 0.0, 1.0);
}

float sandUneven(vec2 p) { return 0.05 * (sandPatches(p) - 0.5); }

// Moisture of the sand a cut lays bare at cell uv, h: its height now, see sandBare.
float sandBareAt(vec2 uv, float h) {
	float origin = sampleOrigin(uv).x;
	float table = sampleGround(uv).x;
	return sandBare(h - table, origin - table, origin - h);
}

// Height change by all tools in this step, averaged over the cell around p; h: its height before them.
float sandToolAt(vec2 p, float h) {
	float tool = 0.0;
	for (uint o = 0u; o < sandOpCount(); o++) {
		if (sandOpDistance(o, p) < sandOpB(o).w + pDx()) {
			tool += sandOpCell(o, p, pDx(), uSandTiles.feel[o], h);
		}
	}
	return tool;
}

// Depth the spade takes in this step at p (m, positive), averaged over the cell; h: its height before
// the tools. Only this goes into the hands: feet, furrows and hollows move sand on the ground.
float sandDugAt(vec2 p, float h) {
	float dug = 0.0;
	for (uint o = 0u; o < sandOpCount(); o++) {
		if (sandOpKind(o) == SAND_DIG && sandOpDistance(o, p) < sandOpB(o).w + pDx()) {
			dug -= min(sandOpCell(o, p, pDx(), uSandTiles.feel[o], h), 0.0);
		}
	}
	return dug;
}

// Sand the pour of the tools lays down in this step at p (x, m) and the soil in it (y, m): the soil
// share the player's hands carry (tools[3k + 2].z of a pour). Every other tool moves the sand of the
// place it works, which keeps its own soil.
vec2 sandPourAt(vec2 p, float h) {
	vec2 gain = vec2(0.0);
	for (uint o = 0u; o < sandOpCount(); o++) {
		if (sandOpKind(o) != SAND_POUR || !(sandOpDistance(o, p) < sandOpB(o).w + pDx())) {
			continue;
		}
		float laid = max(sandOpCell(o, p, pDx(), uSandTiles.feel[o], h), 0.0);
		gain += vec2(laid, laid * clamp(sandOpC(o).z, 0.0, 1.0));
	}
	return gain;
}

// Underside of the bodies above cell c plus the bearing, 1000 where there is none, and the top of a
// fixed body among them, -1000 where there is none.
vec2 sandBodyAt(ivec2 c, vec2 uv) {
	if (!pBodies()) {
		return vec2(1000.0, -1000.0);
	}
	ivec2 size = textureSize(uSimRgba16[RGBA16_BODIES], 0);
	ivec2 at = c * size / ivec2(sandSize());
	vec4 body = texelFetch(uSimRgba16[RGBA16_BODIES], at, 0);
	float low = min(body.x, body.y);
	if (low >= 500.0) {
		return vec2(1000.0, -1000.0);
	}
	float beach = sampleOrigin(uv).x;
	return vec2(low + beach + SAND_BEARING, beach - body.z);
}

// Is this the area where bodies cut exact prints? Sand below a body is kept in transit only here. It
// is picked up again in a wider area, so that none is lost when the area moves on by up to a few
// metres in one step.
bool sandOnMap(vec2 p) { return pRelief() && pBodies() && all(lessThan(abs(p - pMap()), vec2(pMapHalf()))); }
bool sandInTransit(vec2 p) { return pRelief() && all(lessThan(abs(p - pMap()), vec2(0.49 * float(pExcessWide()) * pDx()))); }

// Nearest moving body that reaches p: its velocity over the ground (m/s) and reach (m), zero where none.
// A body that has just been put down or is still sinking counts as moving for a moment (AFTERMATH).
vec3 sandMoverAt(vec2 p) {
	float best = 1.0e9;
	vec3 found = vec3(0.0);
	for (uint k = 0u; k < pMoverCount(); k++) {
		vec4 m = uSimParams.movers[k];
		float d = distance(p, m.xz);
		if (d < m.w + pDx() && d < best) {
			best = d;
			found = vec3(uSimParams.motions[k].xy, m.w);
		}
	}
	return found;
}

vec2 sandMotionAt(vec2 p) { return sandMoverAt(p).xy; }
float sandReachAt(vec2 p) { return sandMoverAt(p).z; }

// The one deliberate exception to "neither made nor lost". Sand that a body presses down packs in
// part below it instead of being pushed out. Vesic (1973) sorts the failure of sand under a footing
// by its density: dense sand heaves up beside it, loose sand fails by punching, where the footing
// sinks by packing the sand below it. The share that packs, by the packing w of the cell: all of it in
// loose sand, three quarters in the grown beach, a quarter where a hand patted it, none where it was
// stamped. A unit of w takes SAND_PACKING times the reach of the body in metres of sinking.
float sandPacks(float w) { return smoothstep(-0.8, 0.4, w); }
const float SAND_PACKING = 0.12;

// A body that is dragged through the sand pushes it ahead and aside, as a plough does (Sumner et al.,
// "Animating sand, mud, and snow", 1999, move what a body displaces to the edge of its print; here
// only to the edges it moves towards). Sand in transit that would land in the furrow behind a moving
// body goes on with it: the direction it goes on in, zero where it lands here.
vec2 sandOnward(vec2 p) {
	for (uint k = 0u; k < pMoverCount(); k++) {
		vec2 v = uSimParams.motions[k].xy;
		float speed = length(v);
		if (speed < 0.03) {
			continue;
		}
		vec4 m = uSimParams.movers[k];
		vec2 dir = v / speed;
		vec2 d = p - m.xz;
		float along = dot(d, dir);
		if (along < 0.0 && along > -1.5 * m.w - 2.0 * pDx() && abs(d.x * dir.y - d.y * dir.x) < 0.8 * m.w) {
			return dir;
		}
	}
	return vec2(0.0);
}

// Slope of repose (tan) of the sand a body pushes out: loose, sheared through, 31 degrees.
const float SAND_SPILL = 0.6;

// The neighbours of an open cell as last step left them. low: height of the lowest one whose sand no
// body lies on, 1e9 where there is none; step: the way to it, or back under the stone in a blind
// pocket. top: the lowest surface of a loose body that lies on a neighbour, 1e9 where none does.
struct SandAround {
	float low;
	vec2 step;
	float top;
};

SandAround sandAround(ivec2 c) {
	ivec2 last = sandLast();
	vec2 solids = vec2(textureSize(uSimRgba16[RGBA16_SOLIDS], 0));
	SandAround a = SandAround(1.0e9, vec2(0.0), 1.0e9);
	float contact = 1.0e9;
	for (int k = 0; k < 4; k++) {
		ivec2 o = k < 2 ? (k == 0 ? ivec2(1, 0) : ivec2(-1, 0)) : (k == 2 ? ivec2(0, 1) : ivec2(0, -1));
		ivec2 n = c + o;
		if (any(lessThan(n, ivec2(0))) || any(greaterThan(n, last))) {
			continue;
		}
		float y = loadHeight(n);
		vec2 uv = sandCellUv(n);
		vec2 body = sandBodyAt(n, uv);
		if (!(body.x < y + 0.06) || (body.y > -500.0 && y >= body.y - SAND_HELD)) {
			if (y < a.low) {
				a.low = y;
				a.step = vec2(o);
			}
		} else if (body.y < -500.0) {
			// The only way out of a gap surrounded by the print is through the sand under the stone.
			if (y < contact) {
				contact = y;
				if (a.low > 1.0e8) {
					a.step = vec2(o);
				}
			}
			// r of the solid map is the top of what stands there; below the underside it missed the body.
			float top = texelFetch(uSimRgba16[RGBA16_SOLIDS], ivec2(uv * solids), 0).x;
			if (top > body.x) {
				a.top = min(a.top, top);
			}
		}
	}
	// Even if the coarser solid map missed the whole edge, the sand in contact with it is known.
	if (a.top > 1.0e8) {
		a.top = contact;
	}
	return a;
}

// Height supported at an outlet of the print. Displaced sand settles at the angle of repose over the
// lowest neighbour, including the flank of a body (Sumner et al., "Animating sand, mud, and snow", 1999).
float sandSpillHeight(SandAround a) {
	return min(a.low, a.top) + SAND_SPILL * pDx();
}

// How much of the transit lands on open sand. What cannot stand on the flank runs on to the lowest
// open neighbour unless that lies higher still. In a blind pocket none lands, and a.step sends the
// load back under the stone (end of sand_evolve.comp). Taken (negative) transit lands.
int sandLandsWith(SandAround a, float h, int given) {
	if (given <= 0) {
		return given;
	}
	if (a.low > 1.0e8) {
		return 0;
	}
	float room = max(sandSpillHeight(a), a.low) - h;
	return min(int(floor(clamp(room, 0.0, float(given) / SAND_EXCESS) * SAND_EXCESS)), given);
}

int sandLands(ivec2 c, float h, int given) { return sandLandsWith(sandAround(c), h, given); }

// Books `amount` (in units of SAND_EXCESS) as transit at cell c, the share `go` (0..1 per axis, signed
// by direction) one cell further along each axis. soil: the soil share of that sand.
void sandCarry(ivec2 c, int amount, vec2 go, float soil) {
	int ax = int(float(amount) * min(abs(go.x), 1.0));
	int az = int(float(amount) * min(abs(go.y), 1.0 - min(abs(go.x), 1.0)));
	if (ax != 0) {
		sandTransitAdd(sandExcessOut(c + ivec2(go.x > 0.0 ? 1 : -1, 0)), ax, soil);
	}
	if (az != 0) {
		sandTransitAdd(sandExcessOut(c + ivec2(0, go.y > 0.0 ? 1 : -1)), az, soil);
	}
	if (amount - ax - az != 0) {
		sandTransitAdd(sandExcessOut(c), amount - ax - az, soil);
	}
}

#endif
