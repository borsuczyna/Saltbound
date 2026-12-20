// Colour helpers of the temporal anti-aliasing (taa_resolve.comp, taa_sharpen.comp).
//
// The resolve runs on the HDR scene, before bloom and tone mapping, but blends, clips and sharpens
// in a tone-mapped space (Karis 2014, "High Quality Temporal Supersampling"): every sample is
// divided by 1 + its displayed luminance over TAA_DISPLAY_KNEE, so a pixel far brighter than
// white (the sun in the water, a glint on wet sand) weighs about as much as a white one and cannot
// flicker through the history as a firefly. The displayed luminance uses this frame's exposure
// (G.sea.z), the one the composite applies, so the weighting follows the auto exposure.
#ifndef TAA_COLOR_GLSL
#define TAA_COLOR_GLSL

#include "bindings.glsl"

const float TAA_DISPLAY_KNEE = 4.0;
// Linear depth stored in the history for pure sky.
const float TAA_SKY_LINEAR = 40000.0;

// Keeps colours finite and inside the half-float range (the sun disc can saturate it).
vec3 taaSanitize(vec3 c) {
	return clamp(c, vec3(0.0), vec3(60000.0));
}

float taaLuma(vec3 c) {
	return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Scene radiance to compressed units: displayed luminance over the knee.
float taaCompressionScale() {
	return max(G.sea.z, 1.0e-6) / TAA_DISPLAY_KNEE;
}

vec3 taaCompress(vec3 c) {
	return c / (1.0 + taaLuma(c) * taaCompressionScale());
}

// Inverse of taaCompress; compressed luminance stays below 1 / scale.
vec3 taaDecompress(vec3 c) {
	float scale = taaCompressionScale();
	float luma = min(taaLuma(c) * scale, 0.9995);
	return c / (1.0 - luma);
}

// Highest compressed luminance taaDecompress maps back to a finite colour.
float taaCompressedCeiling() {
	return 0.999 / taaCompressionScale();
}

vec3 taaToYCoCg(vec3 c) {
	return vec3(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}

vec3 taaFromYCoCg(vec3 c) {
	return vec3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Linear (view) depth of a device depth of G.proj.
float taaLinearDepth(float deviceDepth) {
	return G.proj[3][2] / (deviceDepth + G.proj[2][2]);
}

#endif
