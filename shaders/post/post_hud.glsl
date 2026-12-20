// HUD overlay drawn on display-encoded colour: centre crosshair.
// Pixel coordinates are image coordinates (y grows downwards, bottom of screen = H).

#ifndef POST_HUD_GLSL
#define POST_HUD_GLSL

#include "bindings.glsl"

const float HUD_OPACITY = 0.4;
const float HUD_DIM_FACTOR = 0.45;

// Small white dot (2 px across) with a thin dark outline.
vec3 drawCrosshair(vec3 color, vec2 pixelCenter, float opacity)
{
	float distanceToCenter = length(pixelCenter - G.screen.xy * 0.5);

	float dotCoverage = 1.0 - smoothstep(0.9, 1.4, distanceToCenter);
	float outlineCoverage = 1.0 - smoothstep(1.9, 2.4, distanceToCenter);

	color = mix(color, vec3(0.0), outlineCoverage * (1.0 - dotCoverage) * opacity);

	return mix(color, vec3(1.0), dotCoverage * opacity);
}

// hudDim > 0.5 fades the whole HUD (mouse released / paused).
vec3 applyHud(vec3 color, vec2 pixelCenter, float hudDim)
{
	float dimFactor = hudDim > 0.5 ? HUD_DIM_FACTOR : 1.0;
	float opacity = HUD_OPACITY * dimFactor;

	return drawCrosshair(color, pixelCenter, opacity);
}

#endif
