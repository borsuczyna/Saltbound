// Procedural rock shapes in local units, evaluated once per voxel by rock_bake.comp.
//
// Construction (matches the granite boulders of the reference film):
//   1. smooth union of ellipsoid lobes: rounded "pillow" masses,
//   2. a rounded convex polytope of random planes cuts flat weathered faces into it,
//   3. a flat base so the rock rests on the sand,
//   4. low-frequency lumps and fine relief,
//   5. weathering pits (tafoni),
//   6. joint cracks: narrow slots with rounded shoulders down to a limited depth.
// The result is only approximately Euclidean; marching uses a step factor below one.
#ifndef ROCK_SHAPE_GLSL
#define ROCK_SHAPE_GLSL

#include "rock_field.glsl"
#include "rock_noise.glsl"

const int ROCK_MAX_FACETS = 16;

float rockSmoothMin(float a, float b, float radius) {
	float blend = clamp(0.5 + 0.5 * (b - a) / radius, 0.0, 1.0);
	return mix(b, a, blend) - radius * blend * (1.0 - blend);
}

float rockSmoothMax(float a, float b, float radius) {
	return -rockSmoothMin(-a, -b, radius);
}

// Approximate ellipsoid distance (bounded gradient, exact on the surface).
float rockEllipsoidDistance(vec3 point, vec3 radii) {
	float scaled = length(point / radii);
	float gradient = length(point / (radii * radii));
	return scaled * (scaled - 1.0) / max(gradient, 1.0e-6);
}

// Support distance of the lobe union along a unit direction.
float rockLobeSupport(RockArchetype archetype, vec3 direction) {
	float support = -1.0e3;
	int lobes = int(archetype.counts.x + 0.5);
	for (int lobe = 0; lobe < lobes; lobe++) {
		vec3 center = archetype.lobeCenters[lobe].xyz;
		vec3 radii = archetype.lobeRadii[lobe].xyz;
		support = max(support, dot(center, direction) + length(radii * direction));
	}

	return support;
}

// Unit normal of facet plane `index`, spread over the sphere by a seeded Fibonacci lattice.
vec3 rockFacetNormal(int index, int count, float seed) {
	vec3 jitter = rockHash3(ivec3(index, int(seed * 977.0), 17)) - 0.5;
	float height = 1.0 - (float(index) + 0.5) / float(count) * 2.0;
	float ring = sqrt(max(1.0 - height * height, 0.0));
	float angle = float(index) * 2.39996323 + seed * 6.2831853;
	vec3 direction = vec3(cos(angle) * ring, height, sin(angle) * ring);

	return normalize(direction + jitter * 0.55);
}

float rockLobeDistance(RockArchetype archetype, vec3 point) {
	float body = 1.0e3;
	int lobes = int(archetype.counts.x + 0.5);
	for (int lobe = 0; lobe < lobes; lobe++) {
		vec3 offset = point - archetype.lobeCenters[lobe].xyz;
		body = rockSmoothMin(body, rockEllipsoidDistance(offset, archetype.lobeRadii[lobe].xyz), archetype.form.w);
	}

	return body;
}

float rockFacetDistance(RockArchetype archetype, vec3 point) {
	int facetCount = min(int(archetype.counts.w + 0.5), ROCK_MAX_FACETS);
	float polytope = -1.0e3;
	for (int facet = 0; facet < facetCount; facet++) {
		vec3 normal = rockFacetNormal(facet, facetCount, archetype.facets.z);
		float inset = archetype.facets.x * (0.55 + 0.9 * rockHash3(ivec3(facet, 3, int(archetype.facets.z * 131.0))).x);
		float offset = rockLobeSupport(archetype, normal) - inset;
		polytope = max(polytope, dot(point, normal) - offset);
	}

	return polytope;
}

float rockCrackCarve(RockArchetype archetype, vec3 point, float body) {
	int crackCount = int(archetype.counts.y + 0.5);
	for (int crack = 0; crack < crackCount; crack++) {
		vec4 plane = archetype.cracks[crack];
		vec4 shape = archetype.crackShapes[crack];
		float wander = rockGradientNoise(point * 3.1 + float(crack) * 7.3) * shape.z
				+ rockGradientNoise(point * 9.7 + float(crack) * 3.1) * shape.z * 0.25;
		float across = dot(point, plane.xyz) - plane.w + wander;
		float width = shape.x * (0.65 + 0.7 * (0.5 + 0.5 * rockGradientNoise(point * 4.3 + 19.0)));
		float slot = max(abs(across) - width, -(body + shape.y));
		body = rockSmoothMax(body, -slot, shape.w);
	}

	return body;
}

float rockShapeDistance(RockArchetype archetype, vec3 point) {
	float body = rockLobeDistance(archetype, point);

	if (archetype.counts.w > 0.5) {
		body = rockSmoothMax(body, rockFacetDistance(archetype, point), archetype.facets.y);
	}

	body = rockSmoothMax(body, archetype.form.z - point.y, 0.05);

	vec3 seeded = point + archetype.facets.z * vec3(13.1, 7.7, 3.3);
	body += archetype.form.x * rockFbm(seeded, archetype.form.y, 3, 0.0);
	body += archetype.facets.w * rockFbm(seeded + 41.0, 0.09, 3, 0.0);

	int pitCount = int(archetype.counts.z + 0.5);
	for (int pit = 0; pit < pitCount; pit++) {
		vec4 sphere = archetype.pits[pit];
		float wobble = 1.0 + 0.25 * rockGradientNoise(point * 11.0 + float(pit));
		body = rockSmoothMax(body, -(length(point - sphere.xyz) - sphere.w * wobble), 0.035);
	}

	return rockCrackCarve(archetype, point, body);
}

#endif
