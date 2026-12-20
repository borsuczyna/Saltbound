// Bump mapping without tangents (Mikkelsen, "Bump Mapping Unparametrized Surfaces on the GPU",
// 2010): a height field given by its gradient in some surface coordinates (u, v) perturbs the
// normal through the screen derivatives of the position and of (u, v). Heights in metres.
#ifndef FLORA_BUMP_GLSL
#define FLORA_BUMP_GLSL

// `gradient` = (dh/du, dh/dv); `uvDx`, `uvDy` the screen derivatives of (u, v) (wrap-corrected).
vec3 floraBumpNormal(vec3 position, vec3 normal, vec2 gradient, vec2 uvDx, vec2 uvDy) {
	vec3 positionDx = dFdx(position);
	vec3 positionDy = dFdy(position);
	vec3 r1 = cross(positionDy, normal);
	vec3 r2 = cross(normal, positionDx);
	float determinant = dot(positionDx, r1);
	if (abs(determinant) < 1.0e-12) {
		return normal;
	}

	float heightDx = dot(gradient, uvDx);
	float heightDy = dot(gradient, uvDy);
	vec3 surfaceGradient = sign(determinant) * (heightDx * r1 + heightDy * r2);
	return normalize(abs(determinant) * normal - surfaceGradient);
}

#endif
