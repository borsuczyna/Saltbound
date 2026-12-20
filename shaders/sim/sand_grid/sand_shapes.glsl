// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/shapes.wgsl
//
// Hand tools and feet as functions of position. Every tool moves sand from one place to another: the
// integral of its height change over the plane is zero, except for `pour`, which adds a volume, and
// `dig`, which takes one. The constants come from the closed integrals of the profiles.
//
// tools[3k]     stroke: start xz, end xz. foot, mound, lump: position, heading x, z
// tools[3k + 1] radius (foot: length), amount in metres (dig, pour: volume in m3 this step), kind, reach
// tools[3k + 2] 1 = first frame of a stroke (lump: 1 + packing), seed, mirror or moisture (pour: soil
//               share of the poured sand, sandPourAt), stretch
//
// dig:  the spade takes `volume` with a soft brush around the stroke (sandSoft); the walls of the
//       hollow then slide to the angle the sand they lay bare can stand, so a hole that gets deeper
//       also gets wider, as a real one does.
// pour: lays `volume` down with the same soft brush; the heap slides to its angle of repose.
// The spade takes nothing where the roots of a tree hold the sand (sand_roots.glsl); what it takes is
// booked as it is stored, so the volume stays exact.
// Requires sim_params.glsl.
#ifndef SAND_SHAPES_GLSL
#define SAND_SHAPES_GLSL

#include "sand_roots.glsl"

const uint SAND_DIG = 0u;
const uint SAND_POUR = 1u;
const uint SAND_SMOOTH = 2u;
const uint SAND_PRESS = 3u;
const uint SAND_GROOVE = 4u;
const uint SAND_FOOT = 5u;
const uint SAND_MOUND = 6u;
const uint SAND_RILL = 7u;
const uint SAND_LUMP = 8u;

uint sandOpCount() { return uint(uSimParams.sand.e.z + 0.5); }
vec4 sandOpA(uint k) { return uSimParams.tools[3u * k]; }
vec4 sandOpB(uint k) { return uSimParams.tools[3u * k + 1u]; }
vec4 sandOpC(uint k) { return uSimParams.tools[3u * k + 2u]; }
uint sandOpKind(uint k) { return uint(sandOpB(k).z + 0.5); }

float sandSegment(vec2 p, vec2 a, vec2 b) {
	vec2 ab = b - a;
	float t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-8), 0.0, 1.0);
	return distance(p, a + ab * t);
}

// Distance from p to the stroke; feet, heaps and lumps count as points.
float sandOpDistance(uint k, vec2 p) {
	vec4 a = sandOpA(k);
	uint kind = sandOpKind(k);
	if (kind == SAND_FOOT || kind == SAND_MOUND || kind == SAND_LUMP) {
		return distance(p, a.xy);
	}
	return sandSegment(p, a.xy, a.zw);
}

// The soft brush of the spade and the pour: (1 - x^2)^2 of the distance x from the stroke in units
// of the reach, smooth down to nothing with no slope at its edge, so that neither leaves a step or a
// rim; the slide of the sand (sandSlide) then lets the hollow or the heap settle at the angle the sand
// can stand. Its area over a stroke of length L is pi R^2 / 3 + 16/15 L R: the gain sand_touch.comp
// sets is the volume of this step over it, so the spade takes and the pour lays down exactly the
// volume it was given (to the quadrature of sandOpCell, far below a per mille).
float sandSoft(uint k, vec2 p) {
	vec4 a = sandOpA(k);
	float x = sandSegment(p, a.xy, a.zw) / sandOpB(k).w;
	float c = max(1.0 - x * x, 0.0);
	return c * c;
}

float sandSoftArea(uint k) {
	vec4 a = sandOpA(k);
	float reach = sandOpB(k).w;
	return 3.14159265 / 3.0 * reach * reach + 16.0 / 15.0 * distance(a.xy, a.zw) * reach;
}

// Rounded dent of depth 1 with low, wide shoulders: the sand pushed aside spreads over three radii
// beside the furrow, (t^2 (1 - t)^3), so a stroke leaves soft banks and no rim. The sand of a stroke
// goes to its two sides, that of a single dent all around; the gains make both come out even:
// 8/15 = BESIDE W / 60 and 1/6 = AROUND W (1/60 + W/140) for shoulders W radii wide.
const float SAND_SHOULDER = 3.0;
const float SAND_BESIDE = 10.6667;
const float SAND_AROUND = 1.4583;

