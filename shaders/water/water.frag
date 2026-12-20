#version 450
// Water surface fragment shader: simulated + FFT ocean shading, shoreline blending, aerial perspective.

#include "water_shading.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 1) in vec2 inSimUV;
layout(location = 2) in float inOceanHeight;

layout(location = 0) out vec4 outColor;

const float OUTSIDE_DOMAIN_DEPTH = 1000.0;

WaterSurfaceInput buildSurfaceInput(vec3 position, vec2 simUV, vec2 screenUV, float depth, float simWeight,
		float footprint) {
	WaterSurfaceInput surface;
	vec3 toCamera = G.camPos.xyz - position;

	surface.position = position;
	surface.distanceToCamera = length(toCamera);
	surface.viewDir = toCamera / max(surface.distanceToCamera, 1e-4);
	surface.screenUV = screenUV;
	surface.simUV = simUV;
	surface.simWeight = simWeight;
	surface.depth = depth;
	surface.pixel = gl_FragCoord.xy;
	surface.normal = shoreSurfaceNormal(position.xz, simUV, surface.distanceToCamera, simWeight, depth);
	surface.foam = waterFoamLayers(position.xz, simUV, simWeight, depth, footprint);

	if (dot(surface.normal, surface.viewDir) < 0.0 && G.sea.y < 0.5) {
		surface.normal = normalize(surface.normal + surface.viewDir * 0.2);
	}
	return surface;
}

vec3 applyAerialPerspective(vec3 radiance, vec2 screenUV, float distanceToCamera) {
	vec3 inscatter;
	vec3 transmittance;
	atmoAerial(screenUV, distanceToCamera, inscatter, transmittance);
	return radiance * transmittance + inscatter;
}

void main() {
	vec2 screenUV = gl_FragCoord.xy * G.screen.zw;
	float footprint = max(length(dFdx(inWorldPos.xz)), length(dFdy(inWorldPos.xz)));
	bool insideDomain = waterInsideDomain(inWorldPos.xz);
	float simWeight = waterSimWeight(inWorldPos.xz);

	// Per-pixel surface from the sim textures: the mesh only provides coverage. Well inside the domain the
	// view ray is re-intersected with the sim surface, so steep fronts follow the sim, not the mesh.
	vec3 position = inWorldPos;
	vec2 simUV = inSimUV;
	float depth = OUTSIDE_DOMAIN_DEPTH;
	float shoreAlpha = 1.0;
	if (insideDomain) {
		if (simWeight >= 1.0 && G.sea.y < 0.5) {
			position = shoreRefineSurfaceHit(position);
			simUV = waterSimUV(position.xz);
		}
		depth = waterSimDepth(simUV);
		if (depth < SHORE_FILM_START * 0.5) discard;
		shoreAlpha = mix(1.0, shoreFilmCoverage(depth, position.xz, footprint), simWeight);
		if (shoreAlpha <= 0.0) discard;
		position.y = mix(inOceanHeight, shoreSurfaceHeight(simUV), simWeight);
	}

	vec4 clipPosition = G.viewProj * vec4(position, 1.0);
	gl_FragDepth = clipPosition.z / clipPosition.w;

	// Debug views 7 / 8 (sim state): 7 = surface above (R) / below (G) sea level x2, foam (B);
	// 8 = speed (R, x0.25), depth (G, x1), foam (B).
	int debugMode = int(G.misc.x + 0.5);
	// Red = breaking intensity, green = milky veil, blue = floating foam.
	if (debugMode == 9 && insideDomain) {
		vec4 state = textureLod(uFoam, simUV, 0.0);
		outColor = vec4(textureLod(uW, simUV, 0.0).a, state.a, state.r, 1.0);
		return;
	}
	if ((debugMode == 7 || debugMode == 8) && insideDomain) {
		vec4 simState = textureLod(uW, simUV, 0.0);
		float eta = waterSimSurface(simUV);
		float foamAmount = textureLod(uFoam, simUV, 0.0).r;
		outColor = debugMode == 7
			? vec4(max(eta, 0.0) * 8.0, max(-eta, 0.0) * 8.0, foamAmount, 1.0)
			: vec4(length(simState.gb) * 0.25, simState.r, foamAmount, 1.0);
		return;
	}

	WaterSurfaceInput surface = buildSurfaceInput(position, simUV, screenUV, depth, simWeight, footprint);

	if (waterDebugActive()) {	// A1: ocean debug views (G.misc.x 10..15)
		float debugAlpha = waterGlitterRoughness(surface.distanceToCamera, surface.depth);
		outColor = vec4(waterDebugView(surface.normal, surface.viewDir, surface.position, surface.foam.coverage, debugAlpha), 1.0);
		return;
	}

	vec3 color;
	if (G.sea.y > 0.5) {
		color = waterShadeFromBelow(surface);
		outColor = vec4(color, 1.0);
		return;
	}

	vec3 bedTerm;
	vec3 surfaceColor = waterShadeFromAbove(surface, bedTerm);
	surfaceColor = applyAerialPerspective(surfaceColor, screenUV, surface.distanceToCamera) + bedTerm;

	vec3 sceneColor = textureLod(uSceneColor, screenUV, 0.0).rgb;
	color = mix(sceneColor, surfaceColor, shoreAlpha);
	outColor = vec4(color, 1.0);
}
