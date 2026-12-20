// HUD overlay drawn on display-encoded colour: centre crosshair and sand-volume bar.
// Pixel coordinates are image coordinates (y grows downwards, bottom of screen = H).

#ifndef POST_HUD_GLSL
#define POST_HUD_GLSL

#include "bindings.glsl"

const float HUD_OPACITY = 0.4;
const float HUD_DIM_FACTOR = 0.45;

const vec2 BAR_SIZE = vec2(120.0, 4.0);
const float BAR_BOTTOM_MARGIN = 24.0;
const float BAR_FILL_OPACITY_BOOST = 1.8;
const vec3 BAR_FILL_COLOR = vec3(0.93, 0.80, 0.52);
const vec3 BAR_TRACK_COLOR = vec3(0.04, 0.04, 0.05);

// Small white dot (2 px across) with a thin dark outline.
vec3 drawCrosshair(vec3 color, vec2 pixelCenter, float opacity)
{
	float distanceToCenter = length(pixelCenter - G.screen.xy * 0.5);

	float dotCoverage = 1.0 - smoothstep(0.9, 1.4, distanceToCenter);
	float outlineCoverage = 1.0 - smoothstep(1.9, 2.4, distanceToCenter);

	color = mix(color, vec3(0.0), outlineCoverage * (1.0 - dotCoverage) * opacity);

	return mix(color, vec3(1.0), dotCoverage * opacity);
}

// Thin horizontal bar at bottom centre, filled left to right by 'fill' in 0..1.
vec3 drawSandBar(vec3 color, vec2 pixelCenter, float fill, float opacity)
{
	vec2 barMin = floor(vec2(G.screen.x * 0.5 - BAR_SIZE.x * 0.5, G.screen.y - BAR_BOTTOM_MARGIN - BAR_SIZE.y));
	vec2 local = floor(pixelCenter) - barMin;

	bool insideOutline = all(greaterThanEqual(local, vec2(-1.0))) && all(lessThan(local, BAR_SIZE + 1.0));
	if (!insideOutline)
	{
		return color;
	}

	bool insideBar = all(greaterThanEqual(local, vec2(0.0))) && all(lessThan(local, BAR_SIZE));
	if (!insideBar)
	{
		return mix(color, vec3(0.0), opacity * 0.5);
	}

	bool filled = local.x < clamp(fill, 0.0, 1.0) * BAR_SIZE.x;
	vec3 barColor = filled ? BAR_FILL_COLOR : BAR_TRACK_COLOR;
	float barOpacity = filled ? opacity * BAR_FILL_OPACITY_BOOST : opacity;

	return mix(color, barColor, barOpacity);
}

// hudDim > 0.5 fades the whole HUD (mouse released / paused).
vec3 applyHud(vec3 color, vec2 pixelCenter, float sandFill, float hudDim)
{
	float dimFactor = hudDim > 0.5 ? HUD_DIM_FACTOR : 1.0;
	float opacity = HUD_OPACITY * dimFactor;

	color = drawCrosshair(color, pixelCenter, opacity);

	return drawSandBar(color, pixelCenter, sandFill, opacity);
}

#endif
