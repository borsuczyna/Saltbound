// Body of the rock field fragment shaders (rock_field.frag, rock_field_inside.frag). Sphere-traces
// the baked distance field of the instance whose proxy box produced the fragment
// (rock_field.vert), writes the exact depth and shades the granite (rock_material.glsl) with sun
// (rock, heightfield and sand shadows, water column), heightfield GI or sky light with
// distance-field occlusion, wet / dry specular and aerial perspective.
//
// Outside pass: the proxy faces the camera, so the hit is never nearer than the fragment and the
// depth output is declared depth_greater, which keeps early depth testing against the terrain.
// ROCK_CAMERA_INSIDE: far faces of a box around the camera, no depth guarantee.
#ifndef ROCK_FIELD_SHADING_GLSL
#define ROCK_FIELD_SHADING_GLSL

#include "path_trace.glsl"
#include "scene_ambient.glsl"
#include "terrain_shadow.glsl"
#include "underwater.glsl"
#include "sand_clump.glsl"
#include "sand_particles.glsl"
#include "rock_material.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 1) flat in int inInstance;
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;

#ifndef ROCK_CAMERA_INSIDE
layout(depth_greater) out float gl_FragDepth;
#endif

const int PRIMARY_MARCH_STEPS = 96;
const float WET_PROBE_OUTSET = 0.12;
const float WET_PROBE_DEPTH = 0.004;
const float DIELECTRIC_F0 = 0.04;

// Water surface just outside the rock face, on the bed the water solver integrates on.
// Returns ROCK_NO_HEIGHT where the probe is dry.
float waterSurfaceBeside(vec3 worldPos, vec3 normal) {
	float horizontal = length(normal.xz);
	vec2 outward = horizontal > 0.2 ? normal.xz / horizontal : vec2(0.0);
	vec2 uv = worldToUv(worldPos.xz + outward * WET_PROBE_OUTSET);
	float depth = textureLod(uW, uv, 0.0).r;
	if (depth < WET_PROBE_DEPTH) {
		return ROCK_NO_HEIGHT;
	}

	return rockSimulatedBedUv(uv, textureLod(uT, uv, 0.0).r) + depth;
}

// Occlusion of the hemisphere by the distance field itself: cracks, pits and the lobes' creases.
float distanceFieldOcclusion(int archetype, vec3 local, vec3 normalLocal, float scale) {
	float occlusion = 0.0;
	float weight = 1.0;
	for (int tap = 1; tap <= 3; tap++) {
		float reach = 0.018 * float(tap * tap) / scale;
		float distanceToSurface = rockLocalDistance(archetype, local + normalLocal * reach);
		occlusion += weight * clamp((reach - distanceToSurface) / reach, 0.0, 1.0);
		weight *= 0.6;
	}

	return clamp(1.0 - 0.55 * occlusion, 0.0, 1.0);
}

mat3 instanceRotation(int index) {
	return mat3(
		rockDirectionToWorld(index, vec3(1.0, 0.0, 0.0)),
		rockDirectionToWorld(index, vec3(0.0, 1.0, 0.0)),
		rockDirectionToWorld(index, vec3(0.0, 0.0, 1.0)));
}

