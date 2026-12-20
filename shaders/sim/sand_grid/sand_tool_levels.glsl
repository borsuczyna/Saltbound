// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/grid.wgsl (sandsim_lumpLevel, sandsim_digLevel, sandsim_pourLevel)
//
// The levels that make the tools volume-exact: the top of a lump, the bottom of a hole and the top
// of a heap, each found by bisection so that exactly the volume of this step goes in or comes out.
// Written out, without calls in the loops. Requires sand_grid_common.glsl.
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

// Level of the bottom of the bowl that dig k cuts down to (sandBowl): the ground above it holds the
// volume of this step. Bisection over 32 x 32 cells of the grid around the stroke, taken at their
// centres as sand_evolve cuts them. Three times: first every few cells over all the reach, then every
// cell, or every second, over the hole as it is. slope: of the damp walls, table: the ground water level.
//
// The spade only takes what lies within its reach. A bowl whose bottom lay so deep that its walls had
// not come up to the ground by the edge of the reach would cut a shaft. Real walls cave in as fast as
// one digs below what they can hold, so the bottom lies no deeper than where the bowl meets the ground
// along the edge of its reach, on the mean over the ring there. To go deeper the hole has to get
// wider, as at a real beach, and below the ground water hardly at all (DIG_SOAKED).
float sandDigLevel(uint k, float slope, float table) {
	vec4 a = sandOpA(k);
	vec4 b = sandOpB(k);
	float seed = sandOpC(k).y;
	float r = b.x;
	float volume = b.y;
	vec2 mid = 0.5 * (a.xy + a.zw);
	vec2 way = a.zw - a.xy;
	float long_ = max(dot(way, way), 1e-8);
	float e = SAND_DIG_FOOT * r;
	float base = 0.5 * (-SAND_DIG_FLOOR * r + sqrt(SAND_DIG_FLOOR * SAND_DIG_FLOOR * r * r + e * e));
	float wet = min(SAND_DIG_SOAKED, slope);
	int size = sandSize();
	float dx = pDx();
	ivec2 centre = ivec2(floor((mid / pDomain() + 0.5) * pSize()));
	float level = loadHeight(centre);
	if (!(volume > 0.0)) {
		return level + 1.0;
	}
	// Half the side of the square in cells, and the least the hole needs.
	int halfSide = int(ceil((b.w + 0.5 * sqrt(long_)) / dx));
	int least = int(ceil((1.2 * r + 0.5 * sqrt(long_)) / dx));
	// Ground less the dish of the floor, -1e3 beyond reach, and the run of the wall beyond the floor.
	float top[1024];
	float run[1024];
	float deepest = -1e9;
	for (int sweep = 0; sweep < 3; sweep++) {
		int stride = max(1, (halfSide + 14) / 15);
		float cell = float(stride * stride) * dx * dx;
		float high = -1e9;
		// The ring along the edge of the reach, in the first sweep, which covers all of it.
		float rim = b.w - 1.5 * float(stride) * dx;
		float ringHigh = -1e9;
		int ring = 0;
		for (int i = 0; i < 1024; i++) {
			ivec2 c = centre + (ivec2(i % 32, i / 32) - 16) * stride;
			vec2 p = ((vec2(c) + 0.5) / pSize() - 0.5) * pDomain();
			float t = clamp(dot(p - a.xy, way) / long_, 0.0, 1.0);
			float d = distance(p, a.xy + way * t);
			vec2 q = p - mid;
			float turn = atan(q.y, dot(q, q) < 1e-12 ? 1.0 : q.x);
			float x = d * (1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed)) - SAND_DIG_FLOOR * r;
			float dish = min(d, r);
			float g = loadHeight(c);
			// Beyond reach nothing is cut.
			top[i] = d <= b.w ? g - 0.12 * dish * dish / r : -1e3;
			run[i] = (d > rim && d <= b.w) ? 0.5 * (x + sqrt(x * x + e * e)) - base : -1.0;
			high = max(high, top[i]);
			if (sweep == 0 && run[i] >= 0.0) {
				ringHigh = max(ringHigh, top[i]);
				ring++;
			}
		}
		if (high < -1e2) {
			return level + 1.0;
		}
		if (sweep == 0 && ring > 0) {
			// Where the bowl meets the ground along the edge of its reach, on the mean: the bottom may
			// lie no deeper.
			float lo = ringHigh - 10.0;
			float hi = ringHigh;
			for (int n = 0; n < 24; n++) {
				float l = 0.5 * (lo + hi);
				float sunk = table - l;
				float over = 0.0;
				for (int i = 0; i < 1024; i++) {
					if (run[i] < 0.0) {
						continue;
					}
					float u = run[i];
					float rise = sunk > 0.0 ? max(wet * u, sunk + slope * (u - sunk / wet)) : slope * u;
					over += top[i] - l - rise;
				}
				if (over > 0.0) {
					lo = l;
				} else {
					hi = l;
				}
			}
			deepest = 0.5 * (lo + hi);
		}
		for (int i = 0; i < 1024; i++) {
			ivec2 c = centre + (ivec2(i % 32, i / 32) - 16) * stride;
			vec2 p = ((vec2(c) + 0.5) / pSize() - 0.5) * pDomain();
			float t = clamp(dot(p - a.xy, way) / long_, 0.0, 1.0);
			float d = distance(p, a.xy + way * t);
			vec2 q = p - mid;
			float turn = atan(q.y, dot(q, q) < 1e-12 ? 1.0 : q.x);
			float x = d * (1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed)) - SAND_DIG_FLOOR * r;
			run[i] = 0.5 * (x + sqrt(x * x + e * e)) - base;
		}
		float lo = high - 3.0;
		float hi = high;
		for (int n = 0; n < 24; n++) {
			float l = 0.5 * (lo + hi);
			float sunk = table - l;
			float cut = 0.0;
			for (int i = 0; i < 1024; i++) {
				float u = run[i];
				float rise = sunk > 0.0 ? max(wet * u, sunk + slope * (u - sunk / wet)) : slope * u;
				cut += max(top[i] - l - rise, 0.0);
			}
			if (cut * cell > volume) {
				lo = l;
			} else {
				hi = l;
			}
		}
		level = max(0.5 * (lo + hi), deepest);
		// The square for the next pass: the cut as found, with two strides to spare, never smaller
		// than the spade.
		float sunk = table - level;
		int reach = 0;
		for (int i = 0; i < 1024; i++) {
			float u = run[i];
			float rise = sunk > 0.0 ? max(wet * u, sunk + slope * (u - sunk / wet)) : slope * u;
			if (top[i] - rise > level) {
				ivec2 o = abs(ivec2(i % 32, i / 32) - 16) * stride;
				reach = max(reach, max(o.x, o.y));
			}
		}
		halfSide = min(halfSide, max(reach + 2 * stride, least));
	}
	return level;
}

