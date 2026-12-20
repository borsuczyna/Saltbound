// Post-processing memory layout shared by the bloom passes and the composite.
//
// The bloom mip chain lives as rectangular REGIONS inside the full-size image iPostB
// (W x H = G.screen.xy). Level sizes are floor(full >> (level + 1)), at least 1 texel.
//
//   +-----------------------+------------+----------------+
//   |                       | level 1    |                |
//   |   level 0 (W/2 x H/2) | (W/4xH/4)  |     (free)     |
//   |   origin (0, 0)       +------+-----+                |
//   |                       | lvl2 | l3  |                |
//   +-----------------------+      +-----+                |
//   |        (free)         |      | l4  |                |
//   +-----------------------+------+-----+----------------+
//
//   level 0 : origin (0, 0)
//   level 1 : origin (size0.x, 0)
//   level 2 : origin (size0.x, size1.y)
//   level 3 : origin (size0.x + size2.x, size1.y)
//   level 4 : origin (size0.x + size2.x, size1.y + size3.y)
//
// Regions never overlap. Passes may read one region while writing another.
// After the whole chain, level 0 holds the final accumulated bloom.

#ifndef POST_LAYOUT_GLSL
#define POST_LAYOUT_GLSL

#include "bindings.glsl"

const int BLOOM_LEVEL_COUNT = 5;
const int BLOOM_LAST_LEVEL = BLOOM_LEVEL_COUNT - 1;

ivec2 postFullSize()
{
	return ivec2(G.screen.xy + 0.5);
}

// Size in texels of a bloom region.
ivec2 bloomRegionSize(int level)
{
	return max(postFullSize() >> (level + 1), ivec2(1));
}

// Top-left texel of a bloom region inside iPostB.
ivec2 bloomRegionOrigin(int level)
{
	ivec2 size0 = bloomRegionSize(0);
	ivec2 size1 = bloomRegionSize(1);

	if (level == 0)
	{
		return ivec2(0);
	}
	if (level == 1)
	{
		return ivec2(size0.x, 0);
	}

	ivec2 size2 = bloomRegionSize(2);
	if (level == 2)
	{
		return ivec2(size0.x, size1.y);
	}

	ivec2 size3 = bloomRegionSize(3);
	if (level == 3)
	{
		return ivec2(size0.x + size2.x, size1.y);
	}

	return ivec2(size0.x + size2.x, size1.y + size3.y);
}

// Bilinear sample of a region with uv in [0,1] of that region. The sampling position is
// clamped to the centres of the border texels, so all four bilinear taps stay inside the
// region and never bleed into a neighbouring one.
vec3 sampleBloomRegion(int level, vec2 regionUv)
{
	vec2 size = vec2(bloomRegionSize(level));
	vec2 texelPosition = clamp(regionUv * size, vec2(0.5), size - 0.5);
	vec2 imagePosition = vec2(bloomRegionOrigin(level)) + texelPosition;

	return textureLod(uPostB, imagePosition * G.screen.zw, 0.0).rgb;
}

#endif
