// The forest floor scans (bindings 199-201): one layer per scan in three block compressed arrays, with
// trilinear anisotropic filtering and repeat. A fetch returns the texel graded to the island palette,
// its height, its normal as a slope of the ground, its roughness and occlusion.
#ifndef FLOOR_TEXTURES_GLSL
#define FLOOR_TEXTURES_GLSL

#include "floor_palette.glsl"

layout(set=0, binding=199) uniform sampler2DArray uFloorAlbedo;  // BC3 sRGB: colour, a height
layout(set=0, binding=200) uniform sampler2DArray uFloorNormal;  // BC5: tangent normal x, y (OpenGL)
layout(set=0, binding=201) uniform sampler2DArray uFloorSurface; // BC5: roughness, occlusion

// How much of its colour saturation (relative to its mean) each scan keeps.
const float FLOOR_CHROMA_KEEP[GROUND_FLOOR_LAYERS] = float[](0.7, 0.55, 0.6);
// Roughness of each scan when dry; the photographed roughness adds its deviation from its mean.
const float FLOOR_DRY_ROUGHNESS[GROUND_FLOOR_LAYERS] = float[](0.92, 0.82, 0.9);

struct FloorTexel {
	vec3 albedo;     // linear, graded
	float height;    // 0..1 of the relief of the scan
	vec2 slope;      // the normal as d(height)/d(x, z) in the frame of the fetch
	float roughness; // dry
	float occlusion;
};

float floorLuma(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }

float floorRoughness(int layer, float scanned) {
	return clamp(FLOOR_DRY_ROUGHNESS[layer] + 0.6 * (scanned - groundFloorMeanSurface(layer).x), 0.55, 1.0);
}

// Leaves still green in the photograph dry to straw; then the mean of the scan moves to the island
// palette and the texel keeps its brightness and part of its hue relative to that mean.
vec3 floorGrade(int layer, vec3 c) {
	float luma = max(floorLuma(c), 1e-4);
	float green = clamp(2.5 * (c.g - max(c.r, c.b)) / luma, 0.0, 1.0);
	c = mix(c, vec3(1.18, 0.95, 0.62) * luma, green);
	vec3 mean = groundFloorMeanColor(layer);
	float meanLuma = max(floorLuma(mean), 1e-4);
	vec3 hue = (c / luma) / max(mean / meanLuma, vec3(1e-3));
	return FLOOR_TARGET[layer] * (luma / meanLuma) * mix(vec3(1.0), hue, FLOOR_CHROMA_KEEP[layer]);
}

FloorTexel floorFetch(int layer, vec2 uv, vec2 dx, vec2 dy) {
	vec3 at = vec3(uv, float(layer));
	vec4 color = textureGrad(uFloorAlbedo, at, dx, dy);
	vec2 n = textureGrad(uFloorNormal, at, dx, dy).rg * 2.0 - 1.0;
	vec2 s = textureGrad(uFloorSurface, at, dx, dy).rg;
	FloorTexel t;
	t.albedo = floorGrade(layer, color.rgb);
	t.height = color.a;
	// Tangent x runs along u, tangent y up the image (against v): the ground normal is (x, z, -y).
	float nz = sqrt(max(1.0 - dot(n, n), 0.09));
	t.slope = vec2(-n.x, n.y) / nz;
	t.roughness = floorRoughness(layer, s.r);
	t.occlusion = s.g;
	return t;
}

// Height only, for the parallax march.
float floorFetchHeight(int layer, vec2 uv, vec2 dx, vec2 dy) {
	return textureGrad(uFloorAlbedo, vec3(uv, float(layer)), dx, dy).a;
}

// The scan averaged over a whole repeat: the far ground, without a fetch.
FloorTexel floorMeanTexel(int layer) {
	vec4 surface = groundFloorMeanSurface(layer);
	FloorTexel t;
	t.albedo = FLOOR_TARGET[layer];
	t.height = uGround.floorLayers[layer * 2].w;
	t.slope = vec2(0.0);
	t.roughness = FLOOR_DRY_ROUGHNESS[layer];
	t.occlusion = surface.y;
	return t;
}

FloorTexel floorMix(FloorTexel a, FloorTexel b, float w) {
	FloorTexel t;
	t.albedo = mix(a.albedo, b.albedo, w);
	t.height = mix(a.height, b.height, w);
	t.slope = mix(a.slope, b.slope, w);
	t.roughness = mix(a.roughness, b.roughness, w);
	t.occlusion = mix(a.occlusion, b.occlusion, w);
	return t;
}

// Share of b where b covers a by height: `share` of b raises its height, the higher texel wins and
// `soft` (in units of height) widens the seam.
float floorHeightShare(float ha, float hb, float share, float soft) {
	float a = ha + 1.0 - share;
	float b = hb + share;
	float top = max(a, b) - soft;
	float wa = max(a - top, 0.0);
	float wb = max(b - top, 0.0);
	return wb / max(wa + wb, 1e-5);
}

// Opacity of a layer whose texels show above the threshold `1 - amount` of their height: with a
// little amount only the highest leaves and clods show, with all of it the whole layer.
float floorHeightOpacity(float height, float amount, float soft) {
	float threshold = mix(1.0 + soft, -soft, clamp(amount, 0.0, 1.0));
	return smoothstep(threshold - soft, threshold + soft, height);
}

#endif
