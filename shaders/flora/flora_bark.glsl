// Coconut palm bark, procedural: pale grey-beige weathered wood with fine vertical fissures and
// fibres; the leaf-scar rings as a crease with a lip above it, unevenly deep and broken in
// places (the ring coordinate comes tilted and wavy from src/world/flora/trunk.rs); darker and
// browner at the damp foot, fresher and browner under the crown, bleached on the side the sun
// and rain beat on, with pale and dark lichen. The relief bends the normal (flora_bump.glsl) and
// darkens its hollows; its fine parts fade out with the pixel footprint (no shimmering).
#ifndef FLORA_BARK_GLSL
#define FLORA_BARK_GLSL

#include "flora_noise.glsl"
#include "flora_bump.glsl"

const float BARK_RING_LIP = 0.011;     // metres, the lip over every scar (as trunk.rs scar_depth)
const float BARK_CREASE = 0.0045;      // depth of the scar crease
const float BARK_CRACK = 0.0035;       // depth of the vertical fissures
const float BARK_FIBRE = 0.0008;
const float BARK_CRACK_CELLS = 30.0;   // fissure cells round the trunk
const float BARK_FIBRE_CELLS = 150.0;

struct FloraBarkInput {
	float around;          // 0..1 round the trunk
	float ring;            // leaf-scar ring coordinate
	float along;           // metres from the foot
	float share;           // height share of the trunk
	float seed;
	float ringRelief;      // share of the lip drawn here (the nearest mesh models it already)
	vec3 fade;             // x: fissures, y: fibres, z: the scar crease; 1 = full detail
};

struct FloraBarkLayers {
	float height;
	float crease;
	float lip;
	float crack;
};

float floraScarProfile(float f) {
	return smoothstep(0.0, 0.14, f) * pow(1.0 - f, 1.2) - 0.4;
}

FloraBarkLayers floraBarkLayers(FloraBarkInput bark, float around, float ring, float along) {
	FloraBarkLayers layers;
	float index = floor(ring);
	float f = ring - index;
	// Every scar its own depth, and broken where the bark has split.
	float salt = 7.3 + bark.seed * 17.0;
	float strength = mix(0.45 + 0.8 * floraHash(vec2(index, salt)), 0.45 + 0.8 * floraHash(vec2(index + 1.0, salt)), smoothstep(0.75, 1.0, f));
	float nearest = f < 0.5 ? index : index + 1.0;
	float whole = smoothstep(0.22, 0.5, floraWrappedNoise(vec2(around * 11.0, nearest * 3.7 + bark.seed * 5.0), 11.0));
	float scar = min(f, 1.0 - f) / 0.03;
	layers.crease = exp(-scar * scar) * (0.35 + 0.65 * whole);
	layers.lip = smoothstep(0.0, 0.14, f) * (1.0 - smoothstep(0.14, 0.6, f));

	float cracks = floraWrappedNoise(vec2(around * BARK_CRACK_CELLS, along * 1.1 + bark.seed * 9.0), BARK_CRACK_CELLS);
	cracks = 0.65 * cracks + 0.35 * floraWrappedNoise(vec2(around * BARK_CRACK_CELLS * 2.0, along * 2.6 + bark.seed * 3.0), BARK_CRACK_CELLS * 2.0);
	float split = smoothstep(0.35, 0.7, floraWrappedNoise(vec2(around * 7.0, along * 0.45 + bark.seed * 2.0), 7.0));
	layers.crack = floraRidge(cracks, 0.07) * split * bark.fade.x;
	float fibres = floraWrappedNoise(vec2(around * BARK_FIBRE_CELLS, along * 7.0), BARK_FIBRE_CELLS) - 0.5;

	layers.height = BARK_RING_LIP * bark.ringRelief * floraScarProfile(f) * strength
		- BARK_CREASE * layers.crease * bark.fade.z
		- BARK_CRACK * layers.crack
		+ BARK_FIBRE * fibres * bark.fade.y;
	return layers;
}

