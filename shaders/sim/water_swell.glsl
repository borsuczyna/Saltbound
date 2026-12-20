// Deterministic incoming swell used as the wave-maker at the sim domain edge: grouped, slightly
// bichromatic waves travelling inward from every boundary point, so the shore always receives
// periodic wave sets even when the player stands still.
// Include after sim_common.glsl. Time is the simulation clock (not the frame clock) so the sim can spin up.
#ifndef WATER_SWELL_GLSL
#define WATER_SWELL_GLSL

const float SWELL_TWO_PI = 6.2831853;

// Smooth hash of a 1D coordinate for alongshore amplitude variation.
float swellHash(float x) {
	return fract(sin(x * 127.1) * 43758.5453);
}

float swellNoise(float x) {
	float cell = floor(x);
	float fraction = fract(x);
	fraction = fraction * fraction * (3.0 - 2.0 * fraction);
	return mix(swellHash(cell), swellHash(cell + 1.0), fraction);
}

// Surface elevation (m) of the swell at world xz. `amplitude` in metres, `period` in seconds.
float swellElevation(vec2 worldXZ, float amplitude, float period, float time) {
	float radius = length(worldXZ);
	float angle = atan(worldXZ.y, worldXZ.x);

	float depthSpeed = 3.6;                         // typical celerity near the boundary (m/s)
	float primary = sin(SWELL_TWO_PI * (time / period + radius / (depthSpeed * period)));
	float secondaryPeriod = period * 1.37;
	float secondary = sin(SWELL_TWO_PI * (time / secondaryPeriod + radius / (depthSpeed * secondaryPeriod)) + 1.3);

	float groupPeriod = period * 3.2;
	float group = 0.55 + 0.45 * sin(SWELL_TWO_PI * (time / groupPeriod + radius / (depthSpeed * groupPeriod)));
	float alongshore = 0.55 + 0.9 * swellNoise(angle * 9.0 + time * 0.05);

	return amplitude * group * alongshore * (0.8 * primary + 0.45 * secondary);
}

#endif
