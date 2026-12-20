// Held sand surface, fragment stage: ray-marches the iso-surface (SAND_CLUMP_FIELD_ISO grains per
// voxel) of the cloud's density grid, so nearby grains merge into one smooth, lumpy body of sand.
// The surface is shaded with THE terrain sand material: buildSandSurface() (moisture of the cut,
// no ripples) evaluated in a dominant-axis projection that travels with the cloud, carried onto
// the iso-surface through its tangent frame, and lit by shadeSand() with the terrain's inputs:
// heightfield / rock sun visibility (sampled at the cloud centre), the field's own soft self
// shadow, density-based occlusion, cached indirect light and aerial perspective. Writes depth.
// Push constants: none.
#version 450

#include "terrain_common.glsl"
#include "terrain_shadow.glsl"
#include "path_trace.glsl"
#include "terrain_lighting.glsl"
#include "sand_material.glsl"
#include "pbr.glsl"
#include "underwater.glsl"
#include "sand_shading.glsl"
#include "sand_clump_lighting.glsl"
#include "sand_clump.glsl"
#include "sand_particles.glsl"
#include "scene_ambient.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

const int MAX_STEPS = 96;
const float MIN_STEP = 0.45;              // voxels
const float MAX_STEP = 3.0;               // voxels
const int REFINE_STEPS = 6;
const int FIELD_SHADOW_STEPS = 6;
const float FIELD_SHADOW_STEP = 1.5;            // voxels
const float FIELD_SHADOW_DENSITY = 0.07;        // extinction per grain-per-voxel and voxel
const float FIELD_OCCLUSION_DENSITY = 0.05;
const float CUT_FACE_EXTRA_MOISTURE = 0.04;

// Ray / grid box intersection in voxel coordinates; returns (enter, leave).
vec2 intersectGrid(vec3 origin, vec3 direction) {
	vec3 inverse = 1.0 / direction;
	vec3 first = (vec3(0.0) - origin) * inverse;
	vec3 second = (vec3(float(SAND_CLUMP_FIELD_SIZE)) - origin) * inverse;
	vec3 near = min(first, second);
	vec3 far = max(first, second);

	return vec2(max(max(near.x, near.y), near.z), min(min(far.x, far.y), far.z));
}

vec3 densityGradient(vec3 coordinate) {
	const float OFFSET = 0.75;
	return vec3(
		sandClumpDensityAtCoordinate(coordinate + vec3(OFFSET, 0.0, 0.0)) - sandClumpDensityAtCoordinate(coordinate - vec3(OFFSET, 0.0, 0.0)),
		sandClumpDensityAtCoordinate(coordinate + vec3(0.0, OFFSET, 0.0)) - sandClumpDensityAtCoordinate(coordinate - vec3(0.0, OFFSET, 0.0)),
		sandClumpDensityAtCoordinate(coordinate + vec3(0.0, 0.0, OFFSET)) - sandClumpDensityAtCoordinate(coordinate - vec3(0.0, 0.0, OFFSET)));
}

// Sun light reaching a surface point through the rest of the merged sand.
float fieldSelfShadow(vec3 coordinate, vec3 normal, vec3 sunDir) {
	float opticalDepth = 0.0;
	vec3 start = coordinate + normal * 1.0;
	for (int stepIndex = 1; stepIndex <= FIELD_SHADOW_STEPS; stepIndex++) {
		opticalDepth += sandClumpDensityAtCoordinate(start + sunDir * (FIELD_SHADOW_STEP * float(stepIndex))) * FIELD_SHADOW_STEP;
	}

	return exp(-FIELD_SHADOW_DENSITY * opticalDepth);
}

float fieldOcclusion(vec3 coordinate, vec3 normal) {
	float crowding = sandClumpDensityAtCoordinate(coordinate + normal * 1.5) + sandClumpDensityAtCoordinate(coordinate + normal * 3.0);

	return clamp(exp(-FIELD_OCCLUSION_DENSITY * 4.0 * crowding), 0.6, 1.0);
}

