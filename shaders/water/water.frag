#version 450
// Water surface fragment shader: simulated + FFT ocean shading, shoreline blending, aerial perspective.

#include "water_shading.glsl"

layout(location = 0) in vec3 inWorldPos;
layout(location = 1) in vec2 inSimUV;

layout(location = 0) out vec4 outColor;

const float OUTSIDE_DOMAIN_DEPTH = 1000.0;

WaterSurfaceInput buildSurfaceInput(vec2 screenUV, float depth, float simWeight) {
	WaterSurfaceInput surface;
	vec3 toCamera = G.camPos.xyz - inWorldPos;

	surface.position = inWorldPos;
	surface.distanceToCamera = length(toCamera);
	surface.viewDir = toCamera / max(surface.distanceToCamera, 1e-4);
	surface.screenUV = screenUV;
	surface.simUV = inSimUV;
	surface.simWeight = simWeight;
	surface.depth = depth;
	surface.pixel = gl_FragCoord.xy;
	surface.normal = waterSurfaceNormal(inWorldPos.xz, inSimUV, surface.distanceToCamera, simWeight, depth);
	surface.foam = waterFoamCoverage(inWorldPos.xz, inSimUV, simWeight);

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
	bool insideDomain = waterInsideDomain(inWorldPos.xz);
	float simWeight = waterSimWeight(inWorldPos.xz);

	float depth = OUTSIDE_DOMAIN_DEPTH;
	float shoreAlpha = 1.0;
	if (insideDomain) {
		depth = waterSimDepth(inSimUV);
		if (depth < WATER_MIN_DEPTH) discard;
		shoreAlpha = mix(1.0, smoothstep(WATER_MIN_DEPTH, WATER_FULL_DEPTH, depth), simWeight);
	}

	WaterSurfaceInput surface = buildSurfaceInput(screenUV, depth, simWeight);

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
