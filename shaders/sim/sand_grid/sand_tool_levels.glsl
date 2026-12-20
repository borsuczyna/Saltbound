// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/grid.wgsl (sandsim_lumpLevel)
//
// The level that makes a lump volume-exact: its top, found by bisection so that exactly its volume
// goes in. Written out, without calls in the loops. The spade and the pour are volume-exact by their
// soft brush (sandSoftArea in sand_shapes.glsl). Requires sand_grid_common.glsl.
#ifndef SAND_TOOL_LEVELS_GLSL
#define SAND_TOOL_LEVELS_GLSL

// Level of the top of lump k: the cap filled up to it holds exactly the lump's volume over the ground
// as it is, so a ball set against or onto others fills the gaps and rises above them. Found by
// bisection over 16 x 16 samples of its footprint.
float sandLumpLevel(uint k) {
	vec4 a = sandOpA(k);
	vec4 b = sandOpB(k);
	vec4 c = sandOpC(k);
	vec2 along = dot(a.zw, a.zw) > 0.25 ? a.zw : vec2(1.0, 0.0);
	vec2 across = vec2(-along.y, along.x);
	vec2 reach = vec2(b.x * (1.0 + c.w), b.x);
	float cell = 4.0 * reach.x * reach.y / 256.0;
	float volume = 2.0 / 3.0 * 3.14159265 * b.x * b.x * (1.0 + c.w) * b.y;
	float ground[256];
	float cap[256];
	float low = 1e9;
	float high = -1e9;
	for (int i = 0; i < 256; i++) {
		vec2 q = (vec2(float(i % 16), float(i / 16)) + 0.5) / 8.0 - 1.0;
		float w = 1.0 - dot(q, q);
		vec2 p = a.xy + along * q.x * reach.x + across * q.y * reach.y;
		float g = sampleHeight(p / pDomain() + 0.5);
		ground[i] = g;
		cap[i] = w > 0.0 ? c.y * (sqrt(max(w, 0.0)) - 1.0) : -1e3;
		if (w > 0.0) {
			low = min(low, g);
			high = max(high, g);
		}
	}
	if (low > high) {
		return 0.0;
	}
	// Below `low` nothing goes in; at `high + height + rounding` at least the whole volume does.
	float lo = low;
	float hi = high + b.y + c.y;
	for (int n = 0; n < 22; n++) {
		float level = 0.5 * (lo + hi);
		float filled = 0.0;
		for (int i = 0; i < 256; i++) {
			if (cap[i] > -1e2) {
				filled += max(level + cap[i] - ground[i], 0.0);
			}
		}
		if (filled * cell < volume) {
			lo = level;
		} else {
			hi = level;
		}
	}
	return 0.5 * (lo + hi);
}

#endif
