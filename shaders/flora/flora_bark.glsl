// Coconut palm bark: the photographed scan of a weathered coconut trunk (flora_bark_textures.glsl)
// wrapped round the stem, its leaf-scar rings laid onto the modelled ones (the ring coordinate
// comes tilted and wavy from src/world/flora/trunk.rs). On top, where the scan alone cannot know:
// the lip over every scar where the mesh does not model it (aligned with the scan's rings), the
// damp, sand-stained foot with green algae in the hollows of the shaded side, fresher and browner
// bark under the crown, bleaching on the side the sun beats on, and a tint of its own per tree.
#ifndef FLORA_BARK_GLSL
#define FLORA_BARK_GLSL

#include "flora_noise.glsl"
#include "flora_bump.glsl"
#include "flora_bark_textures.glsl"

const float BARK_RING_LIP = 0.006;     // metres, the shaded lip over every scar (the scan has its own)
const float BARK_NORMAL_STRENGTH = 1.0;
const float BARK_FOOT_DAMP = 0.6;      // metres of damp bark above the sand
const float BARK_ALGAE_HEIGHT = 1.1;   // metres up which algae grow on the shaded side

struct FloraBarkInput {
	float around;          // 0..1 round the trunk
	float ring;            // leaf-scar ring coordinate
	float along;           // metres from the foot
	float share;           // height share of the trunk
	float seed;
	float ringRelief;      // share of the lip drawn here (the nearest mesh models it already)
	float ringFade;        // 1 while a ring spans several pixels, 0 when it is narrower than one
};

float floraScarProfile(float f) {
	return smoothstep(0.0, 0.14, f) * pow(1.0 - f, 1.2) - 0.4;
}

// Shaded lip over the scars, metres; every scar its own depth (as trunk.rs scar_relief).
float floraBarkLip(float ring, float seed) {
	float index = floor(ring);
	float f = ring - index;
	float salt = 7.3 + seed * 17.0;
	float strength = mix(0.45 + 0.8 * floraHash(vec2(index, salt)), 0.45 + 0.8 * floraHash(vec2(index + 1.0, salt)), smoothstep(0.75, 1.0, f));
	return BARK_RING_LIP * floraScarProfile(f) * strength;
}

// Bark at a point; returns the albedo, roughness and cavity, and bends `normal`.
void floraBark(FloraBarkInput bark, vec3 position, inout vec3 normal, out vec3 albedo, out float roughness, out float cavity) {
	vec2 uvDx = vec2(dFdx(bark.around), dFdx(bark.ring));
	vec2 uvDy = vec2(dFdy(bark.around), dFdy(bark.ring));
	// The seam: `around` jumps by one between the first and the last side.
	uvDx.x -= round(uvDx.x);
	uvDy.x -= round(uvDy.x);
	vec3 geometric = normal;

	// The lip the mesh leaves out, as a bump along the ring coordinate only.
	const float STEP_RING = 0.006;
	float lipWeight = bark.ringRelief * bark.ringFade;
	if (lipWeight > 0.0) {
		float lip = floraBarkLip(bark.ring, bark.seed);
		float lipAbove = floraBarkLip(bark.ring + STEP_RING, bark.seed);
		vec2 gradient = vec2(0.0, (lipAbove - lip) / STEP_RING * lipWeight);
		normal = floraBumpNormal(position, normal, gradient, uvDx, uvDy);
	}

	FloraBarkCoordinate coordinate = floraBarkCoordinate(bark.around, bark.ring, uvDx, uvDy, bark.seed);
	FloraBarkTexel texel = floraBarkFetch(coordinate);
	normal = floraBarkApplyNormal(position, normal, uvDx, uvDy, texel.normal, BARK_NORMAL_STRENGTH);

	// Every tree weathered its own way: a little lighter or darker, greyer or warmer.
	float shade = floraHash(vec2(bark.seed * 13.1, 2.7));
	float warmth = floraHash(vec2(bark.seed * 5.3, 8.1)) - 0.5;
	vec3 colour = texel.albedo * (0.88 + 0.24 * shade) * vec3(1.0 + 0.08 * warmth, 1.0, 1.0 - 0.1 * warmth);
	// Large weathering patches the scan's tile cannot show.
	float patches = floraWrappedNoise(vec2(bark.around * 4.0, bark.along * 0.4 + bark.seed * 7.0), 4.0);
	colour *= 0.9 + 0.2 * patches;
	// Bleached where the trunk faces up and out to the sun and rain, greyer underneath.
	colour *= mix(0.9, 1.08, smoothstep(-0.4, 0.6, geometric.y));

	// The damp foot, darker and stained by the sand; algae in its hollows on the shaded side.
	float foot = 1.0 - smoothstep(0.0, BARK_FOOT_DAMP, bark.along);
	float hollow = 1.0 - smoothstep(0.35, 0.6, texel.height);
	colour = mix(colour, colour * vec3(0.62, 0.58, 0.52), foot);
	colour = mix(colour, vec3(0.36, 0.3, 0.22), 0.35 * foot * foot * (0.4 + 0.6 * hollow));
	float shaded = smoothstep(0.35, -0.45, geometric.y) * 0.5 + 0.5 * smoothstep(0.2, -0.6, dot(geometric.xz, normalize(G.sunDir.xz + vec2(1.0e-4))));
	float algaeNoise = floraWrappedNoise(vec2(bark.around * 9.0, bark.along * 2.3 + bark.seed * 11.0), 9.0);
	float algae = (1.0 - smoothstep(0.1, BARK_ALGAE_HEIGHT, bark.along)) * shaded * smoothstep(0.35, 0.75, algaeNoise) * (0.35 + 0.65 * hollow);
	colour = mix(colour, vec3(0.085, 0.11, 0.06), 0.6 * algae);

	// Fresher, browner bark with closer scars under the crown, towards the colour of the leaf bases.
	colour *= mix(vec3(1.0), vec3(0.82, 0.7, 0.56), smoothstep(0.78, 0.97, bark.share));

	albedo = colour;
	roughness = clamp(texel.roughness - 0.08 * foot, 0.55, 1.0);
	cavity = mix(1.0, texel.occlusion, 0.85);
}

#endif
