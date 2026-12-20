// The palm bark scan (bindings 202-204, assets/flora): one layer in three block compressed arrays,
// trilinear anisotropic and repeating. The scan is wrapped round the trunk a whole number of times;
// along the trunk its ten leaf-scar rings (flora_bark_rings.glsl) are laid one by one onto the
// modelled rings, so every texture ring sits on a ring of the mesh however unevenly those are
// spaced. Every tile of ten rings is turned round the trunk by its own amount (the joint lies in
// a scar), so the trunks do not repeat the scan in step.
#ifndef FLORA_BARK_TEXTURES_GLSL
#define FLORA_BARK_TEXTURES_GLSL

#include "flora_bark_rings.glsl"
#include "flora_noise.glsl"

layout(set=0, binding=202) uniform sampler2DArray uBarkAlbedo;  // BC3 sRGB: colour, a height
layout(set=0, binding=203) uniform sampler2DArray uBarkNormal;  // BC5: tangent normal x, y (OpenGL)
layout(set=0, binding=204) uniform sampler2DArray uBarkSurface; // BC5: roughness, occlusion

// Repeats of the scan round a trunk: with rings 6-10 cm apart one repeat is 30-50 cm wide, the
// texels about as wide as they are tall on a mature trunk.
const float BARK_REPEATS_AROUND = 3.0;

// Where on the scan a point of the trunk lies, with the screen derivatives of that coordinate
// (given explicitly: the coordinate jumps at the seam, at the joints of the tiles and from the
// last ring of the scan to the first).
struct FloraBarkCoordinate {
	vec2 uv;
	vec2 dx;
	vec2 dy;
	float span;            // share of the scan's height this ring covers
};

struct FloraBarkTexel {
	vec3 albedo;           // linear
	float height;          // 0..1 of the scan's relief
	vec3 normal;           // tangent space: x round the trunk, y down the trunk (up the image), z out
	float roughness;
	float occlusion;
};

// `around` 0..1 round the trunk, `ring` the leaf-scar ring coordinate (scar k at ring = k);
// `uvDx`, `uvDy` their screen derivatives (seam-corrected).
FloraBarkCoordinate floraBarkCoordinate(float around, float ring, vec2 uvDx, vec2 uvDy, float seed) {
	float shifted = ring + floor(seed * 97.0);
	float index = floor(shifted);
	float within = shifted - index;
	int scar = int(mod(index, float(BARK_TEXTURE_RINGS)));
	int next = (scar + 1) % BARK_TEXTURE_RINGS;
	float start = BARK_TEXTURE_SCARS[scar];
	float end = BARK_TEXTURE_SCARS[next] + (next == 0 ? 1.0 : 0.0);

	float tile = floor(index / float(BARK_TEXTURE_RINGS));
	float turn = floraHash(vec2(tile, seed * 31.7));

	FloraBarkCoordinate coordinate;
	coordinate.span = end - start;
	// Going up the trunk is going down the image (v grows with the ring).
	coordinate.uv = vec2(around * BARK_REPEATS_AROUND + turn, start + within * coordinate.span);
	vec2 scale = vec2(BARK_REPEATS_AROUND, coordinate.span);
	coordinate.dx = uvDx * scale;
	coordinate.dy = uvDy * scale;
	return coordinate;
}

FloraBarkTexel floraBarkFetch(FloraBarkCoordinate coordinate) {
	vec3 uvw = vec3(coordinate.uv, 0.0);
	vec4 colour = textureGrad(uBarkAlbedo, uvw, coordinate.dx, coordinate.dy);
	vec2 slope = textureGrad(uBarkNormal, uvw, coordinate.dx, coordinate.dy).rg * 2.0 - 1.0;
	vec2 surface = textureGrad(uBarkSurface, uvw, coordinate.dx, coordinate.dy).rg;

	FloraBarkTexel texel;
	texel.albedo = colour.rgb;
	texel.height = colour.a;
	texel.normal = vec3(slope, sqrt(max(1.0 - dot(slope, slope), 0.0)));
	texel.roughness = surface.r;
	texel.occlusion = surface.g;
	return texel;
}

// World normal of a tangent-space normal of the scan. The frame comes from the screen derivatives
// of the position and of (around, ring) (Schüler 2013, "Normal Mapping Without Precomputed
// Tangents"): `alongAround` points where `around` grows, `alongRing` up the trunk.
vec3 floraBarkApplyNormal(vec3 position, vec3 normal, vec2 uvDx, vec2 uvDy, vec3 tangentNormal, float strength) {
	vec3 positionDx = dFdx(position);
	vec3 positionDy = dFdy(position);
	vec3 perpendicularDy = cross(positionDy, normal);
	vec3 perpendicularDx = cross(normal, positionDx);
	// The sign of the screen-to-surface determinant keeps the frame's handedness.
	float orientation = sign(dot(positionDx, perpendicularDy));
	vec3 alongAround = (perpendicularDy * uvDx.x + perpendicularDx * uvDy.x) * orientation;
	vec3 alongRing = (perpendicularDy * uvDx.y + perpendicularDx * uvDy.y) * orientation;
	float lengthAround = dot(alongAround, alongAround);
	float lengthRing = dot(alongRing, alongRing);
	if (lengthAround < 1.0e-20 || lengthRing < 1.0e-20) {
		return normal;
	}

	alongAround *= inversesqrt(lengthAround);
	alongRing *= inversesqrt(lengthRing);
	// The scan's +y is up the image, which is down the trunk.
	vec2 tilt = tangentNormal.xy * strength;
	return normalize(tilt.x * alongAround - tilt.y * alongRing + tangentNormal.z * normal);
}

#endif
