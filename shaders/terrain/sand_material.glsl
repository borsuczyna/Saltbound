// Sand surface model: stitches the macro / meso / micro layers and the layered wet-sand
// model (dry -> damp -> saturated -> thin reflective film over visible grains) into the
// inputs of the lighting code. High-frequency layers are all pixel-footprint filtered.
#ifndef SAND_MATERIAL_GLSL
#define SAND_MATERIAL_GLSL

#include "sand_meso.glsl"
#include "sand_micro.glsl"
#include "water_film.glsl"

const vec3 SAND_ALBEDO_PALE = vec3(0.66, 0.545, 0.455);   // pale pink-cream
const vec3 SAND_ALBEDO_WARM = vec3(0.57, 0.455, 0.365);   // mineral-rich, slightly darker
const vec3 SAND_ALBEDO_SHELL = vec3(0.74, 0.655, 0.575);  // shell / quartz rich lighter patches
const vec3 SAND_MINERAL_TINT = vec3(0.62, 0.78, 0.9);     // heavy minerals are cooler, not orange

const float DRY_ROUGHNESS = 0.88;
const float DAMP_ROUGHNESS = 0.6;
const float SATURATED_ROUGHNESS = 0.45;

struct SandSurface {
	vec3 normal;            // shading normal with all relief
	vec3 specularNormal;    // smoother normal seen by the water film
	vec3 albedo;
	float roughness;
	float filmWeight;       // 0 = no water film, 1 = glossy film
	float wetness;          // overall darkening / gloss factor
	float occlusion;        // micro cavity occlusion
	float glintMask;
	vec2 glintTilt;
	float dryness;          // 1 = dry untouched sand (glints allowed)
};

#include "soil_material.glsl"

// Dry colour: pale pink-cream with large sediment regions; wet transforms are applied later.
vec3 dryBaseColor(SandField field, vec2 worldXZ) {
	vec3 color = mix(SAND_ALBEDO_PALE, SAND_ALBEDO_WARM, field.sedimentTint * 0.8);
	float shellPatch = smoothstep(0.25, 0.75, sandBandNoise(worldXZ, 2.4, 0.0, 6.0) + 0.5 * sandBandNoise(worldXZ, 0.7, 0.0, 7.0));
	color = mix(color, SAND_ALBEDO_SHELL, shellPatch * 0.55);
	color *= 1.0 - 0.07 * field.compaction;

	// Broad mottling: darker / lighter patches 0.2 - 4 m across, as in the reference footage.
	float mottle = 0.5 * sandGradientNoise(worldXZ / 0.28 + 50.0) + 0.7 * sandGradientNoise(worldXZ / 1.3 + 80.0) + 0.5 * sandGradientNoise(worldXZ / 4.5 + 20.0);
	color *= exp(0.1 * mottle);
	color = mix(color, color * SAND_MINERAL_TINT * 1.35, field.mineralRichness * 0.12);

	return color;
}

// Calibrated around the mean of Sand 03. Preserve slow colour changes from
// the simulated beach. A second rotated octave masks repetition and keeps
// larger mineral clusters visible from standing height.
struct SandScan {
	vec3 albedo;
	vec2 slope;
	float rough;
	float cavities;
};

SandScan sandScan(vec2 p, mat2 footprint, float pixel, SandField field) {
	mat2 rot = SAND_OCTAVE_ROTATION;
	vec2 tile = p * 0.5;
	mat2 grad = footprint * 0.5;
	float dust = textureGrad(uMinerals,tile,grad[0],grad[1]).r;
	vec2 veins = rot*p/5.3 + 0.35;
	float clusters = textureGrad(uMinerals,veins,rot*footprint[0]/5.3,rot*footprint[1]/5.3).r;
	vec3 relief = textureGrad(uSandRelief,tile,grad[0],grad[1]).rgb;
	float scale = G.beach.x * (1.0-smoothstep(0.012,0.038,pixel));
	float signal = (dust-0.384)*3.2 + (clusters-0.384)*2.65;
	// Mip averaging lowers variance. Bound the compensation so contrast
	// still falls at distance without promoting subpixel shimmer.
	signal *= mix(0.68,1.36,smoothstep(0.0007,0.006,pixel));
	float dark = 1.0-smoothstep(0.27,0.34,clusters);
	float shell = smoothstep(0.426,0.52,clusters);
	SandScan scan;
	scan.albedo = exp(clamp(signal*scale,-0.65,0.39)) *
			mix(vec3(1),vec3(0.65,0.71,0.79),dark*scale*(0.6+0.4*field.mineralRichness))
			* (1.0+scale*shell*vec3(0.12,0.15,0.20));
	// OpenGL normals, image rows increase along world +Z.
	scan.slope = (relief.rg-128.0/255.0) * vec2(-0.74,0.74) * scale;
	scan.rough = (relief.b-0.5)*scale;
	scan.cavities = 1.0-clamp(dark*scale*0.16,0.0,0.24);
	return scan;
}

