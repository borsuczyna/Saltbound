// Tone mapping operators and the sRGB transfer function.
// All operators take exposed, linear Rec.709 / sRGB-primaries HDR and return LINEAR
// display colour in 0..1; apply linearToSrgb() afterwards.

#ifndef TONEMAP_GLSL
#define TONEMAP_GLSL

// ---- AgX (Troy Sobotka), polynomial approximation of the base contrast curve ----

const mat3 SRGB_TO_REC2020 = mat3(
	vec3(0.6274, 0.0691, 0.0164),
	vec3(0.3293, 0.9195, 0.0880),
	vec3(0.0433, 0.0113, 0.8956));

const mat3 REC2020_TO_SRGB = mat3(
	vec3( 1.6605, -0.1246, -0.0182),
	vec3(-0.5876,  1.1329, -0.1006),
	vec3(-0.0728, -0.0083,  1.1187));

const mat3 AGX_INSET = mat3(
	vec3(0.856627153315983, 0.137318972929847, 0.11189821299995),
	vec3(0.0951212405381588, 0.761241990602591, 0.0767994186031903),
	vec3(0.0482516061458583, 0.101439036467562, 0.811302368396859));

const mat3 AGX_OUTSET = mat3(
	vec3( 1.1271005818144368, -0.1413297634984383, -0.14132976349843826),
	vec3(-0.11060664309660323, 1.157823702216272, -0.11060664309660294),
	vec3(-0.016493938717834573, -0.016493938717834257, 1.2519364065950405));

const float AGX_MIN_EV = -12.47393;
const float AGX_MAX_EV = 4.026069;

// Look: mild "punchy-neutral" (between Troy's Base and Punchy).
const float AGX_LOOK_SLOPE = 1.0;
const float AGX_LOOK_POWER = 1.08;
const float AGX_LOOK_SATURATION = 0.95;

vec3 agxContrastCurve(vec3 x)
{
	vec3 x2 = x * x;
	vec3 x4 = x2 * x2;

	return 15.5 * x4 * x2
		- 40.14 * x4 * x
		+ 31.96 * x4
		- 6.868 * x2 * x
		+ 0.4298 * x2
		+ 0.1191 * x
		- 0.00232;
}

vec3 agxLook(vec3 color)
{
	float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));

	color = pow(max(color * AGX_LOOK_SLOPE, vec3(0.0)), vec3(AGX_LOOK_POWER));

	return luma + AGX_LOOK_SATURATION * (color - luma);
}

vec3 tonemapAgx(vec3 color)
{
	color = AGX_INSET * (SRGB_TO_REC2020 * color);

	color = max(color, vec3(1e-10));
	color = clamp((log2(color) - AGX_MIN_EV) / (AGX_MAX_EV - AGX_MIN_EV), 0.0, 1.0);

	color = agxLook(agxContrastCurve(color));

	color = AGX_OUTSET * color;
	color = pow(max(color, vec3(0.0)), vec3(2.2));

	return clamp(REC2020_TO_SRGB * color, 0.0, 1.0);
}

// ---- ACES filmic approximation (Narkowicz) ----

vec3 tonemapAces(vec3 color)
{
	vec3 mapped = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);

	return clamp(mapped, 0.0, 1.0);
}

// ---- sRGB OETF ----

vec3 linearToSrgb(vec3 linearColor)
{
	vec3 clamped = clamp(linearColor, 0.0, 1.0);
	vec3 low = clamped * 12.92;
	vec3 high = 1.055 * pow(clamped, vec3(1.0 / 2.4)) - 0.055;

	return mix(high, low, lessThanEqual(clamped, vec3(0.0031308)));
}

#endif
