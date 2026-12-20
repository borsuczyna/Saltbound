#ifndef HANDFUL_GLSL
#define HANDFUL_GLSL
struct Parcel {
	vec4 point;  // world xyz, volume in cubic metres (0 = free)
	vec4 motion; // velocity xyz, moisture
};

#ifndef UPDATE_HANDFUL
layout(std430, set=0, binding=84) readonly buffer Handful {
#else
layout(std430, set=0, binding=84) buffer Handful {
#endif
	ivec4 control; // held slot + 1, previous button, reserved
	vec4 bounds[4];
	Parcel parcel[128];
} hand;

// Analytic projected shadows, with penumbra increasing with distance.
float scoopVisibility(vec3 position, vec3 sun) {
	float visibility = 1.0;
	for (int i = 0; i < 4; ++i) {
		vec4 bound = hand.bounds[i];
		if (bound.w <= 0.0) continue;
		vec3 delta = bound.xyz - position;
		float t = dot(delta, sun);
		if (t <= 0.0) continue;
		float miss = length(delta - sun*t);
		float blur = 0.42 * bound.w + 0.005 * t;
		visibility *= smoothstep(bound.w - blur, bound.w + blur, miss);
	}
	return visibility;
}

// Stable samples inside a unit ball. No per-frame random jitter.
vec3 ballSample(float id) {
	vec3 v = fract(vec3(0.75487766, 0.56984029, 0.438579) * (id + 0.5));
	float y = 2.0 * v.y - 1.0;
	float r = sqrt(max(0.0, 1.0 - y*y));
	float a = 6.2831853 * v.x;
	return vec3(r*cos(a), y, r*sin(a)) * pow(v.z, 1.0/3.0);
}

float sphereRadius(float volume) {
	return pow(max(volume, 0.0) * 0.2387324, 1.0/3.0);
}
#endif
