// Shared global descriptor set (set 0). EVERY shader includes this file.
// Unused declarations are harmless. All images are kept in VK_IMAGE_LAYOUT_GENERAL.
// World: meters, Y up, sea level Y=0. Sim domain covers world XZ in [-size/2, size/2]^2,
// uv = xz/size + 0.5, texel i <-> uv=(i+0.5)/N.
#ifndef BINDINGS_GLSL
#define BINDINGS_GLSL

layout(set=0, binding=0, std140) uniform Globals {
    mat4 view; mat4 proj; mat4 viewProj; mat4 invViewProj; mat4 prevViewProj;
    vec4 camPos;     // xyz world, w = time (s)
    vec4 sunDir;     // xyz unit vector TOWARDS the sun
    vec4 sunIrr;     // rgb = top-of-atmosphere solar illuminance, w = sun angular radius (rad)
    vec4 screen;     // width, height, 1/width, 1/height
    vec4 sim;        // x = domain size m, y = N cells, z = cell size m, w = sim dt (s)
    vec4 sea;        // x = sea level (0), y = camera underwater (0/1), z = exposure, w = frame index
    vec4 oceanCfg;   // x,y,z = tile length (m) of FFT cascade 0,1,2 ; w = ocean time scale
    vec4 atmo;       // x = planet radius km, y = atmosphere top radius km, z = aerial LUT max dist (m), w = ground albedo
    vec4 misc;       // x = debug mode, y = jitter.x (ndc), z = jitter.y (ndc), w = water surface Y at camera
    vec4 tracing;    // x = heightfield global illumination, y = optional glossy paths, z = screen-space AO, w = AO radius (m)
    vec4 rock;       // xyz = optional reference boulder centre, w = enabled
    vec4 environment; // moon power, sky intensity, swell rotation (rad), cross sea
    vec4 detail;     // fine sand relief window: xy = centre (m), z = size (m), w = texels per side (0 = off)
    vec4 giNear;     // xy = world XZ corner of the near GI level, z = its extent (m), w = current history parity
    vec4 beach;      // mineral contrast, wind ripples, debris density, residual film
    vec4 simGrid;    // x = water cells per side, y = water cell size (m), z = foam drift blend, w = parity mask of the simulation images (bits)
} G;
layout(set=0, binding=140) uniform sampler2D uMinerals;
layout(set=0, binding=141) uniform sampler2D uSandRelief;
layout(set=0, binding=142) uniform sampler2D uRestHeight;

layout(push_constant) uniform PC { vec4 p0; vec4 p1; vec4 p2; vec4 p3; } pc;

// ---- Atmosphere LUTs (written by compute, sampled by render) ----
layout(set=0, binding=1) uniform sampler2D  uSkyView;        // rgba16f 192x108
layout(set=0, binding=2) uniform sampler2D  uTransmittance;  // rgba16f 256x64
layout(set=0, binding=3) uniform sampler2D  uMultiScat;      // rgba16f 32x32
layout(set=0, binding=4) uniform sampler3D  uAerial;         // rgba16f 32x32x32 : rgb inscatter, a transmittance (mean)
layout(set=0, binding=5, std430) buffer SkySH { vec4 shCoef[9]; } uSH;   // L2 SH of sky radiance (rgb), cosine-convolved NOT applied
layout(set=0, binding=6, rgba16f) uniform image2D   iTransmittance;
layout(set=0, binding=7, rgba16f) uniform image2D   iMultiScat;
layout(set=0, binding=8, rgba16f) uniform image2D   iSkyView;
layout(set=0, binding=9, rgba16f) uniform image3D   iAerial;

