#version 450
#include "path_trace.glsl"
#include "scene_ambient.glsl"
layout(location=0) out vec4 outColor;
layout(location=1) out vec4 outAmbient;

void main() {
	vec2 uv = gl_FragCoord.xy * G.screen.zw;
	vec3 ray = atmoRayDir(uv - G.misc.yz*0.5);
	PathHit hit = PathHit(500.0,PT_SKY,vec3(0));
	ptRock(hit,G.camPos.xyz,ray);
	if (hit.kind != PT_ROCK) discard;
	vec3 p = G.camPos.xyz + ray*hit.t;
	vec4 clip = G.viewProj * vec4(p,1.0);
	gl_FragDepth = clip.z/clip.w;
	vec3 q = p - G.rock.xyz;
	vec2 st = q.xz + q.y*vec2(0.73,-0.55);
	float footprint = hit.t * G.screen.w * 1.4;
	float flecks = sandBandNoise(st,0.011,footprint,2.0);
	float veins = sandBandNoise(st,0.065,footprint,8.0);
	vec3 grain = vec3(veins, flecks, sandBandNoise(st,0.035,footprint,3.0));
	vec3 n = normalize(hit.normal + grain*0.19);
	vec3 view = -ray;
	vec3 sun = G.sunDir.xyz;
	vec2 bedUV = ptUV(p);
	float water = ptHeight(bedUV,true);
	float wash = textureLod(uFoam,bedUV,0.0).b;
	float wet = 1.0-smoothstep(0.01,0.28 + 0.21*wash,p.y-water + veins*0.07);
	float rough = clamp(mix(0.70,0.19,wet) + 0.11*flecks,0.15,0.82);
	vec3 albedo = ptStoneColor(p) * (1.0 + 0.29*flecks) * mix(1.0,0.58,wet);
	vec3 direct = atmoSunIlluminanceAtGround(sun.y)*ptSunVisibility(p+hit.normal*0.012,sun);
	float nl = max(dot(n,sun),0.0);
	vec3 reflection = reflect(ray,n);
	vec3 indirect = giEnabled() ? giObjectIrradiance(p,n) : atmoShIrradiance(n);
	float f = fresnelSchlickRoughness(max(dot(n,view),0.0),0.035,rough);
	vec3 specular = f*ptSky(reflection);
	if (glossyEnabled()) {
		specular = ptStoneSpecular(p,hit.normal,n,view,rough);
	}
	vec3 color = albedo*(1.0-f)*(indirect + direct*nl/PBR_PI)
			+ direct*specularGgx(n,view,sun,rough,0.035) + specular;
	vec3 fog, tr;
	atmoAerial(uv,hit.t,fog,tr);
	outColor = vec4(color*tr+fog,1.0);
	outAmbient = sceneAmbientOutput(albedo*(1.0-f)*indirect*tr, albedo);
}
