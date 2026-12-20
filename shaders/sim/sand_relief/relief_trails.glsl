// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/detail.wgsl (trails of stones in running water)
//
// Behind a small stone in the thin sheet of the backwash the water digs a crescent moat in front
// and leaves a tapering ridge with shallow grooves beside it in the lee. Stones are the small rocks
// that lie still near the visitor (uSimParams.boulders).
#ifndef RELIEF_TRAILS_GLSL
#define RELIEF_TRAILS_GLSL

#include "relief_common.glsl"

struct ReliefTrail {
	vec2 at;
	vec2 dir;     // where the water goes
	float radius;
	float length_; // of the ridge behind the stone
	float rate;   // growth, 1/s
};

// What the water does around a stone right now. rate = 0 when nothing happens.
ReliefTrail reliefTrailOf(vec4 stone) {
	ReliefTrail t = ReliefTrail(stone.xz, vec2(0.0, -1.0), stone.w, 0.0, 0.0);
	vec2 uv = reliefUv(stone.xz);
	// Around larger stones the undisturbed flow is found a little outside.
	vec2 u = vec2(0.0);
	float depth = 0.0;
	float e = 1.7 * stone.w / rDomain() + 0.02 / rDomain();
	for (int k = 0; k < 4; k++) {
		vec2 o = vec2(float(k & 1), float(k >> 1)) * 2.0 - 1.0;
		float h = sampleDepth(uv + o * e);
		u += sampleFlow(uv + o * e) * h;
		depth += h;
	}
	u /= max(depth, 1e-5);
	depth *= 0.25;
	float speed = length(u);
	if (speed < 0.08 || depth < 0.0008) {
		return t;
	}
	t.dir = u / speed;
	t.length_ = min(12.0 * stone.w, 0.22 + 3.0 * stone.w);
	// Thin sheets on their way down draw the trails, the deep and churning uprush does not.
	vec3 here = reliefSpline(stone.xz);
	float down = smoothstep(-0.02, 0.05, -dot(t.dir, here.yz));
	float thin = smoothstep(0.0008, 0.004, depth) * smoothstep(0.10 + 1.5 * stone.w, 0.03 + 0.5 * stone.w, depth);
	float bedded = smoothstep(1.5, 0.9, abs(stone.y - here.x) / stone.w);
	t.rate = 1.5 * thin * smoothstep(0.10, 0.45, speed) * mix(0.08, 1.0, down) * bedded;
	return t;
}

// (relief in metres, weight): a crescent moat in front, a tapering ridge with shallow grooves beside
// it in the lee.
vec2 reliefTrailShape(vec2 p, ReliefTrail t) {
	vec2 q = (p - t.at) / t.radius;
	float s = dot(q, t.dir);
	float n = dot(q, vec2(-t.dir.y, t.dir.x));
	float r = length(q);
	float l = t.length_ / t.radius;
	if (s > l || r > l + 1.0 || (s < 0.0 && r > 3.0)) {
		return vec2(0.0);
	}
	float along = clamp(s / l, 0.0, 1.0);
	float wide = mix(0.82, 0.30, along);
	float rise = smoothstep(0.2, 1.3, s) * pow(1.0 - along, 1.25);
	float m = (r - 1.28) / 0.42;
	float front = smoothstep(0.75, -0.35, s / max(r, 0.2));
	float a = n / wide;
	float b = (abs(n) - wide - 0.75) / 0.5;
	float relief = 0.50 * rise * exp(-a * a) - 0.10 * rise * exp(-b * b) - 0.26 * front * exp(-m * m);
	float weight = max(smoothstep(0.0, 0.3, rise) * smoothstep(wide + 1.7, wide + 0.9, abs(n)), front * smoothstep(2.6, 1.7, r));
	return vec2(relief * t.radius, weight);
}

// Box around everything reliefTrailShape gives a weight to: the crescent within 2.6 radii of the
// stone, the ridge and its grooves up to 2.52 radii beside the line from the stone to the trail's
// end. (min x, min z, max x, max z)
vec4 reliefTrailBox(ReliefTrail t) {
	vec2 side = vec2(-t.dir.y, t.dir.x) * 2.52 * t.radius;
	vec2 end = t.at + t.dir * t.length_;
	vec2 lo = min(t.at - 2.6 * t.radius, min(min(t.at + side, t.at - side), min(end + side, end - side)));
	vec2 hi = max(t.at + 2.6 * t.radius, max(max(t.at + side, t.at - side), max(end + side, end - side)));
	return vec4(lo, hi);
}

#endif
