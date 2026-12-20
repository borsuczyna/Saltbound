// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/world/flora/plant.wgsl
//
// Wind on one vertex of a plant, metres in world space, after TreeGen's own: the plant sways as a
// whole with the square of its height share, gusts run across the wood with the wind, fronds swing
// and bob with their distance along the rachis, and every leaflet flutters about its midrib with
// its own phase and stiffness. Grass and shrubs add the lean of the bend field (flora_bend.glsl).
#ifndef FLORA_WIND_GLSL
#define FLORA_WIND_GLSL

#include "flora_common.glsl"

struct FloraWindInput {
	vec3 rest;             // world position at rest
	vec3 foot;
	vec4 crown;            // world crown centre, radius
	vec3 normal;
	vec4 weights;          // sway, branch, flutter, phase (FloraVertex.wind)
	float height;          // model height (m) at scale 1
	float scale;
	float swing;           // how far the fronds swing
	float flexibility;     // 0 stiff .. 1 limp leaflets
	float span;            // length of a leaflet or leaf (m)
	float stiffness;       // 1 a tall palm; small plants more: they sway and swing far less
	float seed;
};

float floraGust(vec3 rest, vec3 foot, float offset, float time) {
	return sin(time * 1.72 + offset + dot(rest.xz - foot.xz, vec2(0.35, 0.22)));
}

vec3 floraWind(FloraWindInput windInput, float time) {
	float force = floraFrame.wind.z;
	if (force <= 0.0) {
		return vec3(0.0);
	}

	vec3 direction = vec3(floraFrame.wind.x, 0.0, floraFrame.wind.y);
	vec3 rest = windInput.rest;
	vec3 foot = windInput.foot;
	float offset = windInput.seed * 6.2831853 - dot(foot.xz, floraFrame.wind.xy) * 0.09;
	float gust = floraGust(rest, foot, offset, time);
	float plantHeight = windInput.height * windInput.scale;
	float sway = windInput.weights.x;
	float swayAmount = force * sway * sway * min(1.0, plantHeight * 0.55)
		* (0.084 + 0.112 * gust + 0.047 * sin(time * 2.45 + (rest.y - foot.y) + offset));
	float stiffness = max(windInput.stiffness, 0.1);
	vec3 displacement = direction * swayAmount * windInput.scale * 1.6 / stiffness;

	float branch = windInput.weights.y;
	if (branch > 0.0) {
		// The crown: fronds swing with the gusts and bob, the tips most; neighbouring fronds
		// move together (their angle round the crown sets the phase).
		vec2 fromCrown = rest.xz - windInput.crown.xz;
		float around = atan(fromCrown.y, fromCrown.x + 1.0e-4);
		float swingAt = force * windInput.swing * branch * branch * windInput.scale
			* (0.55 + 0.45 * sin(time * 1.31 + offset * 1.7 + 0.6 * gust));
		float bob = sin(time * 1.93 + around * 3.0 + offset) * (0.6 + 0.4 * gust);
		vec3 crownSwing = (direction * 0.12 + vec3(0.0, 0.05, 0.0) * gust) * swingAt;
		crownSwing.y += 0.035 * bob * swingAt;
		displacement += crownSwing / stiffness;
	}

	float flutter = windInput.weights.z;
	if (flutter > 0.0) {
		float phase = 6.2831853 * windInput.weights.w + offset;
		float rate = 8.0 + windInput.flexibility * 7.0;
		float t = time * rate + phase;
		float tip = flutter * flutter * windInput.span * force * (0.055 + 0.13 * windInput.flexibility) * windInput.scale;
		float wave = sin(t) + 0.34 * sin(time * rate * 1.71 + 2.71 * phase);
		// Leaves keep fluttering on a stiff plant, a little less.
		displacement += tip * (0.78 + 0.27 * gust) * (windInput.normal * wave + vec3(direction.x, 0.35, direction.z) * 0.48 * cos(t))
			/ sqrt(stiffness);
	}

	return displacement;
}

// A stem leaning by `lean` (tip angle) bends over its height: the tip moves out and down.
vec3 floraLeanDisplacement(vec2 lean, float heightShare, float plantHeight) {
	float amount = length(lean);
	if (amount < 1.0e-4) {
		return vec3(0.0);
	}

	float angle = min(amount, 1.35) * heightShare * heightShare;
	vec2 direction = lean / amount;
	float reach = plantHeight * heightShare;
	return vec3(direction.x * sin(angle), cos(angle) - 1.0, direction.y * sin(angle)) * reach;
}

#endif
