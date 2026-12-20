// Surfaces the sand particles move on: the rock field (rock_field.glsl, every instance) and the
// sand heightfield (sandSurfaceHeight / sandSurfaceNormal), plus the procedural relief of the
// rock that channels sliding sand into rivulets and holds a speckled residue in rough patches.
// Requires: sand_relief.glsl.
#ifndef SAND_PARTICLE_SURFACE_GLSL
#define SAND_PARTICLE_SURFACE_GLSL

#include "sand_relief.glsl"
#include "terrain_height.glsl"
#include "rock_field.glsl"

// Rivulet channels: valleys of a noise stretched along the vertical, so on the flanks of the rock
// they line up with the fall line. Features ~3.5 cm across, ~15 cm long.
const vec3 ROCK_CHANNEL_FREQUENCY = vec3(28.0, 7.0, 28.0);
// Equivalent surface slope amplitude of the channel relief.
const float ROCK_CHANNEL_STRENGTH = 0.16;

struct SurfaceContact {
	float distance;  // signed distance above the surface (m)
	vec3 normal;     // unit outward normal
};

bool particleRockEnabled() {
	return rockEnabled() && rockCount() > 0;
}

// Beyond this distance from every rock the contact normal is not needed (particles only react to
// rocks within a few centimetres).
const float ROCK_CONTACT_NORMAL_RANGE = 0.25;

// Contact with the real rock field (shaders/common/rock_field.glsl): every instance, including
// rocks that were moved or thrown.
SurfaceContact rockContact(vec3 worldPos) {
	SurfaceContact contact;
	contact.distance = 1e6;
	contact.normal = vec3(0.0, 1.0, 0.0);
	if (!particleRockEnabled()) {
		return contact;
	}

	int nearest;
	float distance = rockDistanceListed(worldPos, nearest);
	if (nearest >= 0) {
		contact.distance = distance;
		if (distance < ROCK_CONTACT_NORMAL_RANGE) {
			contact.normal = rockInstanceNormal(nearest, worldPos);
		}
	}

	return contact;
}

// Distance above the sand measured vertically, with the heightfield normal.
SurfaceContact sandContact(vec3 worldPos) {
	SurfaceContact contact;
	contact.distance = worldPos.y - sandSurfaceHeight(worldPos.xz);
	contact.normal = sandSurfaceNormal(worldPos.xz);

	return contact;
}

// ---- Procedural rock relief ------------------------------------------------------------------

float rockHash(vec3 cell) {
	cell = fract(cell * vec3(0.1031, 0.1030, 0.0973));
	cell += dot(cell, cell.yxz + 33.33);

	return fract((cell.x + cell.y) * cell.z);
}

// Value noise in [-1, 1] with its analytic gradient (xyz) in noise space.
vec4 rockValueNoise(vec3 position) {
	vec3 cell = floor(position);
	vec3 local = position - cell;
	vec3 blend = local * local * local * (local * (local * 6.0 - 15.0) + 10.0);
	vec3 blendDerivative = 30.0 * local * local * (local * (local - 2.0) + 1.0);

	float a = rockHash(cell);
	float b = rockHash(cell + vec3(1.0, 0.0, 0.0));
	float c = rockHash(cell + vec3(0.0, 1.0, 0.0));
	float d = rockHash(cell + vec3(1.0, 1.0, 0.0));
	float e = rockHash(cell + vec3(0.0, 0.0, 1.0));
	float f = rockHash(cell + vec3(1.0, 0.0, 1.0));
	float g = rockHash(cell + vec3(0.0, 1.0, 1.0));
	float h = rockHash(cell + vec3(1.0, 1.0, 1.0));

	float k1 = b - a;
	float k2 = c - a;
	float k3 = e - a;
	float k4 = a - b - c + d;
	float k5 = a - c - e + g;
	float k6 = a - b - e + f;
	float k7 = -a + b + c - d + e - f - g + h;

	float value = a + k1 * blend.x + k2 * blend.y + k3 * blend.z + k4 * blend.x * blend.y
		+ k5 * blend.y * blend.z + k6 * blend.z * blend.x + k7 * blend.x * blend.y * blend.z;
	vec3 gradient = blendDerivative * vec3(
		k1 + k4 * blend.y + k6 * blend.z + k7 * blend.y * blend.z,
		k2 + k5 * blend.z + k4 * blend.x + k7 * blend.z * blend.x,
		k3 + k6 * blend.x + k5 * blend.y + k7 * blend.x * blend.y
	);

	return vec4(2.0 * value - 1.0, 2.0 * gradient);
}

// World-space gradient of the channel relief (dimensionless slope per metre of relief height).
vec3 rockChannelGradient(vec3 worldPos) {
	vec3 local = worldPos;
	vec4 coarse = rockValueNoise(local * ROCK_CHANNEL_FREQUENCY);
	vec4 fine = rockValueNoise(local * ROCK_CHANNEL_FREQUENCY * 2.1 + 17.0);
	vec3 gradient = coarse.yzw * ROCK_CHANNEL_FREQUENCY + 0.5 * fine.yzw * ROCK_CHANNEL_FREQUENCY * 2.1;

	// Normalised so the relief acts like a slope of about ROCK_CHANNEL_STRENGTH.
	return gradient * (ROCK_CHANNEL_STRENGTH / ROCK_CHANNEL_FREQUENCY.x);
}

// Rough (0) to smooth (1) patches of the rock surface, ~10 cm across.
float rockRoughPatch(vec3 worldPos) {
	vec3 local = worldPos;
	float value = rockValueNoise(local * 9.0 + 41.0).x + 0.5 * rockValueNoise(local * 23.0 + 7.0).x;

	return smoothstep(-0.4, 0.6, value);
}

#endif
