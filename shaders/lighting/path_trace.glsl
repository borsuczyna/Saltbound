#ifndef PATH_TRACE_GLSL
#define PATH_TRACE_GLSL
// Local world-space secondary paths. All surfaces use the live simulation
// textures, so excavations do not need an acceleration structure rebuild.
#include "atmosphere.glsl"
#include "handful.glsl"
#include "pbr.glsl"
#include "sand_noise.glsl"

const float PT_LIMIT = 32.0;
const int PT_SKY = 0, PT_BED = 1, PT_ROCK = 2, PT_SAND = 3, PT_WATER = 4;
struct PathHit {
	float t;
	int kind;
	vec3 normal;
};

bool ptEnabled() { return G.tracing.x > 0.5; }

vec2 ptRandom(float dimension) {
	// Cranley-Patterson rotation of a per-pixel sequence. The HDR TAA
	// history integrates consecutive samples before tone mapping.
	vec2 start = sandHash2(ivec2(gl_FragCoord.xy) + ivec2(293, 157)*int(dimension));
	return fract(start + vec2(0.75487766,0.56984029) * mod(G.sea.w, 1024.0)
			+ vec2(0.381966,0.618034) * dimension);
}

vec3 ptCosine(vec3 n, vec2 xi) {
	vec3 tangent = normalize(cross(abs(n.y) < 0.98 ? vec3(0,1,0) : vec3(1,0,0), n));
	float a = 6.2831853 * xi.y;
	return sqrt(xi.x) * (cos(a)*tangent + sin(a)*cross(n,tangent)) + sqrt(1.0-xi.x)*n;
}

void ptEllipsoid(inout PathHit h, vec3 o, vec3 d, vec3 centre, vec3 radii, int kind) {
	vec3 p = (o - centre) / radii;
	vec3 v = d / radii;
	float a = dot(v,v), b = dot(p,v);
	float delta = b*b - a*(dot(p,p) - 1.0);
	if (delta <= 0.0) return;
	float t = (-b - sqrt(delta)) / a;
	if (t <= 0.003 || t >= h.t) return;
	h = PathHit(t, kind, normalize((p+t*v)/radii));
}

// Share the exact same silhouette between primary, reflection and shadow rays.
void ptRock(inout PathHit h, vec3 o, vec3 d) {
	if (G.rock.w < 0.5) return;
	vec3 c = G.rock.xyz;
	ptEllipsoid(h,o,d,c,vec3(0.91,0.66,0.78),PT_ROCK);
	ptEllipsoid(h,o,d,c+vec3(0.49,-0.10,0.22),vec3(0.67,0.49,0.59),PT_ROCK);
	ptEllipsoid(h,o,d,c+vec3(-0.31,0.14,-0.19),vec3(0.60,0.61,0.52),PT_ROCK);
}

float ptRockVisibility(vec3 o, vec3 d) {
	if (G.rock.w < 0.5) return 1.0;
	PathHit h = PathHit(PT_LIMIT, PT_SKY, vec3(0));
	ptRock(h,o,d);
	return h.kind == PT_SKY ? 1.0 : 0.0;
}

vec2 ptUV(vec3 p) { return p.xz / G.sim.x + 0.5; }

float ptHeight(vec2 uv, bool water) {
	float y = textureLod(uT,uv,0.0).r;
	if (water) y += textureLod(uW,uv,0.0).r;
	return y;
}

vec3 ptHeightNormal(vec2 uv, bool water) {
	vec2 stepUV = vec2(1.0 / G.sim.y,0);
	float x = ptHeight(uv-stepUV.xy,water) - ptHeight(uv+stepUV.xy,water);
	float z = ptHeight(uv-stepUV.yx,water) - ptHeight(uv+stepUV.yx,water);
	return normalize(vec3(x,2.0*G.sim.z,z));
}

PathHit ptIntersect(vec3 o, vec3 d, bool water) {
	PathHit h = PathHit(PT_LIMIT, PT_SKY, vec3(0));
	ptRock(h,o,d);
	for (int i=0; i<4; ++i) {
		vec4 bound = hand.bounds[i];
		if (bound.w > 0.0) ptEllipsoid(h,o,d,bound.xyz,vec3(bound.w),PT_SAND);
	}
	float prev = 0.0;
	float t = 0.035;
	for (int i=0; i<32 && t<h.t; ++i) {
		vec3 p = o + t*d;
		vec2 uv = ptUV(p);
		if (any(greaterThan(abs(uv - 0.5),vec2(0.5))) || (d.y>0.0 && p.y>6.0)) break;
		float gap = p.y - ptHeight(uv,water);
		if (gap < 0.0) {
			for (int j=0; j<5; ++j) {
				float mid = 0.5*(prev+t);
				vec3 q = o + d*mid;
				if (q.y < ptHeight(ptUV(q),water)) t=mid; else prev=mid;
			}
			uv = ptUV(o+d*t);
			bool sea = water && textureLod(uW,uv,0.0).r > 0.008;
			return PathHit(t, sea ? PT_WATER : PT_BED, ptHeightNormal(uv,sea));
		}
		prev = t;
		t += max(0.075 + 0.15*t, min(2.0,0.48*gap));
	}
	return h;
}

vec3 ptSky(vec3 d) {
	return textureLod(uSkyView,atmoSkyViewUV(d,atmoCamAlt()),0.0).rgb * G.sunIrr.rgb;
}

