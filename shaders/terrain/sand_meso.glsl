// Sand MESO layer (2-80 cm): broken, asymmetric wind ripples with variable wavelength,
// direction and continuity, plus accumulations, hollows and tiny erosion channels.
// Returns height in metres. `cutoff` is the smallest feature wavelength worth resolving
// (pixel footprint in the fragment stage, a camera-distance rule in the vertex stage).
#ifndef SAND_MESO_GLSL
#define SAND_MESO_GLSL

#include "sand_field.glsl"

// Domain-warped, asymmetric ripple train with crest breakup. Output roughly in [-1, 1].
float windRippleProfile(SandField field, vec2 position, float wavelength, float cutoff, float seed) {
	float fade = footprintFade(wavelength, cutoff);
	if (fade <= 0.0) {
		return 0.0;
	}

	vec2 direction = field.rippleDirection;
	vec2 crestDirection = vec2(-direction.y, direction.x);
	float along = dot(position, direction);
	float across = dot(position, crestDirection);

	// Phase warp bends crests, varies local wavelength and creates bifurcations.
	float warp = 1.2 * sandGradientNoise(position / 3.2 + seed)
			+ 0.27 * sandGradientNoise(position / 0.82 + seed * 2.0)
			+ 0.06 * sandGradientNoise(position / 0.29 + seed);
	float phase = along / wavelength + warp;

	// Continuity: elongated along the crest, short across it, so crests start and stop.
	float continuity = sandGradientNoise(vec2(across / (wavelength * 6.0), phase * 0.9) + seed * 5.0);
	float breakup = smoothstep(-0.55, 0.35, continuity);
	float strength = 0.72 + 0.28 * sandGradientNoise(vec2(across / (wavelength * 14.0), along / (wavelength * 9.0)) + seed * 9.0);

	float angle = 6.2831853 * phase;
	float profile = (sin(angle) + 0.3 * sin(2.0 * angle + 0.7)) * 0.78;

	return profile * breakup * strength * fade;
}

// Small hollows and bumps from jittered cells (animal scuffs, wind pits).
float sandPockHeight(vec2 position, float cutoff) {
	float cellSize = 0.19;
	float fade = footprintFade(cellSize * 0.5, cutoff);
	if (fade <= 0.0) {
		return 0.0;
	}

	vec3 cell = sandWorley(position / cellSize + 11.0);
	float present = step(0.72, cell.z);
	float radius = 0.28 + 0.2 * fract(cell.z * 13.0);
	float bowl = 1.0 - smoothstep(0.0, radius, cell.x);
	float polarity = fract(cell.z * 31.0) > 0.35 ? -1.0 : 0.6;

	return polarity * present * bowl * bowl * fade;
}

// Narrow shallow channels elongated roughly towards the sea (+Z).
float sandChannelDepth(vec2 position, float cutoff) {
	float fade = footprintFade(0.05, cutoff);
	if (fade <= 0.0) {
		return 0.0;
	}

	vec2 stretched = vec2(position.x / 0.35, position.y / 1.7) + vec2(0.4 * sandGradientNoise(position / 1.3), 0.0);
	float line = abs(sandGradientNoise(stretched + 71.0));
	float region = smoothstep(0.0, 0.45, sandGradientNoise(position / 8.0 + 33.0));

	return (1.0 - smoothstep(0.0, 0.18, line)) * region * fade;
}

float sandMesoHeight(SandField field, vec2 position, float cutoff) {
	float height = 0.0;

	// Large irregular accumulations and flats, 0.5 - 3 m across.
	height += 0.014 * sandFbm(position, 2.6, 3, cutoff, 2.0) * (1.0 - 0.6 * field.compaction);
	if (field.reliefScale > 0.0) {
		height += 0.0035 * sandPockHeight(position, cutoff) * (1.0 - 0.7 * field.compaction) * field.reliefScale;
		height -= 0.0009 * sandChannelDepth(position, cutoff) * (1.0 - field.compaction) * field.reliefScale;
	}

	if (field.rippleAmplitude > 1e-5) {
		float main = windRippleProfile(field, position, field.rippleWavelength, cutoff, 0.0);
		float fine = windRippleProfile(field, position + 3.7, field.rippleWavelength * 0.42, cutoff, 1.0);
		float rippleHeight = main + 0.12 * fine;
		height += field.rippleAmplitude * rippleHeight;
	}

	// Suppress centimetre-scale displacement where a millimetre-thick
	// sheet must stay connected to the simulated bed. Let it return on
	// the dry bank. Keep the grain layer in the fragment material.
	float washZone = smoothstep(0.46, 0.90, field.moisture);
	float waterCover = smoothstep(0.0, 0.0012, field.waterDepth);
	return height * (1.0 - max(0.68 * washZone, waterCover));
}

// Height gradient of the meso layer by forward differences (dh/dx, dh/dz).
vec2 sandMesoSlope(SandField field, vec2 position, float cutoff, out float centerHeight) {
	float step = clamp(0.6 * cutoff, 0.002, 0.03);
	centerHeight = sandMesoHeight(field, position, cutoff);
	float shiftedX = sandMesoHeight(field, position + vec2(step, 0.0), cutoff);
	float shiftedZ = sandMesoHeight(field, position + vec2(0.0, step), cutoff);

	return vec2(shiftedX - centerHeight, shiftedZ - centerHeight) / step;
}

#endif
