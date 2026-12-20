// Open-ocean swell outside the simulation domain: the wave-maker's trains (water_swell.glsl) evaluated with
// the solver's clock (uClimate), so crests run continuously from the horizon into the simulated surface.
//
// Inside and next to the domain the phase is exactly the wave-maker's. Upstream of the domain the
// wavenumber relaxes from the shelf value to deep water over FAR_SWELL_RELAXATION metres; the phase stays
// continuous because it is the integral of the wavenumber along the travel direction.
// Include after water_common.glsl. Usable from the vertex and fragment stages.
#ifndef WATER_FAR_SWELL_GLSL
#define WATER_FAR_SWELL_GLSL

#include "water_swell.glsl"

const float FAR_SWELL_RELAXATION = 120.0;
const float FAR_SWELL_FADE_START = 1500.0;     // vertex displacement fade (m from the camera)
const float FAR_SWELL_FADE_END = 6000.0;

struct FarSwellTrain {
	vec2 direction;
	float omega;
	float phase;
	float share;
};

FarSwellTrain farSwellTrain(int index, float omega) {
	if (index == 0) {
		return FarSwellTrain(swellRotate(SWELL_MAIN_DIRECTION), omega, 0.0, SWELL_MAIN_SHARE);
	}
	if (index == 1) {
		return FarSwellTrain(swellRotate(SWELL_SET_DIRECTION), SWELL_SET_FREQUENCY * omega, SWELL_SET_PHASE, SWELL_SET_SHARE);
	}
	return FarSwellTrain(swellRotate(CROSS_SEA_DIRECTION), CROSS_SEA_FREQUENCY * omega, CROSS_SEA_PHASE,
			CROSS_SEA_SHARE * G.environment.w);
}

// Largest upstream travel distance still inside the square domain.
float farSwellUpstreamEdge(vec2 direction) {
	return 0.5 * G.sim.x * (abs(direction.x) + abs(direction.y));
}

// Distance travelled upstream of the domain (0 inside it).
float farSwellUpstreamDistance(float travel, vec2 direction) {
	return max(-travel - farSwellUpstreamEdge(direction), 0.0);
}

// Integral of the wavenumber from the origin to the signed travel distance (radians).
float farSwellTravelPhase(float travel, vec2 direction, float shelfWavenumber, float deepWavenumber) {
	float upstream = farSwellUpstreamDistance(travel, direction);
	if (upstream <= 0.0) {
		return shelfWavenumber * travel;
	}

	float ramp = min(upstream, FAR_SWELL_RELAXATION);
	float rampPhase = shelfWavenumber * ramp
			+ (deepWavenumber - shelfWavenumber) * ramp * ramp / (2.0 * FAR_SWELL_RELAXATION);
	float deepPhase = deepWavenumber * max(upstream - FAR_SWELL_RELAXATION, 0.0);
	return -shelfWavenumber * farSwellUpstreamEdge(direction) - rampPhase - deepPhase;
}

float farSwellLocalWavenumber(float travel, vec2 direction, float shelfWavenumber, float deepWavenumber) {
	float ramp = min(farSwellUpstreamDistance(travel, direction) / FAR_SWELL_RELAXATION, 1.0);
	return mix(shelfWavenumber, deepWavenumber, ramp);
}

float farSwellAngle(FarSwellTrain train, vec2 xz, out float wavenumber) {
	float shelfWavenumber = train.omega / swellShelfSpeed(train.omega);
	float deepWavenumber = train.omega * train.omega / 9.81;
	float travel = dot(xz, train.direction);
	wavenumber = farSwellLocalWavenumber(travel, train.direction, shelfWavenumber, deepWavenumber);
	return train.omega * uClimate.swell.z - farSwellTravelPhase(travel, train.direction, shelfWavenumber, deepWavenumber)
			+ train.phase;
}

// Surface elevation (m) for the water mesh vertices.
float farSwellHeight(vec2 xz, float distanceToCamera) {
	float omega = swellAngularFrequency(uClimate.swell.y);
	float height = 0.0;
	for (int index = 0; index < 3; ++index) {
		FarSwellTrain train = farSwellTrain(index, omega);
		float wavenumber;
		float angle = farSwellAngle(train, xz, wavenumber);
		height += train.share * swellIncoming(xz, train.direction) * swellProfile(angle);
	}

	BigWaveSample bigWave = bigWaveSample(xz, uClimate.bigWave, uClimate.swell.z);
	float bigWaveHeight = swellIncoming(xz, bigWave.direction) * bigWave.elevation;

	float fade = 1.0 - smoothstep(FAR_SWELL_FADE_START, FAR_SWELL_FADE_END, distanceToCamera);
	return (uClimate.swell.x * height + bigWaveHeight) * fade;
}

// Surface slope (dh/dx, dh/dz) for shading. pixelStepX / pixelStepY are the world-space footprint
// derivatives of the fragment; trains whose wavelength is not resolved fade out and add their slope
// variance to `unresolvedVariance` (glitter roughness) instead of aliasing.
vec2 farSwellSlope(vec2 xz, vec2 pixelStepX, vec2 pixelStepY, float weight, inout float unresolvedVariance) {
	if (weight <= 0.0) {
		return vec2(0.0);
	}

	float omega = swellAngularFrequency(uClimate.swell.y);
	vec2 slope = vec2(0.0);
	for (int index = 0; index < 3; ++index) {
		FarSwellTrain train = farSwellTrain(index, omega);
		float wavenumber;
		float angle = farSwellAngle(train, xz, wavenumber);
		float amplitude = uClimate.swell.x * train.share * swellIncoming(xz, train.direction) * weight;

		float phasePerPixel = wavenumber * max(abs(dot(pixelStepX, train.direction)), abs(dot(pixelStepY, train.direction)));
		float resolved = 1.0 - smoothstep(0.6, 1.6, phasePerPixel);
		float slopeAmplitude = amplitude * wavenumber;
		unresolvedVariance += 0.5 * slopeAmplitude * slopeAmplitude * (1.0 - resolved * resolved);

		// d(angle)/dx = -wavenumber * direction.
		slope += resolved * slopeAmplitude * -swellProfileDerivative(angle) * train.direction;
	}

	// The big wave is hundreds of metres long: always resolved.
	BigWaveSample bigWave = bigWaveSample(xz, uClimate.bigWave, uClimate.swell.z);
	slope += weight * swellIncoming(xz, bigWave.direction) * bigWave.slopeAlong * bigWave.direction;
	return slope;
}

#endif
