#version 450
#include "path_trace.glsl"
#include "scene_ambient.glsl"
#include "screen_jitter.glsl"
layout(location=0) flat in vec3 centre;
layout(location=1) flat in vec3 radii;
layout(location=2) flat in vec4 orientation;
layout(location=0) out vec4 outColor;
layout(location=1) out vec4 outAmbient;

void main() {
	vec2 uv = gl_FragCoord.xy*G.screen.zw;
	// The proxy is jittered: the ray of this fragment is the unjittered camera ray through it.
	vec3 ray = atmoRayDir((taaUnjitteredNdc(uv) + 1.0) * 0.5);
	vec2 axis = orientation.xy;
	mat3 basis = mat3(vec3(axis.x,0,axis.y),vec3(0,1,0),vec3(-axis.y,0,axis.x));
	// Ray distance to the closest point avoids subtracting two large
	// discriminant terms for millimetre objects metres from the eye.
	vec3 o = ((G.camPos.xyz-centre)*basis)/radii;
	vec3 d = (ray*basis)/radii;
	float inv = 1.0/dot(d,d);
	float t = -dot(o,d)*inv;
	vec3 nearest = o+t*d;
	float h = 1.0-dot(nearest,nearest);
	if (h<=0.0 || t<=0.0) discard;
	t -= sqrt(h*inv);
	vec3 q = o+d*t;
	vec3 p = G.camPos.xyz+ray*t;
	vec4 clip = G.viewProj*vec4(p,1);
	gl_FragDepth = clip.z/clip.w;
	float kind = orientation.z;
	float seed = orientation.w;
	vec3 albedo = mix(vec3(0.075,0.065,0.059),vec3(0.34,0.26,0.18),seed);
	vec3 n = normalize(q/radii);
	if (kind>0.52 && kind<=0.73) {
		float flute = cos(15.0*atan(q.z,q.x+1.15));
		albedo = vec3(0.82,0.70,0.55)*(0.87+0.12*flute);
		n.z += 0.13*flute;
	} else if (kind>0.73 && kind<=0.84) {
		albedo = vec3(0.14,0.071,0.033)*(1.0+0.32*q.z);
	} else if (kind>0.84) {
		albedo = vec3(0.53,0.38,0.24);
	}
	float grain = sandGradientNoise(3.0*q.xz+seed);
	n = normalize(basis*(n+0.18*vec3(grain,0,-grain)));
	vec2 bedUV = ptUV(p);
	vec2 bed = vec2(simSandHeight(bedUV), simSandState(bedUV).x);
	float wet = smoothstep(0.15,0.9,bed.g);
	float depth = max(0.0,bed.x+simWaterDepth(bedUV)-p.y);
	albedo *= (1.0+0.23*grain)*(1.0-0.32*wet);
	vec3 sun = G.sunDir.xyz;
	vec3 direct = atmoSunIlluminanceAtGround(sun.y)*ptSunVisibility(p+n*0.004,sun);
	vec3 ambient = albedo*(giEnabled()?giObjectIrradiance(p,n):atmoShIrradiance(n));
	vec3 color = ambient+direct*(albedo*max(dot(n,sun),0.0)/PBR_PI
			+specularGgx(n,-ray,sun,mix(0.78,0.34,wet),0.035));
	vec3 tr = exp(-vec3(0.6,0.22,0.15)*depth);
	outColor = vec4(color*tr,1);
	outAmbient = sceneAmbientOutput(ambient*tr,albedo);
}
