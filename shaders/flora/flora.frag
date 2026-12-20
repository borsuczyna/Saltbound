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
	if (!floraDitherKeeps(vInfo.y, gl_FragCoord.xy)) {
		discard;
	}

	vec3 position = vWorldPos;
	vec3 toEye = G.camPos.xyz - position;
	float viewDistance = length(toEye);
	vec3 viewDir = toEye / max(viewDistance, 1.0e-4);
	vec3 normal = normalize(vNormal);
	bool underside = dot(normal, viewDir) < 0.0;
	if (underside) {
		normal = -normal;
	}

	FloraSurface surface = floraMaterial(material, vSurface.x, vSurface.y, vTint, vSeed, underside);
	if (material == FLORA_GRASS) {
		// A grass blade is rolled: the normal turns away towards its edges.
		float edge = clamp(vSurface.y * 2.0 - 1.0, -1.0, 1.0) * 0.6;
		vec3 across = normalize(cross(normal, vec3(0.0, 1.0, 0.0)) + vec3(1.0e-4, 0.0, 0.0));
		normal = normalize(normal * sqrt(1.0 - edge * edge) + across * edge);
	}

	bool trunk = material == FLORA_BARK || material == FLORA_FIBRE;
	FloraLight light = floraLight(surface, position, normal, viewDir, vCrown, trunk, vSurface.z, vSurface.w);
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

	outColor = vec4(color, 1.0);
	outAmbient = sceneAmbientOutput(light.indirect * transmittance, surface.albedo);
}
