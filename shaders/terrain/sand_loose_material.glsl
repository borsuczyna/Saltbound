// Loose sand: beach sand that left the ground (held and landing clumps, flying, sliding and
// resting particles). Shared by the clump surface (sand_clump_surface.frag) and the particle
// impostors (sand_particle.frag), so the merged mass and the single grains breaking away from it
// are exactly the same sand: the beach material at the anchor (world XZ the sand came from),
// freshly loosened, without ripples or water film, with grain relief on the shading normal.
// Include after sand_material.glsl.
#ifndef SAND_LOOSE_MATERIAL_GLSL
#define SAND_LOOSE_MATERIAL_GLSL

// Fresh, loosened sand: slightly lighter and rougher than the undisturbed beach.
const float LOOSE_SAND_DISTURBANCE = 0.3;
// Grain relief of the sand material added to the shading normal.
const float LOOSE_SAND_GRAIN_RELIEF = 0.8;

SandSurface buildLooseSandSurface(vec2 materialXZ, float moisture, float pixelFootprint) {
	SandField field = sampleSandField(materialXZ);
	field.moisture = moisture;
	field.disturbance = LOOSE_SAND_DISTURBANCE;
	field.loose = 1.0;
	field.baseSlope = vec2(0.0);
	field.rippleAmplitude = 0.0;
	field.waterDepth = 1.0; // disables the water film and sheen of the ground model

	return buildSandSurface(field, materialXZ, pixelFootprint, pixelFootprint);
}

// The base normal (grain sphere or merged surface) with the material's grain relief.
vec3 looseSandNormal(vec3 baseNormal, SandSurface surface) {
	vec3 grain = vec3(surface.normal.x, 0.0, surface.normal.z) * LOOSE_SAND_GRAIN_RELIEF;

	return normalize(baseNormal + grain - baseNormal * dot(grain, baseNormal));
}

// Final normal and wetness of loose sand (damp sand darkens, no standing water film).
void finishLooseSandSurface(inout SandSurface surface, vec3 normal, float moisture) {
	float damp = smoothstep(0.08, 0.5, moisture);
	float saturated = smoothstep(0.6, 0.95, moisture);
	surface.normal = normal;
	surface.specularNormal = normal;
	surface.filmWeight = 0.0;
	surface.wetness = max(damp * 0.25, saturated * 0.48);
}

#endif