// ---- Ocean FFT (3 cascades as array layers, 256x256) ----
layout(set=0, binding=10, std430) buffer OceanH0 { vec4 h0[]; } uH0;     // index = cascade*N*N + y*N + x ; xy = h0(k), zw = conj(h0(-k)) (k grid is fft-shifted: kx=2pi*(x-N/2)/L)
layout(set=0, binding=11, rgba32f) uniform image2DArray iOceanSpec;      // xy = complex1 (height + i*Dx), zw = complex2 (Dz + i*0)
layout(set=0, binding=12, rgba16f) uniform image2DArray iOceanDisp;      // xyz = displacement (x,y,z) meters, w = foam/jacobian energy
layout(set=0, binding=13, rgba16f) uniform image2DArray iOceanNorm;      // xy = surface slope dh/dx, dh/dz ; z = unused ; w = unused
layout(set=0, binding=14) uniform sampler2DArray uOceanDisp;
layout(set=0, binding=15) uniform sampler2DArray uOceanNorm;

// The water, its surf and the sand (swash core) live in bindings 150-169: see sim_images.glsl,
// sim_params.glsl, sim_state.glsl and sand_tiles.glsl (159).
layout(set=0, binding=32, std430) buffer Counters { uint c[16]; } uCnt;  // [0]=removed sand (fixed point 1e-6 m^3), [1]=deposited, [4]/[5]=deepest water / fastest deep flow (float bits), [8]=luminance
layout(set=0, binding=33) uniform sampler2D uSceneColor;  // copy of HDR scene before water
layout(set=0, binding=34) uniform sampler2D uSceneDepth;  // copy of depth (device depth 0..1, reversed-Z NOT used: standard)
layout(set=0, binding=35, r16f) uniform image2D iCaustics;
layout(set=0, binding=36) uniform sampler2D uCaustics;
layout(set=0, binding=37) uniform sampler2D uPostA;       // post chain inputs
layout(set=0, binding=38) uniform sampler2D uPostB;
layout(set=0, binding=39, rgba16f) uniform image2D iPostA;
layout(set=0, binding=40, rgba16f) uniform image2D iPostB;

// ---- A1 ----
// Ocean image channel layout (supersedes the comments of bindings 12/13); both arrays carry full mip chains:
//   iOceanDisp / uOceanDisp : xyz = displacement (x,y,z) m, w = unused (0)
//   iOceanNorm / uOceanNorm : xy = slope dh/dx, dh/dz ; z = FOAM ; w = slope energy dh/dx^2 + dh/dz^2
// Sampled with a trilinear + anisotropic repeat sampler. Debug views via G.misc.x 10..15 (see shaders/ocean/ocean_debug.glsl).
// (bindings 41-49 reserved for A1, none used)

// ---- A4 ----
// Heightfield global illumination clipmap (see shaders/lighting/gi_common.glsl for the layer layout).
layout(set=0, binding=70, rgba16f) uniform image2DArray iGiRadiance;
layout(set=0, binding=71) uniform sampler2DArray uGiRadiance;
layout(set=0, binding=72, rgba16f) uniform image2DArray iGiCache;
layout(set=0, binding=73) uniform sampler2DArray uGiCache;
// Opaque-pass indirect light (rgb) and albedo luminance (a), modulated by screen-space AO.
layout(set=0, binding=74) uniform sampler2D uSceneAmbient;
layout(set=0, binding=75, rgba16f) uniform image2D iSceneHdr;
// ---- A5 ---- (TAA, reserved range 80-89)
layout(set=0, binding=80) uniform sampler2D uTaaHistory;    // previous resolved HDR (rgb), a = linear depth
layout(set=0, binding=81, rgba16f) uniform image2D iTaaHistoryNext;
layout(set=0, binding=82) uniform sampler2D uTaaDepth;      // copy of depth AFTER the water pass
layout(set=0, binding=83, rgba16f) uniform image2D iTaaOutput;  // sharpened resolve, copied back to scene colour
// ---- /A5 ----

