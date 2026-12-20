#version 450
#include "atmosphere.glsl"
#include "water_underwater.glsl"

layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outAmbient;   // no indirect light: untouched by screen-space AO

void main() {
    vec2 uv = gl_FragCoord.xy * G.screen.zw;
    vec3 dir = atmoRayDir(uv);
    vec3 L = atmoSkyRadiance(dir) + atmoSunDisk(dir);
    float night = 1.0 - smoothstep(-0.20, -0.035, G.sunDir.y);
    if (dir.y > 0.0 && night > 0.0) {
        float angle = length(dir + G.sunDir.xyz);
        float moon = 1.0 - smoothstep(0.006,0.0075,angle);
        // Stereographic projection has no azimuth seam or polar singularity.
        vec2 st = dir.xz / (1.0 + dir.y) * 370.0;
        vec3 h = fract(vec3(floor(st).xyx) * vec3(0.1031,0.1030,0.0973));
        h += dot(h,h.yzx + 33.33);
        vec3 rnd = fract((h.xxy + h.yzz)*h.zyx);
        float star = smoothstep(0.993,1.0,rnd.x) * exp(-48.0*dot(fract(st)-rnd.yz,fract(st)-rnd.yz));
        L += night * smoothstep(0.0,0.12,dir.y) * (moon*G.environment.x*vec3(3.2,3.7,4.1)
            + star * vec3(0.25,0.30,0.36)*G.environment.y);
    }
    if (G.sea.y > 0.5) L = waterUnderwaterBackground(dir);   // A3: underwater volume instead of sky
    if (any(isnan(L)) || any(isinf(L))) L = vec3(0.0);
    outColor = vec4(L, 1.0);
    outAmbient = vec4(0.0);
}
