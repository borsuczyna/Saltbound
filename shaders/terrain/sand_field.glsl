// Sand MACRO layer (1-30 m): low-frequency state shared by the vertex and fragment stage.
// Gathers the sim textures at one world position and derives beach-scale variation:
// ripple coverage / direction / wavelength, compacted flat patches and sediment tint.
#ifndef SAND_FIELD_GLSL
#define SAND_FIELD_GLSL

#include "terrain_height.glsl"
#include "sand_noise.glsl"

struct SandField {
	vec2 worldXZ;
	float baseHeight;
	vec2 baseSlope;
	float moisture;         // sim moisture with ragged, noisy edges
	float disturbance;      // sim disturbance / compaction
	float waterDepth;
	vec2 rippleDirection;   // unit propagation direction of wind ripples
	float rippleWavelength; // m
	float rippleAmplitude;  // m, includes coverage and wetness gating
	float compaction;       // 0..1 flat compacted patches
	float sedimentTint;     // 0 = pale pink-cream, 1 = darker warm / mineral-rich
	float mineralRichness;  // 0..1 share of dark heavy minerals
};

const float RIPPLE_BASE_ANGLE = 0.38;

// Fraction of ripple relief that survives given moisture, tool disturbance, slope and standing water.
float rippleSurvival(float moisture, float disturbance, float slopeMagnitude, float waterDepth) {
	float dryness = 1.0 - smoothstep(0.05, 0.4, moisture);
	float untouched = 1.0 - smoothstep(0.15, 0.7, disturbance);
	float level = 1.0 - smoothstep(0.2, 0.55, slopeMagnitude);
	float dryFilm = 1.0 - smoothstep(0.0002, 0.001, waterDepth);

	return dryness * untouched * level * dryFilm;
}

SandField sampleSandField(vec2 worldXZ) {
	SandField field;
	field.worldXZ = worldXZ;

	BaseHeight base = sampleBaseHeight(worldXZ);
	field.baseHeight = base.height;
	field.baseSlope = base.slope;

	vec2 uv = worldToUv(worldXZ);
	vec4 simState = texture(uT, uv);
	field.waterDepth = texture(uW, uv).r;

	// Ragged wet/dry edges: the sim moisture is only 8 cm resolution.
	float edgeNoise = 0.16 * sandGradientNoise(worldXZ / 0.45) + 0.08 * sandGradientNoise(worldXZ / 0.11);
	field.moisture = clamp(simState.g + edgeNoise * (0.4 + 1.2 * simState.g * (1.0 - simState.g) * 2.0), 0.0, 1.0);
	field.disturbance = simState.b;

	// Wind direction drifts slowly; wavelength / amplitude vary over several metres.
	float angle = RIPPLE_BASE_ANGLE + 0.85 * sandGradientNoise(worldXZ / 9.0 + 3.1) + 0.3 * sandGradientNoise(worldXZ / 2.3 + 8.7);
	field.rippleDirection = vec2(cos(angle), sin(angle));
	field.rippleWavelength = 0.075 * exp(0.45 * sandGradientNoise(worldXZ / 5.5 + 21.0));

	float coverage = smoothstep(0.05, 0.5, sandGradientNoise(worldXZ / 13.0 + 5.3) + 0.25 * sandGradientNoise(worldXZ / 3.1));
	field.compaction = smoothstep(0.1, 0.5, sandGradientNoise(worldXZ / 4.2 + 44.0) + 0.3 * sandGradientNoise(worldXZ / 1.1 + 2.0));
	float amplitude = 0.0027 * (0.55 + 0.45 * sandGradientNoise(worldXZ / 7.0 + 61.0));
	float slopeMagnitude = length(base.slope);
	float survival = rippleSurvival(field.moisture, field.disturbance, slopeMagnitude, field.waterDepth);
	field.rippleAmplitude = amplitude * coverage * (1.0 - 0.85 * field.compaction) * survival;

	field.sedimentTint = smoothstep(-0.3, 0.6, sandGradientNoise(worldXZ / 17.0 + 90.0) * 0.8 + sandGradientNoise(worldXZ / 3.7 + 12.0) * 0.4);
	field.mineralRichness = smoothstep(0.1, 0.8, sandGradientNoise(worldXZ / 6.5 + 140.0));

	return field;
}

#endif