void main() {
	SandClump clump = sandClumps.clump[SAND_CLUMP_GRAIN_SLOT];
	float voxelSize = clump.grid.w;

	vec3 cameraCoordinate = sandClumpGridCoordinate(clump, G.camPos.xyz);
	vec3 rayDirection = normalize(inWorldPos - G.camPos.xyz);
	vec2 span = intersectGrid(cameraCoordinate, rayDirection);
	float fragmentDistance = length(inWorldPos - G.camPos.xyz) / voxelSize;
	// Both box faces are rasterised; only the nearer one marches (or the far one from inside).
	if (span.x > 0.0 && fragmentDistance > span.x + 0.01) {
		discard;
	}

	float travel = max(span.x, 0.0);
	float previous = travel;
	bool hit = false;
	for (int stepIndex = 0; stepIndex < MAX_STEPS && travel < span.y; stepIndex++) {
		float density = sandClumpDensityAtCoordinate(cameraCoordinate + rayDirection * travel);
		if (density >= SAND_CLUMP_FIELD_ISO) {
			hit = true;
			break;
		}
		previous = travel;
		travel += clamp((SAND_CLUMP_FIELD_ISO - density) * 1.5, MIN_STEP, MAX_STEP);
	}
	if (!hit) {
		discard;
	}
	for (int refine = 0; refine < REFINE_STEPS; refine++) {
		float middle = 0.5 * (previous + travel);
		if (sandClumpDensityAtCoordinate(cameraCoordinate + rayDirection * middle) >= SAND_CLUMP_FIELD_ISO) {
			travel = middle;
		} else {
			previous = middle;
		}
	}

	vec3 coordinate = cameraCoordinate + rayDirection * travel;
	vec3 worldPos = clump.grid.xyz + coordinate * voxelSize;
	vec3 faceNormal = -normalize(densityGradient(coordinate) + vec3(0.0, 1e-6, 0.0));

	// Material coordinates travel with the cloud: dominant-axis projection of the offset from
	// the cloud centre, placed at the cut so the sand fields of that spot are sampled.
	vec3 offset = worldPos - clump.position.xyz;
	vec3 magnitude = abs(faceNormal);
	vec2 projected = offset.xz;
	vec3 axisA = vec3(1.0, 0.0, 0.0);
	vec3 axisB = vec3(0.0, 0.0, 1.0);
	if (magnitude.x > magnitude.y && magnitude.x > magnitude.z) {
		projected = offset.zy;
		axisA = vec3(0.0, 0.0, 1.0);
		axisB = vec3(0.0, 1.0, 0.0);
	} else if (magnitude.z > magnitude.y) {
		projected = offset.xy;
		axisA = vec3(1.0, 0.0, 0.0);
		axisB = vec3(0.0, 1.0, 0.0);
	}
	vec2 materialXZ = clump.extra.xy + projected;

	vec3 viewVector = G.camPos.xyz - worldPos;
	float viewDistance = length(viewVector);
	vec3 viewDir = viewVector / max(viewDistance, 1e-4);
	float footprint = viewDistance * 2.0 / (abs(G.proj[1][1]) * G.screen.y);

	SandField field = sampleSandField(materialXZ);
	field.baseSlope = vec2(0.0);
	field.moisture = min(clump.material.x + CUT_FACE_EXTRA_MOISTURE, 1.0);
	field.disturbance = 1.0;
	field.loose = 0.65;
	field.rippleAmplitude = 0.0;
	field.waterDepth = 0.0;
	SandSurface surface = buildSandSurface(field, materialXZ, footprint, footprint);

	// Carry the material normal (y up, xz along axisA / axisB) onto the iso-surface.
	vec3 tangentA = normalize(axisA - faceNormal * dot(axisA, faceNormal) + 1e-6);
	vec3 tangentB = normalize(axisB - faceNormal * dot(axisB, faceNormal) + 1e-6);
	surface.normal = normalize(faceNormal * surface.normal.y + tangentA * surface.normal.x + tangentB * surface.normal.z);
	surface.specularNormal = normalize(faceNormal * surface.specularNormal.y + tangentA * surface.specularNormal.x + tangentB * surface.specularNormal.z);

	vec3 sunDir = normalize(G.sunDir.xyz);
	SandLighting lighting;
	lighting.worldPos = worldPos;
	lighting.viewDir = viewDir;
	lighting.viewDistance = viewDistance;
	lighting.shadow = clump.cloud.y * fieldSelfShadow(coordinate, faceNormal, sunDir) * sandParticleSunVisibility(worldPos, sunDir);
	lighting.heightNormal = faceNormal;
	surface.occlusion *= fieldOcclusion(coordinate, faceNormal);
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
