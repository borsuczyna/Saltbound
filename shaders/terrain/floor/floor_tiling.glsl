// Where a forest floor scan is fetched: from above on gentle ground, along the fall line on steep
// walls (pits dug into the soil), and with its repeats hidden. Every fetch on the ground is two
// fetches of the same scan, the second turned, shifted and a little larger, joined by their heights
// along a noise mask, so neither the grid of the repeats nor a repeated leaf is visible. Far away
// the fetches fade into the mean of the scan.
#ifndef FLOOR_TILING_GLSL
#define FLOOR_TILING_GLSL

#include "floor_textures.glsl"
#include "sand_noise.glsl"

// The second fetch: turned by 2.2 rad, 1.27 times larger, shifted.
const mat2 FLOOR_TURN = mat2(-0.5885, 0.8085, -0.8085, -0.5885);
const float FLOOR_TURN_SCALE = 1.27;
// Beyond these distances (m) the far ground fades into the scan means; no fetches past the end.
const float FLOOR_FAR_START = 55.0;
const float FLOOR_FAR_END = 75.0;
// Slopes (rise over run) between which the fetch turns from above to along the fall line.
const float FLOOR_STEEP_START = 0.65;
const float FLOOR_STEEP_END = 1.1;

struct FloorPlace {
	vec2 p;          // world xz, after the parallax shift
	mat2 grad;       // d(xz)/d(screen x), d(xz)/d(screen y)
	vec2 slope;      // slope of the ground (heightfield and relief)
	float height;    // world y of the ground
	float far;       // 0 near .. 1 only the mean
	float footprint; // metres per pixel
};

float floorTile(int layer) { return groundFloorMeanSurface(layer).z * groundFloorTiling(); }

float floorSteepness(vec2 slope) { return smoothstep(FLOOR_STEEP_START, FLOOR_STEEP_END, length(slope)); }

// Share of the turned fetch: a noise mask about two repeats across, mostly 0 or 1.
float floorDetileShare(int layer, vec2 p, float tile) {
	float n = sandGradientNoise(p / (1.9 * tile) + vec2(17.0, 5.0) * float(layer + 1));
	return smoothstep(-0.18, 0.18, n);
}

// One scan in planar coordinates q (m) with their screen gradients; `back` turns slopes in the
// frame of q into the frame of the ground.
FloorTexel floorDetiled(int layer, vec2 q, mat2 grad, float tile, float share, float soft) {
	FloorTexel a;
	FloorTexel b;
	if (share < 0.999) {
		a = floorFetch(layer, q / tile, grad[0] / tile, grad[1] / tile);
	}
	if (share > 0.001) {
		float big = tile * FLOOR_TURN_SCALE;
		b = floorFetch(layer, FLOOR_TURN * q / big + vec2(0.37, 0.61), FLOOR_TURN * grad[0] / big, FLOOR_TURN * grad[1] / big);
		b.slope = b.slope * FLOOR_TURN;
	}
	if (share <= 0.001) {
		return a;
	}
	if (share >= 0.999) {
		return b;
	}
	return floorMix(a, b, floorHeightShare(a.height, b.height, share, soft));
}

// Height of the same detiled scan, for the parallax march.
float floorDetiledHeight(int layer, vec2 q, mat2 grad, float tile, float share, float soft) {
	float big = tile * FLOOR_TURN_SCALE;
	float ha = share < 0.999 ? floorFetchHeight(layer, q / tile, grad[0] / tile, grad[1] / tile) : 0.0;
	float hb = share > 0.001 ? floorFetchHeight(layer, FLOOR_TURN * q / big + vec2(0.37, 0.61), FLOOR_TURN * grad[0] / big, FLOOR_TURN * grad[1] / big) : 0.0;
	if (share <= 0.001) {
		return ha;
	}
	if (share >= 0.999) {
		return hb;
	}
	return mix(ha, hb, floorHeightShare(ha, hb, share, soft));
}

// Seam width of the height joins: wider as the scan blurs with distance, so the joins never alias.
float floorSoftness(float footprint, float tile) {
	return clamp(0.06 + 40.0 * footprint / tile, 0.06, 0.6);
}

// Fetch along the fall line: u along the contour, v up the wall in metres of surface.
FloorTexel floorAlongWall(int layer, FloorPlace place, float tile, float soft) {
	float rise = max(length(place.slope), 1e-3);
	vec2 uphill = place.slope / rise;
	vec2 along = vec2(-uphill.y, uphill.x);
	float stretch = inversesqrt(1.0 + rise * rise);
	vec2 q = vec2(dot(place.p, along), (dot(place.p, uphill) + rise * place.height) * stretch);
	mat2 grad;
	for (int k = 0; k < 2; k++) {
		vec2 d = place.grad[k];
		float dh = dot(place.slope, d);
		grad[k] = vec2(dot(d, along), (dot(d, uphill) + rise * dh) * stretch);
	}
	FloorTexel t = floorDetiled(layer, q, grad, tile, floorDetileShare(layer, q, tile), soft);
	t.slope = along * t.slope.x + uphill * t.slope.y;
	return t;
}

// The scan of `layer` at a place: from above, along the wall where it is steep, the mean far away.
FloorTexel floorSample(int layer, FloorPlace place) {
	if (place.far >= 1.0) {
		return floorMeanTexel(layer);
	}
	float tile = floorTile(layer);
	float soft = floorSoftness(place.footprint, tile);
	float steep = floorSteepness(place.slope);
	FloorTexel t;
	if (steep < 1.0) {
		t = floorDetiled(layer, place.p, place.grad, tile, floorDetileShare(layer, place.p, tile), soft);
	}
	if (steep > 0.0) {
		FloorTexel wall = floorAlongWall(layer, place, tile, soft);
		t = steep >= 1.0 ? wall : floorMix(t, wall, steep);
	}
	if (place.far > 0.0) {
		t = floorMix(t, floorMeanTexel(layer), place.far);
	}
	return t;
}

// Height of the scan from above, as floorSample sees it on gentle ground.
float floorSampleHeight(int layer, FloorPlace place) {
	float tile = floorTile(layer);
	float soft = floorSoftness(place.footprint, tile);
	return floorDetiledHeight(layer, place.p, place.grad, tile, floorDetileShare(layer, place.p, tile), soft);
}

#endif