// ---- Sand (95-109): height changes for the fine relief, granular particles, held clumps ----
// The fine relief around the visitor is read through shaders/common/sand_relief.glsl (bindings 160
// and 162) and worked on by shaders/sim/sand_relief (161-165). Every binding below is declared in
// one place only.
// Height changes of grains and held sand, in steps of 1e-6 m over one relief texel (atomics, see
// sand_deposit.glsl): per texel slot of the fine relief, for the exact shape it shows, and per cell
// of the main grid, which takes them over first.
layout(set=0, binding=95, r32i) uniform iimage2D iSandFineChange;
layout(set=0, binding=96, r32i) uniform iimage2D iSandCellChange;
layout(set=0, binding=100, rgba32f) uniform image2DArray iClumpSurface; // held clump surfaces (see sand_clump.glsl)
layout(set=0, binding=101) uniform sampler2DArray uClumpSurface;
// Storage buffers 97 (particles), 98 (particle control), 99 (clumps) and 104 (clump density grids)
// are declared in sand_particles.glsl and sand_clump.glsl.
// Particle system buffers: 106 (compaction scratch), 107 (sun-space opacity map) and 109
// (per-particle lighting) are declared in sand_particles.glsl, 108 (surface layer grid) in
// shaders/sim/sand_particle_layer.glsl.

// ---- Audio (130-139): acoustic analysis of the water, see docs/audio.md ----
// Fixed-point received intensity per (ring, sector, feature); layout in shaders/audio/acoustic_layout.glsl.
layout(set=0, binding=130, std430) buffer AcousticBins { uint bins[]; } uAcoustic;
// ---- /Audio ----

// ---- Rocks (120-129): baked signed distance atlas, sim-grid rock heights, surface wetness ----
// See shaders/common/rock_field.glsl (the query API) and docs/sand_architecture.md ("Rocks").
// Storage buffers 120 (archetypes + instances) and 121 (acceleration grids) are declared there.
layout(set=0, binding=122) uniform sampler3D uRockSdf;                 // r16f atlas, 4 x 2 tiles of 128^3, local units
layout(set=0, binding=123, r16f) uniform image3D iRockSdf;             // written once by rock_bake.comp
layout(set=0, binding=126) uniform sampler2D uRockWetness;             // 8 x 8 tiles of 64^2 octahedral wetness [0,1]
layout(set=0, binding=127, r32f) uniform image2D iRockWetness;
// 215 (baked surface point and normal per archetype and wetness texel) is declared in rock_surface.glsl.

// ---- Body probes (170-179): sand and water questions of the body physics ----
// Storage buffers 170 (questions) and 171 (answers) are declared in shaders/physics/probes_common.glsl.

// ---- Ground cover (190-199): soil under the palm grove, litter, branches (docs/ground_cover.md) ----
// 190 uGroundMap, 191 uLitterMap, 196 GroundParams: shaders/common/ground_map.glsl.
// 192 uSoil[2], 193 iSoil[2] (soil tracer pair of the sand grid): shaders/common/ground_soil.glsl.
// 194 uLitterWash, 195 iLitterWash, 197 LitterDraw, 198 LitterMeshes: shaders/litter/litter_common.glsl.
// 199 uFloorAlbedo, 200 uFloorNormal, 201 uFloorSurface (forest floor scans):
// shaders/terrain/floor/floor_textures.glsl.
// ---- Soil carried by dug sand (210-214), see docs/swash_port.md ----
// 210 iSandCellSoil (soil of the sand laid on each cell of the main grid): shaders/common/sand_deposit.glsl.
// ---- Vegetation (180-189): palms, shrubs, grass and the sun shadow map, see docs/flora.md ----
// Storage buffers 180-183 (vertices, instances, models, visible list) are declared in
// shaders/flora/flora_common.glsl, 184 (frame state and indirect draws) in flora_frame.glsl,
// 185 (bend field) in flora_bend.glsl, 188 (how each plant stands on the ground) in flora_ground.glsl,
// 206 (shrubs and tussocks that fell apart this frame, read back) in flora_broken.glsl.
layout(set=0, binding=186) uniform sampler2DArrayShadow uSunShadow;   // d16, layer 0 plants, 1 rocks (sun_shadow.glsl)
layout(set=0, binding=187) uniform sampler2D uFloraCanopy;            // rgba8 over the domain (flora_canopy.glsl)
// 202 uBarkAlbedo, 203 uBarkNormal, 204 uBarkSurface (palm bark scan, 205 reserved):
// shaders/flora/flora_bark_textures.glsl.
// ---- /Vegetation ----

#endif
