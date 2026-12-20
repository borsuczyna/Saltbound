// Sand noise toolkit: integer-hashed gradient noise, Worley cells and footprint
// band-limiting. Integer hashing keeps millimetre-scale cells stable far from the origin.
#ifndef SAND_NOISE_GLSL
#define SAND_NOISE_GLSL

const mat2 SAND_OCTAVE_ROTATION = mat2(0.8, 0.6, -0.6, 0.8);

uvec2 sandHashPcg(uvec2 value) {
	value = value * 1664525u + 1013904223u;
	value.x += value.y * 1664525u;
	value.y += value.x * 1664525u;
	value ^= value >> 16u;
	value.x += value.y * 1664525u;
	value.y += value.x * 1664525u;
	value ^= value >> 16u;

	return value;
}

// Uniform random vec2 in [0,1) for an integer cell.
vec2 sandHash2(ivec2 cell) {
	return vec2(sandHashPcg(uvec2(cell))) * (1.0 / 4294967296.0);
}

float sandHash1(ivec2 cell) {
	return sandHash2(cell).x;
}

// 1 when a feature of this size is resolved by the pixel, 0 when it must be averaged out.
float footprintFade(float featureSize, float footprint) {
	return 1.0 - smoothstep(0.13 * featureSize, 0.5 * featureSize, footprint);
}

// Looser fade for individually modelled grains: keeps them crisp until about one pixel.
float grainFootprintFade(float featureSize, float footprint) {
	return 1.0 - smoothstep(0.28 * featureSize, 0.9 * featureSize, footprint);
}

// Classic gradient noise, roughly in [-1, 1].
float sandGradientNoise(vec2 position) {
	ivec2 cell = ivec2(floor(position));
	vec2 local = fract(position);
	vec2 blend = local * local * local * (local * (local * 6.0 - 15.0) + 10.0);

	vec2 g00 = sandHash2(cell) * 2.0 - 1.0;
	vec2 g10 = sandHash2(cell + ivec2(1, 0)) * 2.0 - 1.0;
	vec2 g01 = sandHash2(cell + ivec2(0, 1)) * 2.0 - 1.0;
	vec2 g11 = sandHash2(cell + ivec2(1, 1)) * 2.0 - 1.0;

	float v00 = dot(g00, local);
	float v10 = dot(g10, local - vec2(1.0, 0.0));
	float v01 = dot(g01, local - vec2(0.0, 1.0));
	float v11 = dot(g11, local - vec2(1.0, 1.0));

	return 1.7 * mix(mix(v00, v10, blend.x), mix(v01, v11, blend.x), blend.y);
}


// Gradient noise with analytic derivative: x = value, yz = d/dposition.
vec3 sandNoiseDerivative(vec2 position) {
	ivec2 cell = ivec2(floor(position));
	vec2 local = fract(position);
	vec2 blend = local * local * local * (local * (local * 6.0 - 15.0) + 10.0);
	vec2 blendSlope = 30.0 * local * local * (local - 1.0) * (local - 1.0);

	vec2 ga = sandHash2(cell) * 2.0 - 1.0;
	vec2 gb = sandHash2(cell + ivec2(1, 0)) * 2.0 - 1.0;
	vec2 gc = sandHash2(cell + ivec2(0, 1)) * 2.0 - 1.0;
	vec2 gd = sandHash2(cell + ivec2(1, 1)) * 2.0 - 1.0;

	float va = dot(ga, local);
	float vb = dot(gb, local - vec2(1.0, 0.0));
	float vc = dot(gc, local - vec2(0.0, 1.0));
	float vd = dot(gd, local - vec2(1.0, 1.0));
	float cross = va - vb - vc + vd;

	float value = va + blend.x * (vb - va) + blend.y * (vc - va) + blend.x * blend.y * cross;
	vec2 gradient = ga + blend.x * (gb - ga) + blend.y * (gc - ga) + blend.x * blend.y * (ga - gb - gc + gd)
		+ blendSlope * (vec2(blend.y, blend.x) * cross + vec2(vb, vc) - va);

	return 1.7 * vec3(value, gradient);
}

// Gradient noise of a given wavelength (metres), faded out when the pixel cannot resolve it.
float sandBandNoise(vec2 worldXZ, float wavelength, float footprint, float seed) {
	float fade = footprintFade(wavelength, footprint);
	if (fade <= 0.0) {
		return 0.0;
	}

	return sandGradientNoise(worldXZ / wavelength + seed * 37.7) * fade;
}

// Fractal sum of rotated gradient noise, starting at `wavelength` and halving each octave.
float sandFbm(vec2 worldXZ, float wavelength, int octaves, float footprint, float seed) {
	float sum = 0.0;
	float amplitude = 0.5;
	vec2 position = worldXZ / wavelength + seed * 37.7;
	float size = wavelength;
	for (int octave = 0; octave < octaves; octave++) {
		sum += amplitude * sandGradientNoise(position) * footprintFade(size, footprint);
		position = SAND_OCTAVE_ROTATION * position * 2.0;
		amplitude *= 0.5;
		size *= 0.5;
	}

	return sum * 1.6;
}

// Worley cells: x = distance to the nearest jittered point, y = second nearest, z = random id of nearest.
vec3 sandWorley(vec2 position) {
	ivec2 base = ivec2(floor(position));
	vec2 local = fract(position);
	float nearest = 8.0;
	float second = 8.0;
	float id = 0.0;
	for (int offsetY = -1; offsetY <= 1; offsetY++) {
		for (int offsetX = -1; offsetX <= 1; offsetX++) {
			ivec2 neighbour = ivec2(offsetX, offsetY);
			vec2 random = sandHash2(base + neighbour);
			vec2 delta = vec2(neighbour) + random - local;
			float distanceSquared = dot(delta, delta);
			if (distanceSquared < nearest) {
				second = nearest;
				nearest = distanceSquared;
				id = fract(random.x * 7.31 + random.y * 3.17);
			} else if (distanceSquared < second) {
				second = distanceSquared;
			}
		}
	}

	return vec3(sqrt(nearest), sqrt(second), id);
}

#endif