// Bark at a point; returns the albedo, roughness and cavity, and bends `normal`.
void floraBark(FloraBarkInput bark, vec3 position, inout vec3 normal, out vec3 albedo, out float roughness, out float cavity) {
	FloraBarkLayers centre = floraBarkLayers(bark, bark.around, bark.ring, bark.along);
	const float STEP_AROUND = 0.0008;
	const float STEP_RING = 0.006;
	// A ring step moves along the trunk by about a ring spacing times the step.
	float spacing = mix(0.27, 0.1, pow(bark.share, 1.4));
	float heightAround = floraBarkLayers(bark, bark.around + STEP_AROUND, bark.ring, bark.along).height;
	float heightRing = floraBarkLayers(bark, bark.around, bark.ring + STEP_RING, bark.along + STEP_RING * spacing).height;
	vec2 gradient = vec2(heightAround - centre.height, heightRing - centre.height) / vec2(STEP_AROUND, STEP_RING);
	vec2 uvDx = vec2(dFdx(bark.around), dFdx(bark.ring));
	vec2 uvDy = vec2(dFdy(bark.around), dFdy(bark.ring));
	// The seam: `around` jumps by one between the first and the last side.
	uvDx.x -= round(uvDx.x);
	uvDy.x -= round(uvDy.x);
	vec3 geometric = normal;
	normal = floraBumpNormal(position, normal, gradient, uvDx, uvDy);

	// Colour: weathered grey-beige, long darker streaks, the cracks and the creases dark.
	float patches = floraWrappedNoise(vec2(bark.around * 5.0, bark.along * 0.35 + bark.seed * 7.0), 5.0);
	float streaks = floraWrappedNoise(vec2(bark.around * 19.0, bark.along * 0.6 + bark.seed * 3.0), 19.0);
	vec3 grey = mix(vec3(0.36, 0.33, 0.28), vec3(0.50, 0.47, 0.41), patches);
	grey *= 0.84 + 0.22 * streaks;
	// Sun-bleached where the trunk faces up and out, damp and greyer underneath.
	grey *= mix(0.88, 1.1, smoothstep(-0.4, 0.6, geometric.y));
	// Lichen: pale grey-green rosettes and a few dark spots, more on the shaded underside.
	float lichenSide = smoothstep(0.3, -0.5, geometric.y) * 0.6 + 0.4;
	float pale = smoothstep(0.66, 0.78, floraWrappedNoise(vec2(bark.around * 14.0, bark.along * 3.1 + bark.seed * 11.0), 14.0)) * lichenSide;
	float dark = smoothstep(0.74, 0.82, floraWrappedNoise(vec2(bark.around * 23.0, bark.along * 5.3 + 3.0), 23.0));
	grey = mix(grey, vec3(0.52, 0.54, 0.46), 0.55 * pale * bark.fade.x);
	grey = mix(grey, vec3(0.17, 0.18, 0.15), 0.45 * dark * bark.fade.x);
	// Damp, sand-stained foot; fresher, browner bark with closer scars under the crown.
	grey = mix(grey, vec3(0.27, 0.23, 0.18), 1.0 - smoothstep(0.0, 0.06, bark.share));
	grey = mix(grey, vec3(0.34, 0.28, 0.21), smoothstep(0.8, 0.97, bark.share));

	albedo = grey * mix(1.0, 1.12, centre.lip * bark.ringRelief);
	// A far crease narrower than a pixel still darkens its ring a little.
	albedo = mix(albedo, vec3(0.13, 0.11, 0.09), centre.crease * mix(0.3, 0.75, bark.fade.z));
	albedo = mix(albedo, vec3(0.16, 0.14, 0.12), 0.6 * centre.crack);
	roughness = 0.82 + 0.12 * centre.crack - 0.08 * centre.lip;
	cavity = 1.0 - 0.55 * centre.crease * bark.fade.z - 0.45 * centre.crack;
}

#endif
