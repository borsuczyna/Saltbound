// Sand MESO layer (2-80 cm): broken, asymmetric wind ripples with variable wavelength,
// direction and continuity, plus accumulations, hollows and tiny erosion channels.
// Returns height in metres. `cutoff` is the smallest feature wavelength worth resolving
// (pixel footprint in the fragment stage, a camera-distance rule in the vertex stage).
#ifndef SAND_MESO_GLSL
#define SAND_MESO_GLSL

#include "sand_field.glsl"

// A bounded phase warp changes local direction and spacing without multiplying
// position by a drifting frequency. Return phase in cycles and its XZ gradient.
vec3 ripplePhase(SandField field, vec2 p) {
	vec2 d = field.rippleDirection;
	vec2 side = vec2(-d.y,d.x);
	vec2 q = vec2(dot(p,d),dot(p,side));
	vec3 bend = sandNoiseDerivative(q * vec2(0.55,1.05) + 17.0);
	float a = 3.7*q.x + 2.0*q.y;
	float b = 8.3*q.y - 1.4*q.x;
	float phase = q.x/field.rippleWavelength + 0.48*sin(a) + 0.135*sin(b) + 0.55*bend.x;
	vec2 local = vec2(1.0/field.rippleWavelength,0.0) + 0.48*cos(a)*vec2(3.7,2.0)
			+ 0.135*cos(b)*vec2(-1.4,8.3) + 0.55*bend.yz*vec2(0.55,1.05);
	return vec3(phase,d*local.x + side*local.y);
}

// A long windward face followed by a short slip face.
float rippleShape(float cycles) {
	float a = 6.2831853 * cycles;
	// Combine the second and third harmonics using one sine/cosine pair.
	float c = cos(a);
	return 0.82 * sin(a) * (0.90 + c * (0.40*c - 0.68));
}

float rippleStrength(SandField field, vec2 p, float phase, float cutoff) {
	float across = dot(p,vec2(-field.rippleDirection.y,field.rippleDirection.x));
	float broken = smoothstep(-0.52,0.23,sandGradientNoise(vec2(across*1.35,phase*0.52)+4.0));
	return field.rippleAmplitude * broken * footprintFade(field.rippleWavelength,cutoff);
}

// Short local horizon search using the same profile as the displaced mesh.
// Sample only the first period. The higher-frequency warp is locally linear.
float rippleShadow(SandField field, vec2 p, float cutoff, vec3 sun) {
	if (field.rippleAmplitude < 0.0004 || sun.y <= 0.0 || sun.y > 0.78) return 1.0;
	vec3 phase = ripplePhase(field,p);
	float rate = dot(phase.yz,sun.xz);
	float h = rippleStrength(field,p,phase.x,cutoff);
	float rise = sun.y - dot(field.baseSlope, sun.xz);
	if (h < 0.00035 || abs(rate) < 0.5 || rise < 0.0) return 1.0;
	float y = h*rippleShape(phase.x);
	float visibility = 1.0;
	for (int i=1;i<=5;i++) {
		float offset = float(i)*0.145;
		float t = offset / abs(rate);
		float clearance = y + t*rise - h*rippleShape(phase.x + sign(rate)*offset);
		float penumbra = 0.00055 + 0.008*t;
		visibility = min(visibility,smoothstep(-penumbra,penumbra,clearance + 0.00055));
	}
	return mix(0.18,1.0,visibility);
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
		vec3 phase = ripplePhase(field,position);
		height += rippleStrength(field,position,phase.x,cutoff) * rippleShape(phase.x);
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