void main() {
	int index = inInstance;
	vec3 rayOrigin = G.camPos.xyz;
	vec3 rayDirection = normalize(inWorldPos - rayOrigin);

	float entry, exit;
	if (!rockBoundingInterval(index, rayOrigin, rayDirection, entry, exit)) {
		discard;
	}

	float pixelAngle = 2.0 / abs(G.proj[1][1] * G.screen.y);	// proj[1][1] is negative (Vulkan y flip)
	float hitDistance;
	float marchStart = max(entry, 0.0);
#ifndef ROCK_CAMERA_INSIDE
	marchStart = max(marchStart, distance(inWorldPos, rayOrigin) - 0.002);	// the surface lies inside the box
#endif
	if (!rockMarchInstance(index, rayOrigin, rayDirection, marchStart, exit, 0.5 * pixelAngle, PRIMARY_MARCH_STEPS, hitDistance)) {
		discard;
	}

	vec3 worldPos = rayOrigin + rayDirection * hitDistance;
	vec4 clip = G.viewProj * vec4(worldPos, 1.0);
	gl_FragDepth = clip.z / clip.w;

	int archetype = rockArchetypeIndex(index);
	float scale = rockScale(index);
	vec3 local = rockToLocal(index, worldPos);
	vec3 normalLocal = rockLocalNormal(archetype, local);
	mat3 rotation = instanceRotation(index);
	vec3 geometricNormal = normalize(rotation * normalLocal);
	vec2 simUv = worldToUv(worldPos.xz);

	// Wetness: recent water contact from the wetness map, plus the live water line.
	float waterSurface = waterSurfaceBeside(worldPos, geometricNormal);
	float liveWet = smoothstep(0.012, -0.004, worldPos.y - waterSurface);
	float wetness = max(rockSurfaceWetness(index, local), liveWet);

	RockInstance instance = rockInstances[index];
	RockMaterialInput surfaceInput;
	surfaceInput.localMetres = local * scale;
	surfaceInput.worldPos = worldPos;
	surfaceInput.worldNormal = geometricNormal;
	surfaceInput.localToWorld = rotation;
	surfaceInput.footprint = hitDistance * pixelAngle;
	surfaceInput.seed = instance.material.x;
	surfaceInput.tint = instance.material.y;
	surfaceInput.lichen = instance.material.z;
	surfaceInput.wetness = wetness;
	surfaceInput.sandHeight = textureLod(uT, simUv, 0.0).r;
	RockMaterial material = evaluateRockMaterial(surfaceInput);

	vec3 normal = material.normal;
	vec3 viewDir = -rayDirection;
	vec3 sunDir = normalize(G.sunDir.xyz);

	// Direct sun: every rock (including this one), the heightfield and carried / flying sand.
	vec3 shadowOrigin = worldPos + geometricNormal * (0.006 + 0.002 * hitDistance);
	float sunVisibility = rockSunVisibility(shadowOrigin, sunDir) * terrainSunShadow(worldPos, geometricNormal);
	sunVisibility *= scoopVisibility(worldPos, sunDir) * sandClumpSunVisibility(worldPos, sunDir) * sandParticleSunVisibility(worldPos, sunDir);
	vec3 sunLight = atmoSunIlluminanceAtGround(sunDir.y) * sunVisibility;

	// Below the water line the column absorbs the light on the way in and focuses it into caustics.
	float columnDepth = waterSurface - worldPos.y;
	vec3 ambientTransmittance = vec3(1.0);
	if (columnDepth > 0.0) {
		float sediment = textureLod(uS, simUv, 0.0).r;
		sunLight *= sunlightThroughWater(columnDepth, sunDir.y, sediment) * mix(1.0, textureLod(uCaustics, simUv, 0.0).r, 0.7);
		ambientTransmittance = beerLambert(waterExtinction(sediment), columnDepth);
	}

	float occlusion = distanceFieldOcclusion(archetype, local, normalLocal, scale);
	vec3 indirect = giEnabled() ? giObjectIrradiance(worldPos, normal) : atmoShIrradiance(normal);
	indirect *= occlusion * ambientTransmittance;

	float normalDotView = max(dot(normal, viewDir), 0.0);
	float fresnel = fresnelSchlickRoughness(normalDotView, DIELECTRIC_F0, material.roughness);
	float sunCosine = max(dot(normal, sunDir), 0.0);
	vec3 diffuse = material.albedo * (1.0 - fresnel) * (indirect + sunLight * sunCosine / PBR_PI);
	vec3 sunSpecular = sunLight * specularGgx(normal, viewDir, sunDir, material.roughness, DIELECTRIC_F0);

	vec3 reflection = reflect(rayDirection, normal);
	vec3 environmentSpecular = fresnel * ptSky(reflection) * occlusion * smoothstep(-0.2, 0.2, reflection.y);
	if (glossyEnabled() && material.wetness > 0.3) {
		environmentSpecular = ptStoneSpecular(worldPos, geometricNormal, normal, viewDir, material.roughness) * occlusion;
	}

	vec3 color = diffuse + sunSpecular + environmentSpecular;

	vec3 transmittance = vec3(1.0);
	if (cameraIsUnderwater()) {
		color = applyUnderwaterFog(color, hitDistance, atmoShIrradiance(vec3(0.0, 1.0, 0.0)));
		transmittance = beerLambert(WATER_ABSORPTION + vec3(0.02), hitDistance);
	} else {
		vec3 inscatter;
		atmoAerial(gl_FragCoord.xy * G.screen.zw, hitDistance, inscatter, transmittance);
		color = color * transmittance + inscatter;
	}

	outColor = vec4(color, 1.0);
	outAmbient = sceneAmbientOutput(material.albedo * (1.0 - fresnel) * indirect * transmittance, material.albedo);
}

#endif
