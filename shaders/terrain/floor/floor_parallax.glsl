// Parallax occlusion of the forest floor near the camera: the view ray marches into the height of the
// dominant scan (the leaves on top of the litter, the clods of the soil) and every scan is fetched
// where it meets it, so leaves hide what lies behind them and stand out at low angles.
#ifndef FLOOR_PARALLAX_GLSL
#define FLOOR_PARALLAX_GLSL

#include "floor_tiling.glsl"

// Distances (m) over which the parallax fades out; beyond them the ground is flat.
const float FLOOR_PARALLAX_START = 3.5;
const float FLOOR_PARALLAX_END = 7.0;

// The place where the view ray meets the scan `layer`, `amount` 0..1 of its relief (the opacity of
// the layer). view: unit vector from the ground to the eye.
FloorPlace floorParallax(FloorPlace place, int layer, vec3 view, float distanceToEye, float amount) {
	// It marches the scan from above: on steeper ground, where the sides are fetched too, it fades
	// out (continuously, so the scan does not jump where it ends).
	float fade = (1.0 - smoothstep(FLOOR_PARALLAX_START, FLOOR_PARALLAX_END, distanceToEye)) * (1.0 - floorSteepness(place.slope));
	float depth = groundFloorMeanSurface(layer).w * groundFloorTiling() * fade * amount;
	if (!groundFloorParallax() || depth < 0.002 || view.y <= 0.0) {
		return place;
	}
	// Ground shift of the ray per metre of depth, bounded at grazing angles.
	vec2 shift = -view.xz / max(view.y, 0.3) * depth;
	int steps = int(mix(4.0, 9.0, 1.0 - view.y));
	float stride = 1.0 / float(steps);
	vec2 start = place.p;
	float ray = 0.0;
	float surface = 1.0 - floorSampleHeight(layer, place);
	float previousRay = 0.0;
	float previousSurface = surface;
	for (int i = 0; i < 9 && i < steps && surface > ray; i++) {
		previousRay = ray;
		previousSurface = surface;
		ray += stride;
		place.p = start + shift * ray;
		surface = 1.0 - floorSampleHeight(layer, place);
	}
	// Between the last step above the scan and the first below it.
	float before = previousSurface - previousRay;
	float after = ray - surface;
	float t = clamp(before / max(before + after, 1e-5), 0.0, 1.0);
	place.p = start + shift * mix(previousRay, ray, t);
	return place;
}

#endif
