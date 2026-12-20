#ifndef BEACH_SCATTER_GLSL
#define BEACH_SCATTER_GLSL
// Stable positions, material and orientation shared by the opaque draw and
// the local contact shadow on the sand. Keep the shadow inside its cell.
const float LITTER_CELL = 0.32;
struct BeachItem {
	vec2 xz;
	vec2 axis;
	vec3 radius;
	float kind;
	float seed;
};

bool beachItem(ivec2 cell, out BeachItem item) {
	vec2 id = sandHash2(cell + 7723);
	if (id.x >= 0.21*G.beach.z) return false;
	vec2 rnd = sandHash2(cell - 142);
	item.xz = (vec2(cell)+0.5+(rnd-0.5)*0.46)*LITTER_CELL;
	float distanceXZ = length(item.xz-G.camPos.xz);
	float fade = 1.0-smoothstep(4.5,7.0,distanceXZ);
	if (fade<0.08) return false;
	vec2 shape = sandHash2(cell+1153);
	float theta = shape.x*6.2831853;
	item.axis = vec2(cos(theta),sin(theta));
	item.kind = id.y;
	item.seed = shape.y;
	float r = mix(0.0015,0.015,shape.y*shape.y);
	// Pebble, thin fluted shell chip, twig, loose clod.
	vec3 radii = vec3(r,0.65*r,0.76*r);
	if (id.y>0.52) radii = vec3(1.05*r,0.25*r,0.61*r);
	if (id.y>0.73) radii = vec3(0.018+r,0.0026,0.0024);
	if (id.y>0.84) radii = vec3(r,0.56*r,0.9*r);
	item.radius = radii * fade;
	return true;
}

// The original terrain is the burial datum. Items ride a lower excavated
// surface, but new deposits cover them until dug back down.
float burial(vec2 p, float bed) {
	return max(0.0,bed-textureLod(uRestHeight,worldToUv(p),0.0).r-0.002);
}

vec2 beachContact(vec3 p, SandField field, float pixel) {
	if (G.beach.z<=0.0 || dot(p.xz-G.camPos.xz,p.xz-G.camPos.xz)>52.0) return vec2(1);
	BeachItem item;
	if (!beachItem(ivec2(floor(p.xz/LITTER_CELL)),item)) return vec2(1);
	vec2 delta = p.xz-item.xz;
	if (dot(delta,delta)>0.0072) return vec2(1);
	float bed = sandSurfaceHeight(item.xz);
	if (bed < -0.24) return vec2(1);
	float exposed = 1.0-smoothstep(0.15,1.25,burial(item.xz,bed)/item.radius.y);
	vec2 axis = item.axis;
	mat2 basis = mat2(axis,vec2(-axis.y,axis.x));
	vec2 radii = item.radius.xz + 0.32*pixel;
	vec2 q = (delta*basis)/radii;
	vec2 ray = G.sunDir.xz * min(0.048,1.2*item.radius.y/max(G.sunDir.y-dot(field.baseSlope,G.sunDir.xz),0.04));
	vec2 d = (ray*basis)/radii;
	float t = clamp(-dot(q,d)/max(dot(d,d),0.0001),0.0,1.0);
	float shadow = 1.0-smoothstep(0.45,1.10,length(q+t*d)+0.38*t*t);
	float contact = 1.0-smoothstep(0.5,1.65,length(q));
	return 1.0-exposed*vec2(0.88*shadow,0.43*contact);
}
#endif
