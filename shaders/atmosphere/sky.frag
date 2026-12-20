#version 450
#include "atmosphere.glsl"
#include "water_underwater.glsl"

layout(location = 0) out vec4 outColor;

void main() {
    vec2 uv = gl_FragCoord.xy * G.screen.zw;
    vec3 dir = atmoRayDir(uv);
    vec3 L = atmoSkyRadiance(dir) + atmoSunDisk(dir);
    if (G.sea.y > 0.5) L = waterUnderwaterBackground(dir);   // A3: underwater volume instead of sky
    if (any(isnan(L)) || any(isinf(L))) L = vec3(0.0);
    outColor = vec4(L, 1.0);
}
