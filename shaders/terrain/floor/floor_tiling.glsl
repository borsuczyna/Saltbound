// Where a forest floor scan is fetched: from above on gentle ground, and on steep ground (the walls of
// pits dug into the soil) by triplanar mapping, also from the side along x and along z in metres of
// height, blended by the normal, so a wall never stretches the scan. The projections keep fixed axes:
// no frame turns with the slope, so the scan stays put however the walls curve. Every fetch is two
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
// Slopes (rise over run) over which the parallax fades out: it marches the scan from above only, and
// the side projections join from a slope of 0.41 on.
const float FLOOR_STEEP_START = 0.2;
const float FLOOR_STEEP_END = 0.4;
// Sharpness of the projection weights (power of the normal's components) and the share below which
// a projection is not fetched.
const float FLOOR_PROJECTION_SHARPNESS = 4.0;
const float FLOOR_PROJECTION_FLOOR = 0.02;

struct FloorPlace {
	vec2 p;          // world xz, after the parallax shift
	mat2 grad;       // d(xz)/d(screen x), d(xz)/d(screen y)
	vec2 slope;      // slope of the ground (heightfield and relief)
	float height;    // world y of the visible ground (main grid and fine relief)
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

// Shares of the projections from above (y), along x and along z for a surface of this slope: the
// components of its normal to the fourth power, less a floor, so faint projections are not fetched.
vec3 floorProjectionWeights(vec2 slope) {
	vec3 normal = normalize(vec3(-slope.x, 1.0, -slope.y));
	vec3 w = max(pow(abs(normal), vec3(FLOOR_PROJECTION_SHARPNESS)) - FLOOR_PROJECTION_FLOOR, vec3(0.0));
	return w / max(w.x + w.y + w.z, 1e-5);
}

// Fetch from the side: `across` is the world axis along the wall (x or z), v the height in metres.
// The relief of the scan turns into a slope of the ground: along the wall, and up it towards the side
// the ground rises to.
FloorTexel floorFromSide(int layer, FloorPlace place, bool alongX, float facing, float tile, float soft) {
	float across = alongX ? place.p.x : place.p.y;
	vec2 q = vec2(across, place.height);
	mat2 grad;
	for (int k = 0; k < 2; k++) {
		vec2 d = place.grad[k];
		grad[k] = vec2(alongX ? d.x : d.y, dot(place.slope, d));
	}
	FloorTexel t = floorDetiled(layer, q, grad, tile, floorDetileShare(layer, q, tile), soft);
	float up = -sign(facing) * t.slope.y;
	t.slope = alongX ? vec2(t.slope.x, up) : vec2(up, t.slope.x);
	return t;
}

// Weighted sum of two texels whose weights are wa and wb.
FloorTexel floorAdd(FloorTexel a, float wa, FloorTexel b, float wb) {
	return floorMix(a, b, wb / max(wa + wb, 1e-5));
}

// The scan of `layer` at a place: from above, from the sides where it is steep, the mean far away.
FloorTexel floorSample(int layer, FloorPlace place) {
	if (place.far >= 1.0) {
		return floorMeanTexel(layer);
	}
	float tile = floorTile(layer);
	float soft = floorSoftness(place.footprint, tile);
	vec3 w = floorProjectionWeights(place.slope);
	FloorTexel t;
	float sum = 0.0;
	if (w.y > 0.0) {
		t = floorDetiled(layer, place.p, place.grad, tile, floorDetileShare(layer, place.p, tile), soft);
		sum = w.y;
	}
	if (w.z > 0.0) {
		// Facing along z: the wall runs along x.
		FloorTexel side = floorFromSide(layer, place, true, -place.slope.y, tile, soft);
		t = sum > 0.0 ? floorAdd(t, sum, side, w.z) : side;
		sum += w.z;
	}
	if (w.x > 0.0) {
		FloorTexel side = floorFromSide(layer, place, false, -place.slope.x, tile, soft);
		t = sum > 0.0 ? floorAdd(t, sum, side, w.x) : side;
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
