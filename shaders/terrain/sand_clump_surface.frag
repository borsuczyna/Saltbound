// Clump sand surface, fragment stage: ray-marches the iso-surface (SAND_CLUMP_FIELD_ISO solid
// fraction) of a clump's density grid, so the clump's grains merge into one smooth, lumpy body of
// sand: the held ball, and the same sand while it falls, squashes and spreads after the release.
// Shaded exactly like the particle impostors of the same grains: the loose sand material
// (sand_loose_material.glsl) at the material anchor splatted into the grid (where that sand was
// cut from), lit by shadeSand() with the terrain's inputs: heightfield and rock sun visibility,
// the particles' sun-space opacity map (which holds these grains too, so it is also the self
// shadow), density-based occlusion, the ground bounce, GI and aerial perspective. Writes depth.
// Push constants: none.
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
#include "sand_loose_material.glsl"
#include "sand_clump_lighting.glsl"
#include "sand_clump.glsl"
#include "sand_particles.glsl"
#include "scene_ambient.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 1) flat in int inSlot;
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

const int MAX_STEPS = 128;
const float MIN_STEP = 0.4;               // voxels
const float MAX_STEP = 3.0;               // voxels
const float EMPTY_STEP_SCALE = 2.5;       // voxels per unit of (iso - density) / iso
const int REFINE_STEPS = 6;
const float OCCLUSION_DENSITY = 1.2;      // per unit of solid fraction
const float SURFACE_OFFSET = 0.012;       // m, keeps shadow lookups off the surface

// Ray / grid box intersection in voxel coordinates; returns (enter, leave).
vec2 intersectGrid(vec3 origin, vec3 direction) {
	vec3 inverse = 1.0 / direction;
	vec3 first = (vec3(0.0) - origin) * inverse;
	vec3 second = (vec3(float(SAND_CLUMP_FIELD_SIZE)) - origin) * inverse;
	vec3 near = min(first, second);
	vec3 far = max(first, second);

	return vec2(max(max(near.x, near.y), near.z), min(min(far.x, far.y), far.z));
}

vec3 densityGradient(int slot, vec3 coordinate) {
	const float OFFSET = 0.75;
	return vec3(
		sandClumpDensityAtCoordinate(slot, coordinate + vec3(OFFSET, 0.0, 0.0)) - sandClumpDensityAtCoordinate(slot, coordinate - vec3(OFFSET, 0.0, 0.0)),
		sandClumpDensityAtCoordinate(slot, coordinate + vec3(0.0, OFFSET, 0.0)) - sandClumpDensityAtCoordinate(slot, coordinate - vec3(0.0, OFFSET, 0.0)),
		sandClumpDensityAtCoordinate(slot, coordinate + vec3(0.0, 0.0, OFFSET)) - sandClumpDensityAtCoordinate(slot, coordinate - vec3(0.0, 0.0, OFFSET)));
}

// Sky light reaching a surface point past the sand right in front of it.
float fieldOcclusion(int slot, vec3 coordinate, vec3 normal) {
	float crowding = sandClumpDensityAtCoordinate(slot, coordinate + normal * 1.5) + sandClumpDensityAtCoordinate(slot, coordinate + normal * 3.0);

	return clamp(exp(-OCCLUSION_DENSITY * crowding), 0.6, 1.0);
}

// Distance (voxels) along the ray to the merged surface, or -1.
float marchSurface(int slot, vec3 origin, vec3 direction, vec2 span) {
	float travel = max(span.x, 0.0);
	float previous = travel;
	bool hit = false;
	for (int stepIndex = 0; stepIndex < MAX_STEPS && travel < span.y; stepIndex++) {
		float density = sandClumpDensityAtCoordinate(slot, origin + direction * travel);
		if (density >= SAND_CLUMP_FIELD_ISO) {
			hit = true;
			break;
		}
		previous = travel;
		float emptiness = (SAND_CLUMP_FIELD_ISO - density) / SAND_CLUMP_FIELD_ISO;
		travel += clamp(emptiness * EMPTY_STEP_SCALE, MIN_STEP, MAX_STEP);
	}
	if (!hit) {
		return -1.0;
	}

	for (int refine = 0; refine < REFINE_STEPS; refine++) {
		float middle = 0.5 * (previous + travel);
		if (sandClumpDensityAtCoordinate(slot, origin + direction * middle) >= SAND_CLUMP_FIELD_ISO) {
			travel = middle;
		} else {
			previous = middle;
		}
	}

	return travel;
}

