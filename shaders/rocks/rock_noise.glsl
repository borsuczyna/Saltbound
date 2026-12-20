// Rock noise toolkit: integer-hashed 3D gradient noise and fractal sums with footprint
// band-limiting. Used by the shape bake (rock_shape.glsl) and the surface material
// (rock_material.glsl). Integer hashing keeps millimetre-scale features stable.
#ifndef ROCK_NOISE_GLSL
#define ROCK_NOISE_GLSL

const mat3 ROCK_OCTAVE_ROTATION = mat3(
	0.00, 0.80, 0.60,
	-0.80, 0.36, -0.48,
	-0.60, -0.48, 0.64
);

uvec3 rockHashPcg3(uvec3 value) {
	value = value * 1664525u + 1013904223u;
	value.x += value.y * value.z;
	value.y += value.z * value.x;
	value.z += value.x * value.y;
	value ^= value >> 16u;
	value.x += value.y * value.z;
	value.y += value.z * value.x;
	value.z += value.x * value.y;

	return value;
}

// Uniform random vec3 in [0,1) for an integer lattice point.
vec3 rockHash3(ivec3 lattice) {
	return vec3(rockHashPcg3(uvec3(lattice))) * (1.0 / 4294967296.0);
}

vec3 rockLatticeGradient(ivec3 lattice) {
	return rockHash3(lattice) * 2.0 - 1.0;
}

// Gradient noise with a quintic fade, roughly in [-1, 1].
float rockGradientNoise(vec3 position) {
	ivec3 lattice = ivec3(floor(position));
	vec3 fraction = position - vec3(lattice);
	vec3 fade = fraction * fraction * fraction * (fraction * (fraction * 6.0 - 15.0) + 10.0);

	float corners[8];
	for (int corner = 0; corner < 8; corner++) {
		ivec3 offset = ivec3(corner & 1, (corner >> 1) & 1, (corner >> 2) & 1);
		corners[corner] = dot(rockLatticeGradient(lattice + offset), fraction - vec3(offset));
	}

	float bottomFront = mix(corners[0], corners[1], fade.x);
	float bottomBack = mix(corners[2], corners[3], fade.x);
	float topFront = mix(corners[4], corners[5], fade.x);
	float topBack = mix(corners[6], corners[7], fade.x);

	return 1.6 * mix(mix(bottomFront, bottomBack, fade.y), mix(topFront, topBack, fade.y), fade.z);
}

// 1 when a feature of this size is resolved by the pixel footprint, 0 when it must average out.
float rockFootprintFade(float featureSize, float footprint) {
	return 1.0 - smoothstep(0.15 * featureSize, 0.6 * featureSize, footprint);
}

// Fractal sum of `octaves` octaves starting at `wavelength` (same units as position).
// Octaves finer than the footprint fade to their mean (zero), which keeps TAA stable.
float rockFbm(vec3 position, float wavelength, int octaves, float footprint) {
	float sum = 0.0;
	float amplitude = 1.0;
	float normalisation = 0.0;
	vec3 point = position / wavelength;

	for (int octave = 0; octave < octaves; octave++) {
		float fade = rockFootprintFade(wavelength, footprint);
		sum += amplitude * fade * rockGradientNoise(point);
		normalisation += amplitude;
		point = ROCK_OCTAVE_ROTATION * point * 2.03 + vec3(11.7, 3.1, 7.9);
		wavelength *= 0.4926;
		amplitude *= 0.5;
	}

	return sum / normalisation;
}

#endif
