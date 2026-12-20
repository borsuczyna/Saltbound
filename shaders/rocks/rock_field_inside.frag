#version 450
// Rock field fragment shader, inside pass (camera inside or touching the proxy box): far faces,
// no depth guarantee. See rock_field_shading.glsl.
//
// Push constants: p0.x = 1 (pass, read by rock_field.vert). Outputs: HDR radiance and the
// opaque-pass ambient target.

#define ROCK_CAMERA_INSIDE
#include "rock_field_shading.glsl"
