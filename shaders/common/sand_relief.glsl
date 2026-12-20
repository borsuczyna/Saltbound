// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/sample.wgsl
//
// How to read the sand surface, in every pass and stage: the cubic B-spline through the cells of
// the main grid plus the fine relief around the visitor.
//
// height  R32_SAND of the main grid, covers the domain (G.sim.x metres) centred on the origin
// relief  uSandFine (binding 160), r32f with mips: metres to add to the spline surface of the
//         main grid. It repeats every G.detail.z metres and is valid around G.detail.xy; the fade
//         is applied here.
// window  G.detail: centre x, centre z, size in metres, texels per side (0: no fine relief)
// pixel   size of a pixel on the sand in metres, selects the mip level of the relief
//
// Slopes are (dh/dx, dh/dz); the normal is normalize(vec3(-slope.x, 1.0, -slope.y)).
#ifndef SAND_RELIEF_GLSL
#define SAND_RELIEF_GLSL

#include "sim_images.glsl"

layout(set=0, binding=160) uniform sampler2D uSandFine;

// ---- Tiles of the fine relief (binding 162), see shaders/sim/sand_relief ----

#define SAND_RELIEF_SIDE 32
#define SAND_RELIEF_MAX_TILES 16384
#define SAND_RELIEF_MAX_JOBS 4096

// Persistent state of a tile.
const uint SAND_RELIEF_CONTENT = 1u; // not flat
const uint SAND_RELIEF_LIVE = 2u;    // still sliding
const uint SAND_RELIEF_NEW = 4u;     // no body has been fitted into the sand here yet
const uint SAND_RELIEF_RUN = 8u;     // worked on in this step

