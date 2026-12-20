// Derivative-based (fragment-only) filtered ocean surface: slope, slope variance and foam.
// Hardware anisotropic filtering picks the mip footprint from the screen derivatives of the world position;
// the slope energy stored in the mip chain gives the unresolved sub-pixel slope variance (Toksvig / LEAN style),
// which the shading turns into wider specular lobes instead of aliased glitter.
// Include after ocean.glsl. Fragment shaders only (uses dFdx / dFdy).
#ifndef OCEAN_FILTER_GLSL
#define OCEAN_FILTER_GLSL

#include "ocean.glsl"

struct OceanFiltered {
    vec2 slope;         // mean surface slope (dh/dx, dh/dz), distance weighted
    float variance;     // sub-pixel slope variance, E|s|^2 - |E s|^2 summed over cascades
    float foam;         // 0..1 mip filtered foam
};

const float OCEAN_FILTER_WIDEN = 1.5;       // footprint scale: > 1 trades sharpness for stability

// Extra calming of the slopes towards the horizon (the far sea reads as glassy and atmospheric).
float oceanFarCalm(float dist) {
    return 1.0 - 0.92 * smoothstep(300.0, 5000.0, dist);
}

// Per-fragment cache written by the surface code and read by the specular code (avoids changing shared structs).
float gOceanSlopeVariance = 0.0;

OceanFiltered oceanFilteredSurface(vec2 xz, float dist) {
    vec2 footprintX = dFdx(xz) * OCEAN_FILTER_WIDEN;
    vec2 footprintY = dFdy(xz) * OCEAN_FILTER_WIDEN;
    vec3 weights = oceanCascadeWeights(dist);

    OceanFiltered result;
    result.slope = vec2(0.0);
    result.variance = 0.0;
    result.foam = 0.0;

    for (int c = 0; c < 3; ++c) {
        float inverseLength = 1.0 / G.oceanCfg[c];
        vec3 coordinate = vec3(xz * inverseLength, float(c));
        vec4 texel = textureGrad(uOceanNorm, coordinate, footprintX * inverseLength, footprintY * inverseLength);

        float cascadeVariance = max(texel.w - dot(texel.xy, texel.xy), 0.0);
        result.slope += texel.xy * weights[c];
        result.variance += cascadeVariance * weights[c] * weights[c];
        result.foam = max(result.foam, texel.z);
    }

    float calm = oceanFarCalm(dist);
    result.slope *= calm;
    result.variance *= calm * calm;
    result.foam = clamp(result.foam, 0.0, 1.0);
    return result;
}

#endif
