// Small HDR helpers shared by the post passes.

#ifndef HDR_UTILS_GLSL
#define HDR_UTILS_GLSL

const float HDR_MAX = 65000.0;

// Replaces NaN by 0 and clamps to [0, HDR_MAX] so one bad pixel cannot poison the chain.
vec3 sanitizeHdr(vec3 color)
{
	color.x = isnan(color.x) ? 0.0 : color.x;
	color.y = isnan(color.y) ? 0.0 : color.y;
	color.z = isnan(color.z) ? 0.0 : color.z;

	return clamp(color, vec3(0.0), vec3(HDR_MAX));
}

float luminance(vec3 color)
{
	return dot(color, vec3(0.2126, 0.7152, 0.0722));
}

#endif
