// Minimal PBR helpers: GGX specular, Smith visibility, Schlick Fresnel.
// All radiometry is in linear HDR; callers multiply by sun illuminance.
#ifndef PBR_GLSL
#define PBR_GLSL

const float PBR_PI = 3.14159265359;

float fresnelSchlickScalar(float cosTheta, float f0) {
	return f0 + (1.0 - f0) * pow(1.0 - clamp(cosTheta, 0.0, 1.0), 5.0);
}

// Roughness-aware Fresnel for ambient / environment reflection.
float fresnelSchlickRoughness(float cosTheta, float f0, float roughness) {
	float grazing = max(1.0 - roughness, f0);
	return f0 + (grazing - f0) * pow(1.0 - clamp(cosTheta, 0.0, 1.0), 5.0);
}

float distributionGgx(float nDotH, float alpha) {
	float alphaSquared = alpha * alpha;
	float denominator = nDotH * nDotH * (alphaSquared - 1.0) + 1.0;

	return alphaSquared / (PBR_PI * denominator * denominator);
}

// Height-correlated Smith visibility (already includes 1 / (4 nl nv)).
float visibilitySmithGgx(float nDotL, float nDotV, float alpha) {
	float alphaSquared = alpha * alpha;
	float lambdaV = nDotL * sqrt(nDotV * nDotV * (1.0 - alphaSquared) + alphaSquared);
	float lambdaL = nDotV * sqrt(nDotL * nDotL * (1.0 - alphaSquared) + alphaSquared);

	return 0.5 / max(lambdaV + lambdaL, 1e-4);
}

// Specular BRDF * cos(theta_l) for a dielectric. Returns the scalar reflectance.
float specularGgx(vec3 normal, vec3 viewDir, vec3 lightDir, float roughness, float f0) {
	vec3 halfVector = normalize(viewDir + lightDir);
	float nDotL = max(dot(normal, lightDir), 0.0);
	float nDotV = max(dot(normal, viewDir), 1e-3);
	float nDotH = max(dot(normal, halfVector), 0.0);
	float vDotH = max(dot(viewDir, halfVector), 0.0);
	float alpha = max(roughness * roughness, 0.002);

	float distribution = distributionGgx(nDotH, alpha);
	float visibility = visibilitySmithGgx(nDotL, nDotV, alpha);
	float fresnel = fresnelSchlickScalar(vDotH, f0);

	return distribution * visibility * fresnel * nDotL;
}

#endif
