// Second colour target of the opaque pass: the diffuse indirect light each pixel received (rgb,
// already attenuated like the final colour) and its albedo luminance (a). The screen-space
// ambient occlusion pass (screen_ao.comp) scales exactly this share of the pixel.
#ifndef SCENE_AMBIENT_GLSL
#define SCENE_AMBIENT_GLSL

vec4 sceneAmbientOutput(vec3 indirect, vec3 albedo) {
	return vec4(indirect, dot(albedo, vec3(0.2126, 0.7152, 0.0722)));
}

#endif