vec3 ptStoneColor(vec3 p) {
	vec3 q = p - G.rock.xyz;
	vec2 uv = q.xz + q.y * vec2(0.73,-0.55);
	float vein = sandGradientNoise(uv*5.0) + 0.25*sandGradientNoise(uv*22.0);
	return mix(vec3(0.125,0.10,0.083), vec3(0.38,0.30,0.23), smoothstep(-0.52,0.65,vein));
}

// Next-event estimation of the sun at secondary hits. Short heightfield
// shadow test; distant occlusion of the sky uses the final diffuse sample.
float ptSunVisibility(vec3 o, vec3 d) {
	float visibility = ptRockVisibility(o,d)*scoopVisibility(o,d);
	if (visibility <= 0.0) return 0.0;
	float t = 0.09;
	for (int i=0;i<13;++i) {
		vec3 p = o + t*d;
		if (p.y > 6.0 || any(greaterThan(abs(ptUV(p)-0.5),vec2(0.5)))) break;
		if (p.y < ptHeight(ptUV(p),false)) return 0.0;
		t = 1.42*t + 0.06;
	}
	return visibility;
}

// One stochastic path per call. Cosine sampling cancels cos(theta)/pi
// for diffuse scattering. Water splits into a transmitted bed approximation
// and a Fresnel-weighted reflected continuation.
vec3 ptRadiance(vec3 o, vec3 d, bool includeWater, float dimension) {
	vec3 result = vec3(0.0), weight = vec3(1.0);
	vec3 sun = G.sunDir.xyz;
	vec3 irradiance = atmoSunIlluminanceAtGround(sun.y);
	for (int bounce=0; bounce<2; ++bounce) {
		PathHit h = ptIntersect(o,d,includeWater);
		if (h.kind == PT_SKY) return result + weight * ptSky(d);
		vec3 p = o + d*h.t;
		vec3 n = h.normal;
		vec3 next = p + n*0.024;
		vec2 uv = ptUV(p);
		vec3 albedo = vec3(0.48,0.38,0.28);
		if (h.kind == PT_BED) {
			albedo = vec3(0.62,0.50,0.40)*mix(1.0,0.58,textureLod(uT,uv,0.0).g);
		}
		if (h.kind == PT_ROCK) albedo = ptStoneColor(p);
		float cosine = max(dot(n,sun),0.0);
		float vis = cosine > 0.0 ? ptSunVisibility(next,sun) : 0.0;
		if (h.kind == PT_WATER) {
			float f = fresnelSchlickScalar(dot(n,-d),0.02);
			vec3 bed = textureLod(uLightCache,uv,0.0).rgb;
			vec3 tr = exp(-vec3(0.60,0.22,0.15)*textureLod(uW,uv,0.0).r);
			result += weight*((1.0-f)*bed*tr + vis*irradiance*specularGgx(n,-d,sun,0.19,0.02));
			weight *= f;
			d = reflect(d,n);
			includeWater = false;
		} else {
			vec3 direct = albedo*(cosine/PBR_PI);
			if (h.kind == PT_ROCK) direct += vec3(specularGgx(n,-d,sun,0.31,0.035));
			result += weight * direct * irradiance * vis;
			weight *= albedo;
			d = ptCosine(n, ptRandom(dimension + float(bounce)));
			includeWater = true;
		}
		o = next;
	}
	// Close the path with the sky along the last sampled direction.
	return result + weight*ptSky(d);
}

// Sample the GGX visible normal distribution on the wet stone. With
// height-correlated Smith masking, the BRDF / PDF weight is F * G2 / G1.
vec3 ptStoneSpecular(vec3 p, vec3 geom, vec3 n, vec3 view, float rough) {
	float nv = dot(n,view);
	if (nv <= 0.001) return vec3(0);
	vec3 x = normalize(cross(abs(n.y)<0.98 ? vec3(0,1,0) : vec3(1,0,0),n));
	mat3 basis = mat3(x, cross(n,x), n);
	float alpha = rough*rough;
	vec3 v = normalize((transpose(basis)*view)*vec3(alpha,alpha,1.0));
	vec3 t = v.z < 0.99999 ? normalize(vec3(-v.y,v.x,0)) : vec3(1,0,0);
	vec2 u = ptRandom(5.0);
	float angle = 6.2831853*u.y;
	vec2 disk = sqrt(u.x)*vec2(cos(angle),sin(angle));
	disk.y = mix(sqrt(max(0.0,1.0-disk.x*disk.x)),disk.y,0.5+0.5*v.z);
	vec3 h = t*disk.x + cross(v,t)*disk.y + v*sqrt(max(0.0,1.0-dot(disk,disk)));
	h = basis*normalize(vec3(h.xy*alpha,max(0.0,h.z)));
	vec3 d = reflect(-view,h);
	float nl = dot(n,d);
	if (nl <= 0.0 || dot(geom,d) <= 0.0) return vec3(0);
	float g1 = 2.0*nv/(nv+sqrt(alpha*alpha+(1.0-alpha*alpha)*nv*nv));
	float g2 = 4.0*nv*nl*visibilitySmithGgx(nl,nv,alpha);
	float f = fresnelSchlickScalar(dot(h,view),0.035);
	return (f*g2/g1)*ptRadiance(p+geom*0.014,d,true,6.0);
}

vec3 ptDiffuse(vec3 p, vec3 n, float dimension) {
	vec3 d = ptCosine(n,ptRandom(dimension));
	return ptRadiance(p+n*0.025,d,true,dimension+1.0);
}
#endif
