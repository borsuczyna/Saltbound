// Sand MACRO layer (1-30 m): low-frequency state shared by the vertex and fragment stage.
// Gathers the sim textures at one world position and derives beach-scale variation:
// ripple coverage / direction / wavelength, compacted flat patches and sediment tint.
#ifndef SAND_FIELD_GLSL
#define SAND_FIELD_GLSL

#include "terrain_height.glsl"
#include "sand_noise.glsl"
#include "sim_state.glsl"
#include "ground_soil.glsl"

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
	float loose;           // fresh berms and avalanche deposits
	float pressed;         // footprints and compacted surfaces
	float reliefScale;      // 0..1 procedural pocks / channels kept (0 on edited detail sand)
	float soil;             // 0..1 soil share of the surface (ground_soil.glsl): no wind ripples on soil
};

const float RIPPLE_BASE_ANGLE = 0.38;

// Fraction of ripple relief that survives given moisture, tool disturbance, slope and standing water.
float rippleSurvival(float moisture, float disturbance, float slopeMagnitude, float waterDepth) {
	float dryness = 1.0 - smoothstep(0.22, 0.85, moisture);
	float untouched = 1.0 - smoothstep(0.15, 0.7, disturbance);
	float level = 1.0 - smoothstep(0.2, 0.55, slopeMagnitude);
	float dryFilm = 1.0 - smoothstep(0.0001, 0.0012, waterDepth);

	return dryness * untouched * level * dryFilm;
}

SandField sampleSandField(vec2 worldXZ) {
	SandField field;
	field.worldXZ = worldXZ;

	BaseHeight base = sampleBaseHeight(worldXZ);
	field.baseHeight = base.height;
	field.baseSlope = base.slope;

	vec2 uv = worldToUv(worldXZ);
	// Swash sand state: moisture, film, ripples, packing (loose sand is disturbed).
	vec4 simState = simSandState(uv);
	field.waterDepth = simWaterDepth(uv);

	// Ragged wet/dry edges: the sim moisture is only 8 cm resolution.
	float edgeNoise = 0.16 * sandGradientNoise(worldXZ / 0.45) + 0.08 * sandGradientNoise(worldXZ / 0.11);
	field.moisture = clamp(simState.x + edgeNoise * (0.4 + 1.2 * simState.x * (1.0 - simState.x) * 2.0), 0.0, 1.0);
	field.disturbance = clamp(simState.w, 0.0, 1.0);

	// Vary spacing through bounded phase warps in ripplePhase.
	// Multiplying a changing direction or frequency by absolute world
	// coordinates used to collapse the wavelength far from the origin.
	field.rippleDirection = vec2(cos(RIPPLE_BASE_ANGLE), sin(RIPPLE_BASE_ANGLE));
	field.rippleWavelength = 0.145;

	float coverage = smoothstep(-0.26, 0.32, sandGradientNoise(worldXZ / 6.0 + 5.3)
			+ 0.30 * sandGradientNoise(worldXZ / 1.5));
	field.compaction = smoothstep(0.1, 0.5, sandGradientNoise(worldXZ / 4.2 + 44.0) + 0.3 * sandGradientNoise(worldXZ / 1.1 + 2.0));
	float amplitude = mix(0.006, 0.014, smoothstep(-0.55,0.55,
			sandGradientNoise(worldXZ / 4.7 + 61.0))) * G.beach.y;
	float slopeMagnitude = length(base.slope);
	float survival = rippleSurvival(field.moisture, field.disturbance, slopeMagnitude, field.waterDepth);
	field.soil = soilShare(uv);
	field.rippleAmplitude = amplitude * coverage * (1.0 - 0.78 * field.compaction) * survival * (1.0 - field.soil);

	field.sedimentTint = smoothstep(-0.3, 0.6, sandGradientNoise(worldXZ / 17.0 + 90.0) * 0.8 + sandGradientNoise(worldXZ / 3.7 + 12.0) * 0.4);
	field.mineralRichness = smoothstep(0.1, 0.8, sandGradientNoise(worldXZ / 6.5 + 140.0));
	field.loose = 0.0;
	field.pressed = 0.0;
	field.reliefScale = 1.0;

	return field;
}

#endif