void main() {
	int slot = inSlot;
	SandClump clump = sandClumps.clump[slot];
	float voxelSize = clump.grid.w;

	vec3 cameraCoordinate = sandClumpGridCoordinate(clump, G.camPos.xyz);
	vec3 rayDirection = normalize(inWorldPos - G.camPos.xyz);
	vec2 span = intersectGrid(cameraCoordinate, rayDirection);
	float fragmentDistance = length(inWorldPos - G.camPos.xyz) / voxelSize;
	// Both box faces are rasterised; only the nearer one marches (or the far one from inside).
	if (span.x > 0.0 && fragmentDistance > span.x + 0.01) {
		discard;
	}

	float travel = marchSurface(slot, cameraCoordinate, rayDirection, span);
	if (travel < 0.0) {
		discard;
	}

	vec3 coordinate = cameraCoordinate + rayDirection * travel;
	vec3 worldPos = clump.grid.xyz + coordinate * voxelSize;
	vec3 faceNormal = -normalize(densityGradient(slot, coordinate) + vec3(0.0, 1e-6, 0.0));

	vec3 viewVector = G.camPos.xyz - worldPos;
	float viewDistance = length(viewVector);
	vec3 viewDir = viewVector / max(viewDistance, 1e-4);
	float pixelFootprint = viewDistance * 2.0 / (G.screen.y * abs(G.proj[1][1]));

	// The sand that is actually here: its anchor moves and deforms with the grains.
	vec2 materialXZ = sandClumpAnchorAtCoordinate(clump, slot, coordinate);
	float moisture = clump.material.x;
	SandSurface surface = buildLooseSandSurface(materialXZ, moisture, pixelFootprint);
	finishLooseSandSurface(surface, looseSandNormal(faceNormal, surface), moisture);

	vec3 sunDir = normalize(G.sunDir.xyz);
	vec3 shadowOrigin = worldPos + faceNormal * SURFACE_OFFSET;
	float sunVisibility = terrainSunShadow(shadowOrigin, faceNormal) * ptRockVisibility(shadowOrigin, sunDir);
	sunVisibility *= sandParticleSunVisibility(worldPos, sunDir);
	sunVisibility *= sunShadowPlants(shadowOrigin, faceNormal);

	SandLighting lighting;
	lighting.worldPos = worldPos;
	lighting.viewDir = viewDir;
	lighting.viewDistance = viewDistance;
	lighting.shadow = sunVisibility;
	lighting.heightNormal = faceNormal;
	surface.occlusion *= fieldOcclusion(slot, coordinate, faceNormal);
	lighting.sunVisibility = vec3(1.0);
	lighting.ambientVisibility = vec3(1.0);
	lighting.columnDepth = 0.0;
	lighting.submerged = false;

	SandShading shading = shadeSand(surface, lighting);
	vec3 bounce = sandClumpGroundBounce(lighting.worldPos, surface.normal, surface.albedo, surface.occlusion);
	vec3 ambient = shading.ambient + bounce;
	vec3 color = shading.color + bounce;

	vec3 transmittance = vec3(1.0);
	if (cameraIsUnderwater()) {
		color = applyUnderwaterFog(color, viewDistance, atmoShIrradiance(vec3(0.0, 1.0, 0.0)));
		transmittance = beerLambert(WATER_ABSORPTION + vec3(0.02), viewDistance);
	} else {
		vec3 inscatter;
		atmoAerial(gl_FragCoord.xy * G.screen.zw, viewDistance, inscatter, transmittance);
		color = color * transmittance + inscatter;
	}

	vec4 clipPos = G.viewProj * vec4(worldPos, 1.0);
	gl_FragDepth = clipPos.z / clipPos.w;
	outColor = vec4(color, 1.0);
	outAmbient = sceneAmbientOutput(ambient * transmittance, surface.albedo);
}
