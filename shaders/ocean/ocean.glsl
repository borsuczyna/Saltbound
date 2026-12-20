// Ocean sampling helpers. Include AFTER bindings.glsl.
// ASSUMPTION: uOceanDisp / uOceanNorm are sampled with LINEAR filtering and REPEAT address mode (the tiles wrap);
// uv = world xz / tileLength. Mips are optional (textureLod clamps if absent). All functions are usable from
// vertex, fragment and compute stages (explicit LODs only).
#ifndef OCEAN_GLSL
#define OCEAN_GLSL

float oceanTexelLod(int c, float dist) {
    // footprint of a pixel (~1.2 mrad) relative to a texel of this cascade
    float texel = G.oceanCfg[c] * (1.0 / 256.0);
    return clamp(log2(max(dist * 0.0012 / texel, 1.0)), 0.0, 6.0);
}

vec3 oceanDisplacementC(int c, vec2 xz) {
    return textureLod(uOceanDisp, vec3(xz / G.oceanCfg[c], float(c)), 0.0).xyz;
}

// Full (dx, dy, dz) displacement at the (undisplaced) grid position xz, sum of the 3 cascades.
// Horizontal parts are for moving vertices; vertical is the height.
vec3 oceanDisplacement(vec2 xz) {
    // The smallest cascade only contributes normals: displacing the mesh with it creates spiky geometry.
    return oceanDisplacementC(0, xz) + 0.6 * oceanDisplacementC(1, xz);
}

// Surface height at WORLD position xz: the displaced surface point p+D(p) = xz is found with
// 2 fixed-point iterations p <- xz - D(p) (cheap, good for moderate choppiness).
float oceanHeight(vec2 xz) {
    vec2 p = xz;
    vec3 d = oceanDisplacement(p);
    p = xz - d.xz;
    d = oceanDisplacement(p);
    p = xz - d.xz;
    return oceanDisplacement(p).y;
}

// Distance fade weights of the cascades for normals/foam (cascade 0 never fully vanishes).
vec3 oceanCascadeWeights(float dist) {
    float w2 = 1.0 - smoothstep(8.0, 55.0, dist);
    float w1 = 1.0 - smoothstep(60.0, 600.0, dist);
    float w0 = 1.0 - 0.9 * smoothstep(3000.0, 40000.0, dist);   // slowly converge to flat
    return vec3(w0, w1, w2);
}

// Surface normal at world xz (evaluated at the undisplaced position; the horizontal offset is a
// negligible error for shading). distToCam in meters.
vec3 oceanNormal(vec2 xz, float distToCam) {
    vec3 w = oceanCascadeWeights(distToCam);
    vec2 s = vec2(0.0);
    for (int c = 0; c < 3; ++c) {
        if (w[c] <= 0.0) continue;
        vec2 sl = textureLod(uOceanNorm, vec3(xz / G.oceanCfg[c], float(c)), oceanTexelLod(c, distToCam)).xy;
        s += sl * w[c];
    }
    return normalize(vec3(-s.x, 1.0, -s.y));
}

// Combined foam coverage 0..1.
float oceanFoam(vec2 xz) {
    float f = 0.0;
    for (int c = 0; c < 3; ++c) {
        f = max(f, textureLod(uOceanDisp, vec3(xz / G.oceanCfg[c], float(c)), 0.0).w);
    }
    return clamp(f, 0.0, 1.0);
}

#endif
