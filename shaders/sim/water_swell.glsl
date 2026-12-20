// Incoming swell. The solver's open boundary relaxes towards these trains (wave-maker), and the open ocean
// outside the domain renders the same trains (water_far_swell.glsl), so swell lines run continuously from
// the horizon onto the beach. Both solver passes evaluate the same phase, so the imposed discharge travels
// with the imposed elevation.
//
// Wave climate (reference: one long-crested, nearly shore-normal swell): ~88 % of the energy is in one
// train arriving shore-normal on the spawn beach, a weak train slightly off frequency and direction beats
// with it into mild sets, and an optional cross sea from the lee side is off by default (G.environment.w).
#ifndef WATER_SWELL_GLSL
#define WATER_SWELL_GLSL

// Approximate phase speed across the outer shelf (3.8 m deep).
const float SHELF_C = 5.9;

// Main train: travels against the spawn beach's seaward normal (-0.8, 0.6).
const vec2 SWELL_MAIN_DIRECTION = vec2(0.8, -0.6);
const float SWELL_MAIN_SHARE = 0.93;

// Set train: 8 % faster and 9 degrees off. Beats with the main train every ~13 periods.
const vec2 SWELL_SET_DIRECTION = vec2(0.884, -0.4675);
const float SWELL_SET_SHARE = 0.35;
const float SWELL_SET_FREQUENCY = 1.08;
const float SWELL_SET_PHASE = 1.3;

// Optional short-crested cross sea from the lee side, scaled by the panel's cross-sea slider.
const vec2 CROSS_SEA_DIRECTION = vec2(-0.8, 0.6);
const float CROSS_SEA_SHARE = 0.26;
const float CROSS_SEA_FREQUENCY = 1.35;
const float CROSS_SEA_PHASE = 0.7;

// Bound second harmonic: sharper crests and flatter troughs without changing the mean level.
const float SWELL_BOUND_HARMONIC = 0.12;

// 1 in the outer wave-maker band of the domain, 0 inside.
float boundaryWeight(vec2 xz) {
	return smoothstep(0.85, 1.0, max(abs(xz.x), abs(xz.y)) / (0.5 * G.sim.x));
}

float swellAngularFrequency(float period) {
	return 6.2831853 / max(period, 0.5);
}

// Rotates a train direction by the panel's swell direction offset.
vec2 swellRotate(vec2 direction) {
	float angleOffset = G.environment.z;
	float cosine = cos(angleOffset);
	float sine = sin(angleOffset);
	return mat2(cosine, sine, -sine, cosine) * direction;
}

// Shorter components lag on the shelf. Keep the discharge and the phase in sync using a
// shallow-to-deep dispersion approximation.
float swellShelfSpeed(float omega) {
	return SHELF_C / sqrt(1.0 + pow(omega * SHELF_C / 9.81, 2.0) / 3.0);
}

// Share of a train still travelling inwards at xz. Waves leaving the domain are suppressed so the far
// side absorbs outgoing energy instead of driving it back towards the beach.
float swellIncoming(vec2 xz, vec2 direction) {
	vec2 outward = xz / max(length(xz), 0.01);
	return smoothstep(-0.15, 0.45, -dot(outward, direction));
}

// Crest profile and its derivative with respect to the phase angle.
float swellProfile(float angle) {
	return cos(angle) + SWELL_BOUND_HARMONIC * cos(2.0 * angle);
}

float swellProfileDerivative(float angle) {
	return -sin(angle) - 2.0 * SWELL_BOUND_HARMONIC * sin(2.0 * angle);
}

// Returns (eta, qx, qz) of one train inside the simulation domain.
vec3 swellTrain(vec2 xz, vec2 direction, float omega, float time, float phase) {
	direction = swellRotate(direction);
	float speed = swellShelfSpeed(omega);
	float angle = omega * (time - dot(xz, direction) / speed) + phase;
	float eta = swellIncoming(xz, direction) * swellProfile(angle);
	return eta * vec3(1.0, speed * direction);
}

// Returns (eta, qx, qz): surface elevation and depth-integrated discharge of all trains.
vec3 swellState(vec2 xz, float amplitude, float period, float time) {
	float omega = swellAngularFrequency(period);
	vec3 waves = SWELL_MAIN_SHARE * swellTrain(xz, SWELL_MAIN_DIRECTION, omega, time, 0.0);
	waves += SWELL_SET_SHARE * swellTrain(xz, SWELL_SET_DIRECTION, SWELL_SET_FREQUENCY * omega, time, SWELL_SET_PHASE);
	waves += G.environment.w * CROSS_SEA_SHARE
			* swellTrain(xz, CROSS_SEA_DIRECTION, CROSS_SEA_FREQUENCY * omega, time, CROSS_SEA_PHASE);
	return amplitude * waves;
}

// ---- Big solitary wave (panel "Send big wave", src/sim/big_wave.rs) -----------------------------
// One sech^2 hump travelling with the main train. bigWave = (arrival clock (s): crest at the upstream
// domain edge, height (m), period (s): time the hump takes to pass a point, unused). Outside the
// domain the same profile places the crest further out, so the wave runs in from the horizon.

// Hump half-width in units of the period (sech^2(u) is ~0.07 at |u| = 2).
const float BIG_WAVE_WIDTH = 0.22;

struct BigWaveSample {
	float elevation;   // m
	float slopeAlong;  // d(elevation)/d(distance along the travel direction)
	vec2 direction;    // unit travel direction
	float speed;       // m/s
};

BigWaveSample bigWaveSample(vec2 xz, vec4 bigWave, float time) {
	BigWaveSample result = BigWaveSample(0.0, 0.0, vec2(1.0, 0.0), SHELF_C);
	if (bigWave.y <= 0.0) {
		return result;
	}

	vec2 direction = swellRotate(SWELL_MAIN_DIRECTION);
	float upstreamEdge = -0.5 * G.sim.x * (abs(direction.x) + abs(direction.y));
	float halfWidth = max(BIG_WAVE_WIDTH * bigWave.z, 0.2);
	float delay = time - bigWave.x - (dot(xz, direction) - upstreamEdge) / SHELF_C;
	float u = clamp(delay / halfWidth, -12.0, 12.0);
	float secant = 1.0 / cosh(u);
	float elevation = bigWave.y * secant * secant;

	result.elevation = elevation;
	// d/dx sech^2(u) = -2 sech^2(u) tanh(u) du/dx with du/dx = -1 / (c halfWidth).
	result.slopeAlong = 2.0 * elevation * tanh(u) / (SHELF_C * halfWidth);
	result.direction = direction;
	return result;
}

// (eta, qx, qz) of the big wave inside the simulation domain (long-wave discharge q = c eta).
vec3 bigWaveState(vec2 xz, vec4 bigWave, float time) {
	BigWaveSample wave = bigWaveSample(xz, bigWave, time);
	float eta = swellIncoming(xz, wave.direction) * wave.elevation;
	return eta * vec3(1.0, wave.speed * wave.direction);
}

#endif
