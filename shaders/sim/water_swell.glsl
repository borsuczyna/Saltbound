// Incoming wave packets at the open boundary. Both solver passes evaluate the
// same phase, so the imposed discharge travels with the imposed elevation.
#ifndef WATER_SWELL_GLSL
#define WATER_SWELL_GLSL

// Approximate phase speed across the outer shelf (3.8 m deep).
const float SHELF_C = 5.9;

float boundaryWeight(vec2 xz) {
	return smoothstep(0.85, 1.0, max(abs(xz.x), abs(xz.y)) / (0.5 * G.sim.x));
}

// Returns (eta, qx, qz). Suppress waves leaving the domain so the far side
// absorbs outgoing energy instead of driving it back towards the beach.
vec3 swellTrain(vec2 xz, vec2 outward, vec2 direction, float omega, float t, float phase) {
	float angleOffset = G.environment.z;
	float cs = cos(angleOffset), sn = sin(angleOffset);
	direction = mat2(cs,sn,-sn,cs) * direction;
	float incoming = smoothstep(-0.15, 0.45, -dot(outward, direction));
	// Shorter components lag on the shelf. Keep the discharge and the
	// phase in sync using a shallow-to-deep dispersion approximation.
	float speed = SHELF_C / sqrt(1.0 + pow(omega * SHELF_C / 9.81, 2.0) / 3.0);
	float angle = omega * (t - dot(xz, direction) / speed) + phase;
	// A bound harmonic sharpens the crest without changing the mean level.
	float eta = incoming * (cos(angle) + 0.12 * cos(2.0 * angle));
	return eta * vec3(1.0, speed * direction);
}

vec3 swellState(vec2 xz, float amplitude, float period, float time) {
	float omega = 6.2831853 / max(period, 0.5);
	vec2 outward = xz / max(length(xz), 0.01);
	// The main swell arrives at an angle to the spawn beach. Nearby
	// frequencies beat into sets, with a weaker cross sea on the lee side.
	vec3 waves = 0.65 * swellTrain(xz, outward, vec2(0.8, -0.6), omega, time, 0.0);
	waves += 0.32 * swellTrain(xz, outward, vec2(0.96, -0.28), 1.21 * omega, time, 1.3);
	waves += 0.21 * swellTrain(xz, outward, vec2(0.6, -0.8), 1.57 * omega, time, 2.5);
	waves += G.environment.w * 0.26 * swellTrain(xz, outward, vec2(-0.8, 0.6), 1.35 * omega, time, 0.7);
	return amplitude * waves;
}

#endif
