// Sand MICRO layer (0.1-10 mm): individual grains, clumps, mineral colour, sparse dark
// grains, glint grains and filtered micro-occlusion. Every term is faded by the pixel
// footprint; what the pixel cannot resolve is replaced by a statistical grain-noise term
// whose amplitude follows the averaging law, so stills stay crisp and motion stays calm.
#ifndef SAND_MICRO_GLSL
#define SAND_MICRO_GLSL

#include "sand_noise.glsl"

const float GRAIN_CELL = 0.0014;         // m, spacing of individually modelled grains
const float CLUMP_WAVELENGTH = 0.0042;   // m
const float GRANULE_WAVELENGTH = 0.013;  // m
const float PATCH_WAVELENGTH = 0.045;    // m

struct SandMicro {
	vec2 slope;          // normal perturbation (dh/dx, dh/dz)
	float shade;         // albedo multiplier (colour variation, minerals, occlusion)
	float occlusion;     // cavity darkening, applied to ambient too
	float glintMask;     // 1 when this grain is a glinting flake
	vec2 glintTilt;      // flake normal offset
	float filmBreak;     // 0..1 how high this spot stands (grains poking through a water film)
};

// Nearest jittered grain among the four closest cells.
// Returns x = distance in cell units, yz = vector from grain centre, w = random id.
vec4 nearestGrain(vec2 grainPosition) {
	ivec2 baseCell = ivec2(floor(grainPosition));
	vec2 local = fract(grainPosition);
	ivec2 direction = ivec2(local.x > 0.5 ? 1 : -1, local.y > 0.5 ? 1 : -1);
	ivec2 candidates[4] = ivec2[4](ivec2(0), ivec2(direction.x, 0), ivec2(0, direction.y), direction);

	float bestDistance = 9.0;
	vec2 bestOffset = vec2(0.0);
	float bestId = 0.0;
	for (int index = 0; index < 4; index++) {
		ivec2 cell = baseCell + candidates[index];
		vec2 random = sandHash2(cell);
		vec2 center = vec2(cell) + 0.5 + (random - 0.5) * 0.85;
		vec2 offset = grainPosition - center;
		float distanceToCenter = length(offset);
		if (distanceToCenter < bestDistance) {
			bestDistance = distanceToCenter;
			bestOffset = offset;
			bestId = fract(random.x * 12.9898 + random.y * 78.233);
		}
	}

	return vec4(bestDistance, bestOffset, bestId);
}

// Statistical grain noise for detail below the pixel: hard-edged cells about one pixel
// wide (so stills stay crisp), cross-faded between adjacent power-of-two cell sizes, with an
// amplitude that shrinks as 1 / footprint like an averaged grain sum.
float statisticalGrain(vec2 worldXZ, float footprint) {
	float level = log2(max(footprint * 1.55, 0.0012));
	float lower = floor(level);
	float blend = smoothstep(0.0,1.0,level - lower);
	vec2 rotated = SAND_OCTAVE_ROTATION * worldXZ;
	float cellLow = exp2(lower);
	// Both sides of an octave boundary must address the same random field.
	float noiseLow = sandHash1(ivec2(floor(rotated / cellLow)) + 313) - 0.5;
	float noiseHigh = sandHash1(ivec2(floor(rotated / (cellLow * 2.0))) + 313) - 0.5;
	float amplitude = clamp(0.00068 / max(footprint,0.0001), 0.0, 0.34) * smoothstep(0.0005, 0.0016, footprint);

	// Sparse dark / bright specks (mineral grains and quartz) on top of the soft variation.
	float speckLow = step(0.94, noiseLow + 0.5) * 0.5 - step(noiseLow + 0.5, 0.05) * 0.9;
	float speckHigh = step(0.94, noiseHigh + 0.5) * 0.5 - step(noiseHigh + 0.5, 0.05) * 0.9;
	float speck = mix(speckLow, speckHigh, blend);

	return (mix(noiseLow, noiseHigh, blend) + 0.45 * speck) * amplitude;
}

SandMicro sandMicro(vec2 worldXZ, float footprint, float mineralRichness) {
	SandMicro micro;
	micro.slope = vec2(0.0);
	micro.glintMask = 0.0;
	micro.glintTilt = vec2(0.0);

	float logShade = 0.0;
	float height = 0.0;

	// Individual grains.
	float grainFade = grainFootprintFade(GRAIN_CELL, footprint);
	float grainShade = 1.0;
	if (grainFade > 0.0) {
		vec4 grain = nearestGrain(SAND_OCTAVE_ROTATION * worldXZ / GRAIN_CELL);
		float radius = 0.62 + 0.3 * fract(grain.w * 5.7);
		float distanceInRadius = grain.x / radius;
		float profile = max(1.0 - distanceInRadius * distanceInRadius, 0.0);
		vec2 grainOffset = vec2(grain.y, grain.z);
		micro.slope += -0.5 * profile * (transpose(SAND_OCTAVE_ROTATION) * grainOffset) / (radius * radius) * grainFade;
		height += profile * profile * grainFade;

		float lightness = 0.78 + 0.45 * fract(grain.w * 91.7);
		float darkChance = 0.02 * (1.0 + 2.5 * mineralRichness);
		float isDark = step(1.0 - darkChance, fract(grain.w * 43.3));
		float isBright = step(0.965, fract(grain.w * 17.9));
		grainShade = mix(lightness, 0.38, isDark) * mix(1.0, 1.22, isBright);
		float isFlake = step(0.972, fract(grain.w * 29.1));
		micro.glintMask = isFlake * grainFade * step(distanceInRadius, 0.9);
		micro.glintTilt = (sandHash2(ivec2(grain.w * 9973.0, grain.w * 4231.0)) - 0.5) * 0.7;
	}
	logShade += log(mix(1.0, grainShade, grainFade));

	// Clumps, granules and mineral patches: each carries both relief and colour.
	float clumpFade = grainFootprintFade(CLUMP_WAVELENGTH, footprint);
	if (clumpFade > 0.0) {
		vec3 clump = sandNoiseDerivative(worldXZ / CLUMP_WAVELENGTH + 3.0);
		micro.slope += 0.072 * clump.yz * clumpFade;
		logShade += 0.2 * clump.x * clumpFade;
		height += 0.25 * clump.x * clumpFade;
	}

	float granuleFade = grainFootprintFade(GRANULE_WAVELENGTH, footprint);
	if (granuleFade > 0.0) {
		vec3 granule = sandNoiseDerivative(worldXZ / GRANULE_WAVELENGTH + 17.0);
		micro.slope += 0.034 * granule.yz * granuleFade;
		logShade += 0.16 * granule.x * granuleFade;
		height += 0.3 * granule.x * granuleFade;
	}

	float mottle = sandGradientNoise(worldXZ / PATCH_WAVELENGTH + 4.0) * footprintFade(PATCH_WAVELENGTH, footprint);
	logShade += 0.12 * mottle;

	// Unresolved grains average out to a faint statistical shimmer-free noise.
	float statistical = statisticalGrain(worldXZ, footprint);
	logShade += statistical * 0.84;

	micro.shade = exp(logShade);
	micro.occlusion = clamp(0.8 + 0.2 * (height * 0.5 + 0.5), 0.55, 1.0);
	micro.filmBreak = clamp(0.5 + 0.35 * height + 2.0 * statistical, 0.0, 1.0);

	return micro;
}

#endif
