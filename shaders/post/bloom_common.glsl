// Shared bloom helpers: input sanitising, Karis weighting, 13-tap downsample filter,
// 3x3 tent upsample filter and the per-level accumulation weights.
//
// The includer must define, BEFORE including this file:
//     vec3 bloomFetch(vec2 uv);   // bilinear fetch of the source image/region, uv in [0,1]

#ifndef BLOOM_COMMON_GLSL
#define BLOOM_COMMON_GLSL

#include "post_layout.glsl"
#include "hdr_utils.glsl"

// Weight of each level in the final glow. Sums to 1, so bloom intensity means
// "fraction of the (blurred) scene added back".
float bloomLevelWeight(int level)
{
	const float weights[BLOOM_LEVEL_COUNT] = float[](0.30, 0.25, 0.20, 0.15, 0.10);

	return weights[level];
}

// Jimenez 13-tap downsample. 'texel' is the size of one SOURCE texel in uv units.
// With useKaris each of the five 4-tap groups is weighted by 1 / (1 + luma),
// which suppresses fireflies such as the sun disc.
vec3 bloomDownsample13(vec2 uv, vec2 texel, bool useKaris)
{
	vec3 tapA = bloomFetch(uv + texel * vec2(-2.0, -2.0));
	vec3 tapB = bloomFetch(uv + texel * vec2( 0.0, -2.0));
	vec3 tapC = bloomFetch(uv + texel * vec2( 2.0, -2.0));
	vec3 tapD = bloomFetch(uv + texel * vec2(-2.0,  0.0));
	vec3 tapE = bloomFetch(uv);
	vec3 tapF = bloomFetch(uv + texel * vec2( 2.0,  0.0));
	vec3 tapG = bloomFetch(uv + texel * vec2(-2.0,  2.0));
	vec3 tapH = bloomFetch(uv + texel * vec2( 0.0,  2.0));
	vec3 tapI = bloomFetch(uv + texel * vec2( 2.0,  2.0));
	vec3 tapJ = bloomFetch(uv + texel * vec2(-1.0, -1.0));
	vec3 tapK = bloomFetch(uv + texel * vec2( 1.0, -1.0));
	vec3 tapL = bloomFetch(uv + texel * vec2(-1.0,  1.0));
	vec3 tapM = bloomFetch(uv + texel * vec2( 1.0,  1.0));

	vec3 groupCenter = (tapJ + tapK + tapL + tapM) * 0.25;
	vec3 groupTopLeft = (tapA + tapB + tapD + tapE) * 0.25;
	vec3 groupTopRight = (tapB + tapC + tapE + tapF) * 0.25;
	vec3 groupBottomLeft = (tapD + tapE + tapG + tapH) * 0.25;
	vec3 groupBottomRight = (tapE + tapF + tapH + tapI) * 0.25;

	if (!useKaris)
	{
		return groupCenter * 0.5
			+ (groupTopLeft + groupTopRight + groupBottomLeft + groupBottomRight) * 0.125;
	}

	float weightCenter = 0.5 / (1.0 + luminance(groupCenter));
	float weightTopLeft = 0.125 / (1.0 + luminance(groupTopLeft));
	float weightTopRight = 0.125 / (1.0 + luminance(groupTopRight));
	float weightBottomLeft = 0.125 / (1.0 + luminance(groupBottomLeft));
	float weightBottomRight = 0.125 / (1.0 + luminance(groupBottomRight));

	vec3 weightedSum = groupCenter * weightCenter
		+ groupTopLeft * weightTopLeft
		+ groupTopRight * weightTopRight
		+ groupBottomLeft * weightBottomLeft
		+ groupBottomRight * weightBottomRight;
	float weightSum = weightCenter + weightTopLeft + weightTopRight
		+ weightBottomLeft + weightBottomRight;

	return weightedSum / weightSum;
}

// 3x3 tent filter (1 2 1 / 2 4 2 / 1 2 1) / 16 with a radius of one source texel.
vec3 bloomTent3x3(vec2 uv, vec2 texel)
{
	vec3 sum = bloomFetch(uv + texel * vec2(-1.0, -1.0))
		+ bloomFetch(uv + texel * vec2( 1.0, -1.0))
		+ bloomFetch(uv + texel * vec2(-1.0,  1.0))
		+ bloomFetch(uv + texel * vec2( 1.0,  1.0));
	sum += 2.0 * (bloomFetch(uv + texel * vec2( 0.0, -1.0))
		+ bloomFetch(uv + texel * vec2(-1.0,  0.0))
		+ bloomFetch(uv + texel * vec2( 1.0,  0.0))
		+ bloomFetch(uv + texel * vec2( 0.0,  1.0)));
	sum += 4.0 * bloomFetch(uv);

	return sum * (1.0 / 16.0);
}

#endif