// Level of the top of the heap that pour k fills up to (sandPile): the ground below it holds exactly
// the volume of this step. The mirror of sandDigLevel, over the same 32 x 32 cells, in three passes
// with a shrinking window.
float sandPourLevel(uint k, float slope) {
	vec4 a = sandOpA(k);
	vec4 b = sandOpB(k);
	float seed = sandOpC(k).y;
	float r = b.x;
	float volume = b.y;
	vec2 mid = 0.5 * (a.xy + a.zw);
	vec2 way = a.zw - a.xy;
	float long_ = max(dot(way, way), 1e-8);
	float e = SAND_POUR_ROUND * r;
	float dx = pDx();
	ivec2 centre = ivec2(floor((mid / pDomain() + 0.5) * pSize()));
	// Nothing to pour: a level below any ground, so that nothing goes in.
	if (!(volume > 0.0)) {
		return -1e3;
	}
	int halfSide = int(ceil((b.w + 0.5 * sqrt(long_)) / dx));
	int least = int(ceil((1.2 * r + 0.5 * sqrt(long_)) / dx));
	float level = -1e3;
	float floor_[1024];
	for (int sweep = 0; sweep < 3; sweep++) {
		int stride = max(1, (halfSide + 14) / 15);
		float cell = float(stride * stride) * dx * dx;
		float low = 1e9;
		for (int i = 0; i < 1024; i++) {
			ivec2 c = centre + (ivec2(i % 32, i / 32) - 16) * stride;
			vec2 p = ((vec2(c) + 0.5) / pSize() - 0.5) * pDomain();
			float t = clamp(dot(p - a.xy, way) / long_, 0.0, 1.0);
			float d0 = distance(p, a.xy + way * t);
			vec2 q = p - mid;
			float turn = atan(q.y, dot(q, q) < 1e-12 ? 1.0 : q.x);
			float d = d0 * (1.0 + 0.05 * sin(3.0 * turn + seed) + 0.03 * sin(7.0 * turn + 2.3 * seed));
			float g = loadHeight(c);
			// The level the top must pass before sand lands here; beyond reach none does.
			floor_[i] = d0 <= b.w ? g + slope * (sqrt(d * d + e * e) - e) : 1e3;
			low = min(low, floor_[i]);
		}
		if (low > 1e2) {
			return -1e3;
		}
		// With all of it in the lowest cell the level would stand at low + volume / cell: higher it never is.
		float lo = low;
		float hi = low + volume / cell;
		for (int n = 0; n < 24; n++) {
			float l = 0.5 * (lo + hi);
			float filled = 0.0;
			for (int i = 0; i < 1024; i++) {
				filled += max(l - floor_[i], 0.0);
			}
			if (filled * cell < volume) {
				lo = l;
			} else {
				hi = l;
			}
		}
		level = 0.5 * (lo + hi);
		// The square for the next pass: the heap as found, with two strides to spare.
		int reach = 0;
		for (int i = 0; i < 1024; i++) {
			if (floor_[i] < level) {
				ivec2 o = abs(ivec2(i % 32, i / 32) - 16) * stride;
				reach = max(reach, max(o.x, o.y));
			}
		}
		halfSide = min(halfSide, max(reach + 2 * stride, least));
	}
	return level;
}

#endif