// parallax: the forest floor may march into its height (the terrain; not particles and clumps).
SandSurface buildSandSurface(SandField field, vec2 worldXZ, float footprint, float fineFootprint, mat2 gradients, float wash, bool parallax) {
	SandScan scan = sandScan(worldXZ,gradients,fineFootprint,field);
	float damp = smoothstep(0.08, 0.5, field.moisture);
	float saturated = smoothstep(0.6, 0.95, field.moisture);

	float mesoHeight;
	vec2 mesoSlope = sandMesoSlope(field, worldXZ, footprint, mesoHeight);
	SandMicro micro = sandMicro(worldXZ, fineFootprint, field.mineralRichness);

	// Water film: thin, patchy; grains standing proud break through it.
	float thickness = field.waterDepth * (1.35 - 0.70*micro.filmBreak);
	float film = smoothstep(0.0002, 0.0016, thickness);
	// Smooth sheen follows the last inundation, not the water table.
	// Once the free surface covers the bed it owns the interface reflection.
	float mottling = sandBandNoise(worldXZ, 0.085, footprint, 8.0);
	// The gloss of a drained film breaks into sharp-edged mirror patches as it fades (water_film.glsl).
	// Retained water collects in small hollows after a wave. Never create
	// gloss on a dry bed from noise alone. Pressed areas drain more slowly.
	float depression = clamp(-mesoHeight*100.0 + 0.5-micro.filmBreak,-1.0,1.0);
	float retention = 1.0+0.30*depression+0.21*field.pressed-0.26*field.loose+0.17*mottling;
	float residual = pow(clamp(wash,0.0,1.0),1.0/max(retention,0.4));
	float sheen = filmMirrorCoverage(residual*G.beach.w,worldXZ,footprint);
	float exposed = 1.0 - smoothstep(0.0012, 0.010, field.waterDepth);
	film = max(film, sheen) * exposed;

	float microAmount = (1.0 - 0.55 * saturated) * (1.0 - 0.85 * film);
	float churn = max(field.loose,field.disturbance*(1.0-field.pressed));
	vec3 crumbs = sandNoiseDerivative(worldXZ/0.019 + 42.0) * grainFootprintFade(0.019,fineFootprint) * churn;
	vec2 grains = (micro.slope+scan.slope+crumbs.yz*0.052) * (1.0-0.45*field.pressed);
	vec2 detailSlope = mesoSlope * (1.0 - 0.8 * film) + grains * microAmount;
	vec2 totalSlope = field.baseSlope + detailSlope;
	vec2 smoothSlope = field.baseSlope + 0.25 * mesoSlope * (1.0 - film) + 0.055 * grains * film;

	SandSurface surface;
	surface.normal = normalize(vec3(-totalSlope.x, 1.0, -totalSlope.y));
	surface.specularNormal = normalize(vec3(-smoothSlope.x, 1.0, -smoothSlope.y));
	surface.filmWeight = film;
	surface.wetness = max(max(damp * 0.25, saturated * 0.48) * exposed, film);
	surface.occlusion = mix(1.0, micro.occlusion*scan.cavities, 1.0 - 0.5 * film);

	// Wet sand is darker AND more saturated (albedo raised to a power); grain contrast softens a little.
	vec3 dry = dryBaseColor(field, worldXZ) * vec3(1.05,0.943,0.87);
	dry *= mix(scan.albedo,vec3(1.0),0.38*film) * exp(0.22*crumbs.x);
	// Fine, warm mineral speckles remain readable between the grain and dune scales.
	float minerals = sandBandNoise(worldXZ, 0.026, fineFootprint, 2.0);
	dry *= vec3(1.0, 0.965, 0.91) * exp(0.13 * minerals + 0.09 * mottling);
	// Keep the mineral colours visible through the retreating film.
	vec3 wet = dry * mix(1.0, 0.72, damp) * mix(1.0, 0.81, saturated);
	wet *= mix(vec3(1.0), vec3(1.0, 0.97, 0.93), damp);
	float contrastKeep = mix(1.14, 0.87, damp);
	float shade = 1.0 + (micro.shade - 1.0) * contrastKeep;
	// Freshly exposed sand dries back towards the undisturbed beach colour.
	float cut = field.disturbance * (1.0 - film);
	surface.albedo = min(vec3(0.96),wet * shade * mix(1.0,0.87+0.07*minerals,cut));

	float roughness = mix(DRY_ROUGHNESS, DAMP_ROUGHNESS, damp);
	roughness = mix(roughness, SATURATED_ROUGHNESS, saturated);
	roughness = mix(roughness, 0.7, 0.2 * field.disturbance * (1.0 - damp));
	roughness += 0.04*(micro.shade-1.0)+0.29*scan.rough-0.085*field.pressed+0.05*field.loose;
	float filmRoughness = mix(0.03, 0.15, smoothstep(0.35, 0.95, micro.filmBreak));
	surface.roughness = mix(clamp(roughness, 0.4, 0.95), filmRoughness, film);

	surface.dryness = (1.0 - damp) * (1.0 - field.disturbance) * (1.0 - film);
	surface.glintMask = micro.glintMask;
	surface.glintTilt = micro.glintTilt;
	applySoil(surface, field, worldXZ, gradients, fineFootprint, damp, saturated, film, scan.albedo, parallax);

	return surface;
}

SandSurface buildSandSurface(SandField field, vec2 worldXZ, float footprint, float fineFootprint, mat2 gradients, float wash) {
	return buildSandSurface(field, worldXZ, footprint, fineFootprint, gradients, wash, true);
}

// Particle and held-clump fragments have divergent intersections and need
// explicit finite gradients instead of quad derivatives across silhouettes.
SandSurface buildSandSurface(SandField field, vec2 p, float footprint, float fine) {
	// A detached clump keeps its moisture, but cannot carry the beach's mirror film.
	return buildSandSurface(field,p,footprint,fine,mat2(max(fine,0.0001)),0.0,false);
}

// Sparse stable glints from flake grains. Clamped so they never bloom.
float sandGlint(SandSurface surface, vec3 viewDir, vec3 sunDir) {
	vec3 flakeNormal = normalize(surface.normal + vec3(surface.glintTilt.x, 0.0, surface.glintTilt.y));
	float alignment = max(dot(flakeNormal, normalize(viewDir + sunDir)), 0.0);

	return min(surface.glintMask * pow(alignment, 700.0) * 60.0, 2.0) * surface.dryness;
}

#endif
