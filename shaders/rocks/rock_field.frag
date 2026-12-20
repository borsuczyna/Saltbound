#version 450
// Rock field fragment shader, outside pass (camera outside the proxy box): conservative depth.
// See rock_field_shading.glsl.
//
// Push constants: p0.x = 0 (pass, read by rock_field.vert). Outputs: HDR radiance and the
// opaque-pass ambient target.

#include "rock_field_shading.glsl"