float sandDent(float x, float gain) {
	if (x < 1.0) {
		float c = 1.0 - x * x;
		return -c * c;
	}
	float t = min((x - 1.0) / SAND_SHOULDER, 1.0);
	float s = 1.0 - t;
	return gain * t * t * s * s * s;
}

float sandEllipse(vec2 p, vec2 c, vec2 r, float turn) {
	float k = cos(turn);
	float s = sin(turn);
	vec2 d = p - c;
	vec2 q = vec2(k * d.x + s * d.y, -s * d.x + k * d.y) / r;
	float a = length(q);
	return a * (a - 1.0) / (length(q / r) + 1e-5);
}

float sandBlend(float a, float b, float k) {
	float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
	return mix(b, a, h) - k * h * (1.0 - h);
}

// Bare foot of length 1 and depth 1: x points to the toes, y to the inner side. toes: 0..1, how
// clearly they show.
float sandFoot(vec2 p, float toes) {
	float heel = sandEllipse(p, vec2(-0.36, 0.004), vec2(0.135, 0.108), 0.0);
	float ball = sandEllipse(p, vec2(0.145, 0.012), vec2(0.108, 0.178), -0.26);
	float arch = sandEllipse(p, vec2(-0.08, -0.070), vec2(0.26, 0.058), -0.05);
	float sole = sandBlend(sandBlend(heel, arch, 0.06), ball, 0.07);
	vec2 h = p - vec2(-0.36, 0.0);
	vec2 b = p - vec2(0.16, 0.02);
	float load = max(exp(-dot(h, h) / 0.035), 0.9 * exp(-(b.x * b.x / 0.02 + b.y * b.y / 0.06)));
	float deep = smoothstep(0.0, 0.055, -sole) * (0.46 + 0.54 * load);
	float edge = sole;
	float t1 = sandEllipse(p, vec2(0.395, 0.100), vec2(0.066, 0.049), -0.10);
	float t2 = sandEllipse(p, vec2(0.420, 0.026), vec2(0.042, 0.031), -0.05);
	float t3 = sandEllipse(p, vec2(0.398, -0.036), vec2(0.038, 0.029), 0.05);
	float t4 = sandEllipse(p, vec2(0.356, -0.089), vec2(0.035, 0.028), 0.15);
	float t5 = sandEllipse(p, vec2(0.300, -0.136), vec2(0.032, 0.027), 0.28);
	vec4 press = vec4(0.92, 0.74, 0.68, 0.62) * smoothstep(vec4(0.0), vec4(0.024), -vec4(t1, t2, t3, t4));
	float tips = max(max(max(press.x, press.y), max(press.z, press.w)), 0.58 * smoothstep(0.0, 0.024, -t5));
	deep = max(deep, tips * toes);
	edge = min(edge, min(min(min(t1, t2), min(t3, t4)), t5));
	float t = clamp(edge / 0.15, 0.0, 1.0);
	float s = 1.0 - t;
	return -deep + mix(9.442, 10.687, toes) * t * t * s * s * s;
}

// Heap of a sand ball that came apart, or the hollow a handful was taken from: height 1 in the
// middle, flat on top, a wobbly outline of radius 1, stretched by `stretch` along the heading.
const float SAND_MOUND_K = 1.5;

float sandMound(vec2 d, vec2 heading, float seed, float stretch) {
	vec2 along = dot(heading, heading) > 0.25 ? heading : vec2(1.0, 0.0);
	vec2 q = vec2(dot(d, along) / (1.0 + stretch), dot(d, vec2(-along.y, along.x)));
	float turn = atan(q.y, dot(q, q) < 1e-12 ? 1.0 : q.x);
	float u = length(q) / (1.0 + 0.12 * sin(3.0 * turn + seed) + 0.07 * sin(5.0 * turn + 2.1 * seed));
	float v = min(u * u, 1.0);
	return (1.0 - v) * (1.0 - v) * (1.0 + SAND_MOUND_K * v);
}

