// Terrain fragment shader: layered procedural sand (see sand_material.glsl), heightfield
// sun shadows, underwater light transport and aerial perspective. Outputs HDR linear radiance.
#version 450

#include "terrain_common.glsl"
#include "terrain_shadow.glsl"
#include "path_trace.glsl"
#include "sun_shadow.glsl"
#include "terrain_lighting.glsl"
#include "sand_material.glsl"
#include "pbr.glsl"
#include "underwater.glsl"
#include "sand_shading.glsl"
#include "sand_clump.glsl"
#include "sand_particles.glsl"
#include "gi_debug.glsl"
#include "scene_ambient.glsl"
#include "sand_relief_surface.glsl"
#include "scatter.glsl"
#include "litter_ground.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

vec3 debugView(int mode, SandField field, float sediment, vec3 normal) {
	if (mode == 1) {
		return vec3(field.moisture);
	}
	if (mode == 2) {
		return vec3(clamp(field.waterDepth * 4.0, 0.0, 1.0));
	}
	if (mode == 3) {
		return vec3(field.disturbance, clamp(sediment * 50.0, 0.0, 1.0), 0.0);
	}

	return normal * 0.5 + 0.5;
}

void main() {
	vec3 worldPos = inWorldPos;
	vec3 viewVector = G.camPos.xyz - worldPos;
	float viewDistance = length(viewVector);
	vec3 viewDir = viewVector / max(viewDistance, 1e-4);
	float footprint = length(fwidth(worldPos));
	// Grazing views stretch pixels along depth: individually modelled grains use the geometric mean.
	float footprintX = length(dFdx(worldPos));
	float footprintY = length(dFdy(worldPos));
	float fineFootprint = sqrt(min(footprintX, footprintY) * max(footprintX, footprintY));

	vec2 uv = worldToUv(worldPos.xz);
	float sediment = simSediment(uv);

	SandField field = sampleSandField(worldPos.xz);
	// ---- Fine sand relief: its normals, edited-surface relief and moisture ----
	SandDetailSurface detail = sampleSandDetailSurface(worldPos.xz, field.baseSlope, footprint);
	applySandDetailToField(field, detail);
	// ---- /Fine sand relief ----
	SandSurface surface = buildSandSurface(field, worldPos.xz, footprint, fineFootprint,
		mat2(dFdx(worldPos.xz),dFdy(worldPos.xz)), simFoam(uv).x);
	surface.occlusion *= detail.occlusion;
	litterPatches(surface, worldPos.xz, viewDistance);
	vec3 normal = surface.normal;

	int debugMode = int(G.misc.x + 0.5);
	outAmbient = vec4(0.0);
	if (debugMode >= 1 && debugMode <= 4) {
		outColor = vec4(debugView(debugMode, field, sediment, normal), 1.0);
		return;
	}

	vec3 sunDir = normalize(G.sunDir.xyz);
	vec3 heightNormal = normalize(heightfieldNormal(worldPos.xz));
	float shadow = sandSurfaceSunShadow(worldPos) * rippleShadow(field,worldPos.xz,footprint,sunDir);
	shadow *= ptRockVisibility(worldPos, sunDir);
	shadow *= sunShadowPlants(worldPos, heightNormal); // palms, shrubs and grass
	vec2 contact = beachContact(worldPos,field,footprint);
	shadow *= contact.x;
	surface.occlusion *= contact.y;
	vec2 litterShade = litterContact(worldPos, sunDir);
	shadow *= litterShade.x;
	surface.occlusion *= litterShade.y;
	shadow *= sandParticleSunVisibility(worldPos, sunDir); // loose and held sand (clump grains are particles)

	// Water column above the sand: attenuates and focuses the light.
	float columnDepth = field.waterDepth;
	bool submerged = columnDepth > MIN_WATER_DEPTH;
	vec3 sunVisibility = vec3(1.0);
	vec3 ambientVisibility = vec3(1.0);
	if (submerged) {
		sunVisibility = sunlightThroughWater(columnDepth, sunDir.y, sediment) * texture(uCaustics, uv).r;
		ambientVisibility = beerLambert(waterExtinction(sediment), columnDepth);
	}

	SandLighting lighting;
	lighting.worldPos = worldPos;
	lighting.viewDir = viewDir;
	lighting.viewDistance = viewDistance;
	lighting.heightNormal = heightNormal;
	lighting.shadow = shadow;
	lighting.sunVisibility = sunVisibility;
	lighting.ambientVisibility = ambientVisibility;
	lighting.columnDepth = columnDepth;
	lighting.submerged = submerged;

	SandShading shading = shadeSand(surface, lighting);
	vec3 color = shading.color;
	vec3 ambient = shading.ambient;
	if (debugMode >= GI_DEBUG_FIRST && debugMode <= GI_DEBUG_LAST) {
		color = giDebugColor(debugMode, ambient, shading.skyVisibility, terrainBounce(worldPos, surface.albedo) * ambientVisibility);
	}

	vec3 transmittance = vec3(1.0);
	if (cameraIsUnderwater()) {
		color = applyUnderwaterFog(color, viewDistance, atmoShIrradiance(vec3(0.0, 1.0, 0.0)));
		transmittance = beerLambert(WATER_ABSORPTION + vec3(0.02), viewDistance);
	} else {
		vec3 inscatter;
		atmoAerial(gl_FragCoord.xy * G.screen.zw, viewDistance, inscatter, transmittance);
		color = color * transmittance + inscatter;
	}

	// Reserved alpha guides TAA only on visible, non-mirror sand.
	float grainMask = (1.0-surface.filmWeight)*(1.0-smoothstep(0.005,0.015,fineFootprint));
	outColor = vec4(color,1.0-grainMask);
	outAmbient = sceneAmbientOutput(ambient * transmittance, surface.albedo);
}
