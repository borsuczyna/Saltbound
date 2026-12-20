// Sand particle impostor shading: ray-capsule silhouette with a soft dithered rim (resolved by
// TAA), depth of the sphere surface, and the terrain sand material (buildSandSurface +
// shadeSand) so loose sand is exactly the same sand as the beach. The shading normal leans on
// the surface the particle lies on (or on the vertical for flying sand), so a dense mass reads
// as one continuous sand surface with grain-scale relief rather than as separate balls.
// Lighting terms that do not vary across a particle come from sand_particle_light.comp.
// Push constants: none.
#version 450

#include "terrain_common.glsl"
#include "path_trace.glsl"
#include "terrain_lighting.glsl"
#include "sand_material.glsl"
#include "pbr.glsl"
#include "underwater.glsl"
#include "sand_shading.glsl"
#include "scene_ambient.glsl"

layout(depth_greater) out float gl_FragDepth;

layout(location = 0) in vec2 inLocal;
layout(location = 1) flat in vec4 inCentre;
layout(location = 2) flat in vec4 inAxis;
layout(location = 3) flat in vec4 inSide;
layout(location = 4) flat in vec4 inNormal;
layout(location = 5) flat in vec4 inLight;
layout(location = 6) flat in vec2 inAnchor;
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

// How much the shading normal follows the supporting surface instead of the sphere.
const float SURFACE_NORMAL_WEIGHT = 0.85;
const float FLYING_UP_WEIGHT = 0.7;
// Grain relief of the sand material added to the impostor normal.
const float GRAIN_RELIEF = 0.8;
// Fresh, loosened sand: slightly lighter and rougher than the undisturbed beach.
const float LOOSE_DISTURBANCE = 0.3;

// Interleaved gradient noise, decorrelated between frames for TAA.
float ditherNoise() {
	vec2 position = gl_FragCoord.xy + 5.588238 * mod(G.sea.w, 64.0);

	return fract(52.9829189 * fract(dot(position, vec2(0.06711056, 0.00583715))));
}

void main() {
	vec3 centre = inCentre.xyz;
	float radius = inCentre.w;
	vec3 axis = inAxis.xyz;
	float halfStretch = inAxis.w;
	vec3 side = inSide.xyz;
	float coverage = inSide.w;

	// Capsule: a sphere swept along the motion axis.
	float along = max(abs(inLocal.x) - halfStretch / radius, 0.0) * sign(inLocal.x);
	float radialSquared = along * along + inLocal.y * inLocal.y;
	if (radialSquared >= 1.0) {
		discard;
	}

	// Soft rim and sub-pixel coverage through stochastic transparency.
	float radial = sqrt(radialSquared);
	float opacity = coverage * (1.0 - smoothstep(0.85, 1.0, radial));
	if (opacity < ditherNoise()) {
		discard;
	}

	vec3 forward = normalize(centre - G.camPos.xyz);
	float bulge = sqrt(1.0 - radialSquared);
	vec3 sphereNormal = normalize(axis * along + side * inLocal.y - forward * bulge);
	vec3 lineCentre = centre + axis * clamp(inLocal.x * radius, -halfStretch, halfStretch);
	vec3 worldPos = lineCentre + sphereNormal * radius;

	vec4 clipPos = G.viewProj * vec4(worldPos, 1.0);
	gl_FragDepth = clipPos.z / clipPos.w;

	vec3 viewVector = G.camPos.xyz - worldPos;
	float viewDistance = length(viewVector);
	vec3 viewDir = viewVector / max(viewDistance, 1e-4);
	float pixelFootprint = viewDistance * 2.0 / (G.screen.y * abs(G.proj[1][1]));

	// Material anchored where the sand came from; the speckle moves with the particle.
	vec2 materialXZ = inAnchor + (worldPos.xz - centre.xz);
	float moisture = inLight.z;
	SandField field = sampleSandField(materialXZ);
	field.moisture = moisture;
	field.disturbance = LOOSE_DISTURBANCE;
	field.loose = 1.0;
	field.baseSlope = vec2(0.0);
	field.rippleAmplitude = 0.0;
	field.waterDepth = 1.0; // disables the water film and sheen of the ground model
	SandSurface surface = buildSandSurface(field, materialXZ, pixelFootprint, pixelFootprint);

	vec3 baseNormal = inNormal.w > 0.5
		? normalize(mix(sphereNormal, inNormal.xyz, SURFACE_NORMAL_WEIGHT))
		: normalize(mix(sphereNormal, vec3(0.0, 1.0, 0.0), FLYING_UP_WEIGHT));
	vec3 grain = vec3(surface.normal.x, 0.0, surface.normal.z) * GRAIN_RELIEF;
	vec3 normal = normalize(baseNormal + grain - baseNormal * dot(grain, baseNormal));

	float damp = smoothstep(0.08, 0.5, moisture);
	float saturated = smoothstep(0.6, 0.95, moisture);
	surface.normal = normal;
	surface.specularNormal = normal;
	surface.filmWeight = 0.0;
	surface.wetness = max(damp * 0.25, saturated * 0.48);

	SandLighting lighting;
	lighting.worldPos = worldPos;
	lighting.viewDir = viewDir;
	lighting.viewDistance = viewDistance;
	lighting.heightNormal = inNormal.w > 0.5 ? inNormal.xyz : vec3(0.0, 1.0, 0.0);
	lighting.shadow = inLight.x;
	// Burial / self-shadowing of the sand mass (sand_particle_light.comp) darkens the indirect light.
	surface.occlusion *= inLight.y;
	lighting.sunVisibility = vec3(1.0);
	lighting.ambientVisibility = vec3(1.0);
	lighting.columnDepth = 0.0;
	lighting.submerged = false;

	SandShading shading = shadeSand(surface, lighting);
	vec3 color = shading.color;

	vec3 transmittance = vec3(1.0);
	if (cameraIsUnderwater()) {
		color = applyUnderwaterFog(color, viewDistance, atmoShIrradiance(vec3(0.0, 1.0, 0.0)));
		transmittance = beerLambert(WATER_ABSORPTION + vec3(0.02), viewDistance);
	} else {
		vec3 inscatter;
		atmoAerial(gl_FragCoord.xy * G.screen.zw, viewDistance, inscatter, transmittance);
		color = color * transmittance + inscatter;
	}

	outColor = vec4(color, 1.0);
	outAmbient = sceneAmbientOutput(shading.ambient * transmittance, surface.albedo);
}
