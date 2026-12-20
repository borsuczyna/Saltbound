// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/shapes.wgsl
//
// Hand tools and feet as functions of position. Every tool moves sand from one place to another: the
// integral of its height change over the plane is zero, except for `pour`, which adds a volume, and
// `dig`, which takes one. The constants come from the closed integrals of the profiles.
//
// tools[3k]     stroke: start xz, end xz. foot, mound, lump: position, heading x, z
// tools[3k + 1] radius (foot: length), amount in metres (dig, pour: volume in m3 this step), kind, reach
// tools[3k + 2] 1 = first frame of a stroke (lump: 1 + packing), seed, mirror or moisture, stretch
//
// dig:  the spade cuts the ground down to a bowl (sandBowl) around the stroke, so deep that `volume`
//       comes out; sand_touch.comp finds the level of its bottom (feel.w). Its walls stand as steep
//       as the sand they lay bare can stand (feel.z above the ground water, whose level is feel.y),
//       so a hole that gets deeper also gets wider, as a real one does.
// pour: the sand runs down until it rests: the ground fills up to a heap (sandPile) whose flanks
//       stand at the angle of repose; sand_touch.comp finds the level of its top so that exactly
//       `volume` goes in (feel.w).
// Requires sim_params.glsl.
#ifndef SAND_SHAPES_GLSL
#define SAND_SHAPES_GLSL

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

// The bowl a spade leaves, as height above its bottom at distance d from the stroke, for a spade of
// radius r: a floor of about 0.55 r, slightly dished, then walls with a rounded foot. The outline
// wobbles a little with the angle, so a hole is not a turned cone. The walls stand at `slope` above
// the ground water (at most DIG_SLOPE, 63 degrees); below it the sand is saturated and runs at
// DIG_SOAKED (17 degrees): a spade digs no shaft into it. sunk: how far the bottom lies below the
// ground water, m.
const float SAND_DIG_SLOPE = 2.0;
const float SAND_DIG_SOAKED = 0.3;
const float SAND_DIG_FLOOR = 0.55;
const float SAND_DIG_FOOT = 0.25;

float sandBowlRun(float d, float r, float wobble) {
	float x = d * wobble - SAND_DIG_FLOOR * r;
	float e = SAND_DIG_FOOT * r;
	float base = 0.5 * (-SAND_DIG_FLOOR * r + sqrt(SAND_DIG_FLOOR * SAND_DIG_FLOOR * r * r + e * e));
	return 0.5 * (x + sqrt(x * x + e * e)) - base;
}

// Height of the wall above the bottom after a run beyond the floor: soaked up to the ground water,
// damp above it.
float sandBowlRise(float run, float slope, float sunk) {
	float wet = min(SAND_DIG_SOAKED, slope);
	return sunk > 0.0 ? max(wet * run, sunk + slope * (run - sunk / wet)) : slope * run;
}

float sandBowl(float d, float r, float wobble, float slope, float sunk) {
	float dish = min(d, r);
	return sandBowlRise(sandBowlRun(d, r, wobble), slope, sunk) + 0.12 * dish * dish / r;
}

float sandDigWobble(vec2 q, float seed) {
	float turn = atan(q.y, dot(q, q) < 1e-12 ? 1.0 : q.x);
	return 1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed);
}

// The heap poured sand builds, as depth below its top at distance d from the stream, for a tool of
// radius r: flanks at `slope`, the top round over the width of the stream (a hyperboloid).
const float SAND_POUR_ROUND = 0.6;

float sandPourSlope(float moisture) {
	// Dry 31 degrees, just below the slide's repose of loose sand, damp 42.
	return mix(0.6, 0.9, sandBond(moisture)) * (1.0 - 0.5 * smoothstep(0.84, 0.985, moisture));
}

float sandPile(float d, float r, float slope) {
	float e = SAND_POUR_ROUND * r;
	return slope * (sqrt(d * d + e * e) - e);
}

// Rounded dent of depth 1 with shoulders. The sand of a stroke goes to its two sides, that of a single
// dent all around; the gains make both come out even.
const float SAND_BESIDE = 21.3333;
const float SAND_AROUND = 4.0580;

float sandDent(float x, float gain) {
	if (x < 1.0) {
		float c = 1.0 - x * x;
		return -c * c;
	}
	float t = min((x - 1.0) / 1.5, 1.0);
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
	} else if (kind == SAND_DIG) {
		// Down to the bowl whose bottom touch found (feel.w), within reach; nothing where the ground
		// lies lower. feel.z: the slope of its damp walls, feel.y: the ground water level.
		float d = sandSegment(p, a.xy, a.zw);
		if (d > b.w) {
			return 0.0;
		}
		float bowl = sandBowl(d, b.x, sandDigWobble(p - 0.5 * (a.xy + a.zw), c.y), feel.z, feel.y - feel.w);
		return -max(h - (feel.w + bowl), 0.0);
	} else if (kind == SAND_POUR) {
		// Up to the heap whose top touch found (feel.w), within reach; nothing where the ground lies higher.
		float d = sandSegment(p, a.xy, a.zw);
		if (d > b.w) {
			return 0.0;
		}
		float pile = sandPile(d * sandDigWobble(p - 0.5 * (a.xy + a.zw), c.y), b.x, sandPourSlope(feel.x));
		return max(feel.w - pile - h, 0.0);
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
