// What the vegetation vertex shaders (flora.vert, flora_grass.vert) hand to flora.frag.
#ifndef FLORA_VARYINGS_GLSL
#define FLORA_VARYINGS_GLSL

#ifdef FLORA_VERTEX_STAGE
#define FLORA_VARYING out
#else
#define FLORA_VARYING in
#endif

layout(location = 0) FLORA_VARYING vec3 vWorldPos;
layout(location = 1) FLORA_VARYING vec3 vNormal;
layout(location = 2) FLORA_VARYING vec4 vSurface;     // param, across, baked occlusion, heightfield sun visibility
layout(location = 3) FLORA_VARYING vec3 vTint;
layout(location = 4) flat FLORA_VARYING uvec2 vInfo;  // material, visible entry
layout(location = 5) flat FLORA_VARYING vec4 vCrown;  // world crown centre, radius (0: none)
layout(location = 6) flat FLORA_VARYING float vSeed;
layout(location = 7) FLORA_VARYING float vExtra;      // height share of a trunk, share along a leaflet
layout(location = 8) flat FLORA_VARYING float vTrunkLength;

#endif