// Height change by operation k at p in metres. feel: what the tool meets at its centre (see
// sand_touch.comp): moisture, looseness or the ground water level, gain or the slope of the walls,
// toes or the level found. h: the height of the ground at p before the tools of this step.
float sandOpDelta(uint k, vec2 p, vec4 feel, float h) {
	vec4 a = sandOpA(k);
	vec4 b = sandOpB(k);
	vec4 c = sandOpC(k);
	uint kind = uint(b.z + 0.5);
	float change = 0.0;
	if (kind == SAND_FOOT) {
		vec2 d = p - a.xy;
		vec2 q = vec2(dot(d, a.zw), dot(d, vec2(a.w, -a.z)) * c.z) / b.x;
		change = sandFoot(q, feel.w);
	} else if (kind == SAND_MOUND) {
		change = sandMound((p - a.xy) / b.x, a.zw, c.y, c.w);
	} else if (kind == SAND_LUMP) {
		// A ball that landed fast is flattened and drawn out along its way.
		vec2 along = dot(a.zw, a.zw) > 0.25 ? a.zw : vec2(1.0, 0.0);
		vec2 e = (p - a.xy) / b.x;
		vec2 d = vec2(dot(e, along) / (1.0 + c.w), dot(e, vec2(-along.y, along.x)));
		float cap = 1.0 - dot(d, d);
		if (b.y > 0.0) {
			return cap > 0.0 ? max(feel.w + c.y * (sqrt(max(cap, 0.0)) - 1.0) - h, 0.0) : 0.0;
		}
		change = sqrt(max(cap, 0.0));
	} else if (kind == SAND_PRESS || kind == SAND_GROOVE) {
		// Only the ground that the tool newly covers in this frame is pressed, so the depth of a stroke
		// does not depend on the frame rate.
		float r0 = distance(p, a.xy) / b.x;
		float r1 = sandSegment(p, a.xy, a.zw) / b.x;
		change = sandDent(r1, SAND_BESIDE) - sandDent(r0, SAND_BESIDE) + c.x * sandDent(r0, SAND_AROUND);
	} else if (kind == SAND_DIG || kind == SAND_POUR) {
		// The soft brush, scaled by touch to the volume of this step (feel.z, metres). The roots of a
		// tree keep their sand from the spade.
		float brush = feel.z * sandSoft(k, p);
		return kind == SAND_DIG ? -brush * sandRootGive(p, h) : brush;
	} else if (kind == SAND_RILL) {
		// A piece of a rill: (1 - r^2)^2 across, cut off square at its two ends. A fan (negative depth)
		// has round ends.
		vec2 way = a.zw - a.xy;
		float t = dot(p - a.xy, way) / max(dot(way, way), 1e-10);
		bool fan = b.y < 0.0;
		float r = (fan ? sandSegment(p, a.xy, a.zw) : distance(p, a.xy + way * t)) / b.x;
		float w = max(1.0 - r * r, 0.0);
		change = -w * w * ((fan || (t >= 0.0 && t < 1.0)) ? 1.0 : 0.0);
	}
	return b.y * feel.z * change;
}

// Mean of sandOpDelta over a square, for grids coarser than the tool.
float sandOpCell(uint k, vec2 p, float side, vec4 feel, float h) {
	vec4 b = sandOpB(k);
	// Feet, heaps and lumps have more detail than their size says.
	float finest = b.z == 5.0 ? b.x * 0.06 : ((b.z == 6.0 || b.z == 8.0) ? b.x * 0.3 : b.x);
	int n = clamp(int(ceil(2.5 * side / finest)), 1, 5);
	float sum = 0.0;
	for (int i = 0; i < n * n; i++) {
		sum += sandOpDelta(k, p + ((vec2(float(i % n), float(i / n)) + 0.5) / float(n) - 0.5) * side, feel, h);
	}
	return sum / float(n * n);
}

// Share of levelling by the smoothing tool in this frame at p, 0..1.
float sandLevelling(vec2 p) {
	float e = 0.0;
	for (uint k = 0u; k < sandOpCount(); k++) {
		if (sandOpKind(k) != SAND_SMOOTH) {
			continue;
		}
		vec4 b = sandOpB(k);
		float x = sandOpDistance(k, p) / b.x;
		if (x < 1.0) {
			float c = 1.0 - x * x;
			e = max(e, b.y * c * c);
		}
	}
	return e;
}

#endif