#ifdef SAND_RELIEF_WRITABLE
layout(std430, set=0, binding=162) buffer SandReliefTiles {
#else
layout(std430, set=0, binding=162) readonly buffer SandReliefTiles {
#endif
	ivec4 moves[SAND_RELIEF_MAX_JOBS]; // the window moved: old tile xy, new tile zw (written by the CPU)
	uint args[4];                      // indirect dispatch of refine and store: x, y, z, unused
	uint state[SAND_RELIEF_MAX_TILES]; // per slot of the window
	uint marks[SAND_RELIEF_MAX_TILES]; // a trail of a stone reaches the tile in this step
	uint jobs[SAND_RELIEF_MAX_JOBS];   // slot | what to look at, see relief_pick.comp
} uRelief;

// ---- The window ----

bool sandReliefOn() { return G.detail.w > 0.5; }
float sandReliefSize() { return G.detail.z; }
float sandReliefTexel() { return G.detail.z / max(G.detail.w, 1.0); }
int sandReliefTiles() { return int(G.detail.w + 0.5) / SAND_RELIEF_SIDE; }

// Weight of the relief: 1 around the visitor, 0 at the edge of the window.
float sandFade(vec2 xz) {
	if (!sandReliefOn()) {
		return 0.0;
	}
	vec2 e = abs(xz - G.detail.xy) / G.detail.z;
	return 1.0 - smoothstep(0.40, 0.485, max(e.x, e.y));
}

// Has the tile of the relief at xz anything in it? Prints, holes and trails; flat tiles are not.
bool sandReliefEditedAt(vec2 xz) {
	if (sandFade(xz) <= 0.0) {
		return false;
	}
	int tiles = sandReliefTiles();
	ivec2 tile = ivec2(floor(xz / (float(SAND_RELIEF_SIDE) * sandReliefTexel())));
	ivec2 slot = tile & ivec2(tiles - 1);
	return (uRelief.state[slot.y * tiles + slot.x] & SAND_RELIEF_CONTENT) != 0u;
}

// ---- Sampling ----

// Cubic B-spline through the grid: (height, dh/dx, dh/dz). Four gathers, exact weights.
vec3 sandSpline(sampler2D height, vec2 xz, float domain) {
	vec2 n = vec2(textureSize(height, 0));
	vec2 p = (xz / domain + 0.5) * n - 0.5;
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 g = 1.0 - f;
	vec2 w0 = g * g * g / 6.0;
	vec2 w3 = f * f * f / 6.0;
	vec2 w1 = 2.0 / 3.0 - 0.5 * f * f * (2.0 - f);
	vec2 w2 = 1.0 - w0 - w1 - w3;
	vec2 d0 = -0.5 * g * g;
	vec2 d3 = 0.5 * f * f;
	vec2 d1 = 1.5 * f * f - 2.0 * f;
	vec2 d2 = -d0 - d1 - d3;

	// A gather returns the texels (0,1) (1,1) (1,0) (0,0) around its position.
	vec4 a = textureGather(height, i / n, 0);
	vec4 b = textureGather(height, (i + vec2(2.0, 0.0)) / n, 0);
	vec4 c = textureGather(height, (i + vec2(0.0, 2.0)) / n, 0);
	vec4 d = textureGather(height, (i + 2.0) / n, 0);
	vec4 r0 = vec4(a.w, a.z, b.w, b.z);
	vec4 r1 = vec4(a.x, a.y, b.x, b.y);
	vec4 r2 = vec4(c.w, c.z, d.w, d.z);
	vec4 r3 = vec4(c.x, c.y, d.x, d.y);

	vec4 wx = vec4(w0.x, w1.x, w2.x, w3.x);
	vec4 dx = vec4(d0.x, d1.x, d2.x, d3.x);
	vec4 row = vec4(dot(r0, wx), dot(r1, wx), dot(r2, wx), dot(r3, wx));
	vec4 rowd = vec4(dot(r0, dx), dot(r1, dx), dot(r2, dx), dot(r3, dx));
	vec4 wy = vec4(w0.y, w1.y, w2.y, w3.y);
	vec4 dy = vec4(d0.y, d1.y, d2.y, d3.y);
	return vec3(dot(row, wy), vec2(dot(rowd, wy), dot(row, dy)) * n / domain);
}

// Height of the B-spline alone in four filtered taps. The filter hardware rounds positions to
// 1/256 cell, good to a tenth of a millimetre.
float sandSplineQuick(sampler2D height, vec2 xz, float domain) {
	vec2 n = vec2(textureSize(height, 0));
	vec2 p = (xz / domain + 0.5) * n - 0.5;
	vec2 i = floor(p);
	vec2 f = p - i;
	vec2 g = 1.0 - f;
	vec2 w0 = g * g * g / 6.0;
	vec2 w3 = f * f * f / 6.0;
	vec2 w1 = 2.0 / 3.0 - 0.5 * f * f * (2.0 - f);
	vec2 s0 = w0 + w1;
	vec2 s1 = 1.0 - s0;
	vec2 a = (i - 0.5 + w1 / s0) / n;
	vec2 b = (i + 1.5 + w3 / s1) / n;
	return (textureLod(height, a, 0.0).x * s0.x + textureLod(height, vec2(b.x, a.y), 0.0).x * s1.x) * s0.y
		+ (textureLod(height, vec2(a.x, b.y), 0.0).x * s0.x + textureLod(height, b, 0.0).x * s1.x) * s1.y;
}

float sandReliefLod(float pixel) {
	float texel = sandReliefTexel();
	return clamp(log2(max(pixel, texel) / texel), 0.0, float(textureQueryLevels(uSandFine)) - 1.0);
}

// Fine relief: (offset, dh/dx, dh/dz), faded out at the edge of the window.
vec3 sandRelief(vec2 xz, float pixel) {
	float fade = sandFade(xz);
	if (fade <= 0.0) {
		return vec3(0.0);
	}
	float size = G.detail.z;
	float lod = sandReliefLod(pixel);
	float e = 0.5 * sandReliefTexel() * exp2(lod);
	// Four taps, half a texel off: the mean is smooth, the differences are the slope.
	float a = textureLod(uSandFine, (xz + vec2(-e, -e)) / size, lod).x;
	float b = textureLod(uSandFine, (xz + vec2(e, -e)) / size, lod).x;
	float c = textureLod(uSandFine, (xz + vec2(-e, e)) / size, lod).x;
	float d = textureLod(uSandFine, (xz + vec2(e, e)) / size, lod).x;
	return fade * vec3(0.25 * (a + b + c + d), 0.5 * vec2(b + d - a - c, c + d - a - b) / (2.0 * e));
}

// The main grid alone: (height, dh/dx, dh/dz).
vec3 sandMainSurface(vec2 xz) {
	return sandSpline(uSimR32[simSandSlot()], xz, G.sim.x);
}

// Complete surface: (height, dh/dx, dh/dz).
vec3 sandSurface(vec2 xz, float pixel) {
	return sandMainSurface(xz) + sandRelief(xz, pixel);
}

// Height alone in five taps, for marching towards the sun or along a view ray.
float sandQuickHeight(vec2 xz, float pixel) {
	float h = sandSplineQuick(uSimR32[simSandSlot()], xz, G.sim.x);
	float fade = sandFade(xz);
	if (fade <= 0.0) {
		return h;
	}
	return h + fade * textureLod(uSandFine, xz / G.detail.z, sandReliefLod(pixel)).x;
}

float sandSurfaceHeight(vec2 xz) {
	return sandSurface(xz, 0.0).x;
}

vec2 sandSurfaceSlope(vec2 xz) {
	return sandSurface(xz, 0.0).yz;
}

vec3 sandSurfaceNormal(vec2 xz) {
	vec2 slope = sandSurfaceSlope(xz);
	return normalize(vec3(-slope.x, 1.0, -slope.y));
}

#endif
