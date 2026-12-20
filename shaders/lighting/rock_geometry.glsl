#ifndef ROCK_GEOMETRY_GLSL
#define ROCK_GEOMETRY_GLSL
const float PT_LIMIT = 32.0;
const int PT_SKY = 0, PT_BED = 1, PT_ROCK = 2, PT_SAND = 3, PT_WATER = 4;
struct PathHit {
	float t;
	int kind;
	vec3 normal;
};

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

#endif
