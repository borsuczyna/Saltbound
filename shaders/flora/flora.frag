#version 450
// Vegetation, view pass (flora.vert, flora_grass.vert): two-sided surfaces, dithered level of
// detail crossfade, lit by flora_lighting.glsl, with aerial perspective. Writes the opaque
// pass's colour (alpha 1, a solid surface for the temporal resolve) and its indirect light for
// screen-space ambient occlusion.

#include "flora_varyings.glsl"
#include "flora_lighting.glsl"
#include "scene_ambient.glsl"
#include "underwater.glsl"

layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

void main() {
	uint material = vInfo.x;
	// Decided first, applied last: the bark and leaf patterns take screen derivatives.
	bool kept = floraDitherKeeps(vInfo.y, gl_FragCoord.xy);

	vec3 position = vWorldPos;
	vec3 toEye = G.camPos.xyz - position;
	float viewDistance = length(toEye);
	vec3 viewDir = toEye / max(viewDistance, 1.0e-4);
	vec3 normal = normalize(vNormal);
	bool underside = dot(normal, viewDir) < 0.0;
	if (underside) {
		normal = -normal;
	}

	if (material == FLORA_GRASS) {
		// A grass blade is rolled: the normal turns away towards its edges.
		float edge = clamp(vSurface.y * 2.0 - 1.0, -1.0, 1.0) * 0.6;
		vec3 across = normalize(cross(normal, vec3(0.0, 1.0, 0.0)) + vec3(1.0e-4, 0.0, 0.0));
		normal = normalize(normal * sqrt(1.0 - edge * edge) + across * edge);
	}

	FloraMaterialInput surfaceInput;
	surfaceInput.material = material;
	surfaceInput.param = vSurface.x;
	surfaceInput.across = vSurface.y;
	surfaceInput.extra = vExtra;
	surfaceInput.tint = vTint;
	surfaceInput.seed = vSeed;
	surfaceInput.underside = underside;
	surfaceInput.position = position;
	surfaceInput.normal = normal;
	surfaceInput.level = floraEntryLevel(vInfo.y);
	surfaceInput.trunkLength = vTrunkLength;
	FloraSurface surface = floraMaterial(surfaceInput);
	if (surface.leaf) {
		// Many leaflets under one pixel face many ways: their sheen spreads (specular anti-aliasing).
		float footprint = length(fwidth(position));
		surface.roughness = mix(surface.roughness, max(surface.roughness, 0.72), smoothstep(0.008, 0.05, footprint));
	}

	bool trunk = material == FLORA_BARK || material == FLORA_FIBRE || material == FLORA_ROOT;
	FloraLight light = floraLight(surface, position, viewDir, vCrown, trunk, vSurface.z, vSurface.w);
	vec3 color = light.radiance;

	vec3 transmittance = vec3(1.0);
	if (cameraIsUnderwater()) {
		color = applyUnderwaterFog(color, viewDistance, atmoShIrradiance(vec3(0.0, 1.0, 0.0)));
		transmittance = beerLambert(WATER_ABSORPTION + vec3(0.02), viewDistance);
	} else {
		vec3 inscatter;
		atmoAerial(gl_FragCoord.xy * G.screen.zw, viewDistance, inscatter, transmittance);
		color = color * transmittance + inscatter;
	}

	if (!kept) {
		discard;
	}

	outColor = vec4(color, 1.0);
	outAmbient = sceneAmbientOutput(light.indirect * transmittance, surface.albedo);
}
