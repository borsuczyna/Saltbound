// Hillaire 2020 "A Scalable and Production Ready Sky and Atmosphere Rendering Technique".
// Shared library: parameters, LUT parameterizations, ray marching helpers, public lookups.
//
// Units: km inside the atmosphere math, meters for world positions. Y up. Planet centre at world (0,-R,0).
// ALL LUTs store radiance per unit solar illuminance (E = 1, white). Lookup functions multiply by G.sunIrr.rgb.
//  -> keeps rgba16f in range and lets sun colour/intensity change without regenerating the LUTs.
//
// Numerical note: everything is parameterised by ALTITUDE above the ground (km), not radius, because
// float32 cannot represent R + 1.75 m (R = 6360 km). r^2 - R^2 is always computed as alt*(2R+alt).
#ifndef ATMOSPHERE_GLSL
#define ATMOSPHERE_GLSL
#include "bindings.glsl"

const float ATMO_PI = 3.14159265358979;

// ---- Medium parameters (per km) ----
const vec3  ATMO_RAYLEIGH_SCAT   = vec3(5.802e-3, 13.558e-3, 33.1e-3);
const float ATMO_RAYLEIGH_H      = 8.0;
const float ATMO_MIE_SCAT        = 25.0e-3;
const float ATMO_MIE_EXT         = 27.5e-3;
const float ATMO_MIE_H           = 3.0;
const float ATMO_MIE_G           = 0.8;
const float ATMO_MIE_G_BROAD     = 0.3;
const float ATMO_MIE_BROAD_WEIGHT = 0.5;
const vec3  ATMO_OZONE_ABS       = vec3(0.325e-3, 0.94e-3, 0.043e-3);

// ---- LUT resolutions ----
const vec2  ATMO_TRANSMITTANCE_RES = vec2(256.0, 64.0);
const vec2  ATMO_MULTISCAT_RES     = vec2(32.0, 32.0);
const vec2  ATMO_SKYVIEW_RES       = vec2(192.0, 108.0);
const float ATMO_AERIAL_SLICES     = 32.0;

// ---------------------------------------------------------------------------------------------
// Geometry (altitude based)
// ---------------------------------------------------------------------------------------------
float atmoHeightTop() { return G.atmo.y - G.atmo.x; }                        // atmosphere thickness (km)
float atmoCross(float alt) { return alt * (2.0 * G.atmo.x + alt); }          // r^2 - R^2
float atmoCamAlt() {                                                         // camera altitude (km)
    return clamp(max(G.camPos.y, 0.5) * 0.001, 0.0, atmoHeightTop() - 0.01);
}

// distance (km) along ray from altitude alt, cos-zenith mu, to the atmosphere top
float atmoDistTop(float alt, float mu) {
    alt = clamp(alt, 0.0, atmoHeightTop());
    float r = G.atmo.x + alt;
    float rmu = r * mu;
    float c2 = (atmoHeightTop() - alt) * (G.atmo.y + r);   // T^2 - r^2
    float s = sqrt(max(rmu * rmu + c2, 0.0));
    return rmu > 0.0 ? c2 / max(rmu + s, 1e-6) : (-rmu + s);
}

// distance (km) to the planet surface, or -1 if the ray misses it
float atmoDistGround(float alt, float mu) {
    if (mu >= 0.0) return -1.0;
    float r = G.atmo.x + alt;
    float rmu = r * mu;
    float c = atmoCross(alt);
    float disc = rmu * rmu - c;
    if (disc < 0.0) return -1.0;
    return c / (-rmu + sqrt(disc));       // smaller root, cancellation free
}

// altitude after marching t km along a ray (start altitude alt, start cos-zenith mu)
float atmoAltAfter(float alt, float mu, float t) {
    float R = G.atmo.x;
    float r = R + alt;
    float q = atmoCross(alt) + t * t + 2.0 * r * mu * t;       // r'^2 - R^2
    float rn = sqrt(max(R * R + q, 1.0));
    return max(q / (rn + R), 0.0);
}

// Soft visibility of the sun from a point (planet shadow with sun-disc penumbra).
// mu = cosine between local vertical and sun direction.
float atmoPlanetVisibility(float alt, float mu) {
    float r = G.atmo.x + alt;
    float muH = -sqrt(max(atmoCross(alt), 0.0)) / r;           // horizon cosine
    float sr = max(G.sunIrr.w, 1e-4);
    return smoothstep(muH - sr, muH + sr, mu);
}

// ---------------------------------------------------------------------------------------------
// Medium
// ---------------------------------------------------------------------------------------------
void atmoMedium(float alt, out vec3 scatR, out float scatM, out vec3 ext) {
    alt = max(alt, 0.0);
    float dR = exp(-alt / ATMO_RAYLEIGH_H);
    float dM = exp(-alt / ATMO_MIE_H);
    float dO = clamp(alt < 25.0 ? alt / 15.0 - 2.0 / 3.0 : -alt / 15.0 + 8.0 / 3.0, 0.0, 1.0);
    scatR = ATMO_RAYLEIGH_SCAT * dR;
    scatM = ATMO_MIE_SCAT * dM;
    ext = scatR + vec3(ATMO_MIE_EXT * dM) + ATMO_OZONE_ABS * dO;
}

float atmoRayleighPhase(float c) { return 3.0 / (16.0 * ATMO_PI) * (1.0 + c * c); }
float atmoHenyeyGreenstein(float c, float g) {
    return (1.0 - g * g) / (4.0 * ATMO_PI * pow(max(1.0 + g * g - 2.0 * g * c, 1e-4), 1.5));
}
// Hazy tropical aerosol: narrow forward lobe (sun glow) plus a broad lobe that spreads warm light over the sky.
float atmoMiePhase(float c) {
    return mix(atmoHenyeyGreenstein(c, ATMO_MIE_G), atmoHenyeyGreenstein(c, ATMO_MIE_G_BROAD), ATMO_MIE_BROAD_WEIGHT);
}

// ---------------------------------------------------------------------------------------------
// Generic helpers
// ---------------------------------------------------------------------------------------------
vec2 atmoUnitToSubUv(vec2 u, vec2 res) { return (u * (res - 1.0) + 0.5) / res; }
vec2 atmoSubUvToUnit(vec2 uv, vec2 res) { return (uv - 0.5 / res) / (1.0 - 1.0 / res); }

// ---------------------------------------------------------------------------------------------
// Transmittance LUT (256x64): u = x_mu (distance to top, normalised), v = x_r (horizon distance, normalised)
// ---------------------------------------------------------------------------------------------
vec2 atmoTransmittanceUV(float alt, float mu) {
    alt = clamp(alt, 0.0, atmoHeightTop());
    mu = clamp(mu, -1.0, 1.0);
    float Htop = atmoHeightTop();
    float H = sqrt(max(Htop * (G.atmo.y + G.atmo.x), 0.0));
    float rho = sqrt(max(atmoCross(alt), 0.0));
    float dmin = Htop - alt;
    float dmax = rho + H;
    float d = atmoDistTop(alt, mu);
    float xmu = clamp((d - dmin) / max(dmax - dmin, 1e-4), 0.0, 1.0);
    float xr = clamp(rho / H, 0.0, 1.0);
    return atmoUnitToSubUv(vec2(xmu, xr), ATMO_TRANSMITTANCE_RES);
}

void atmoTransmittanceFromUV(vec2 uv, out float alt, out float mu) {
    vec2 x = clamp(atmoSubUvToUnit(uv, ATMO_TRANSMITTANCE_RES), 0.0, 1.0);
    float R = G.atmo.x, T = G.atmo.y;
    float Htop = T - R;
    float H = sqrt(max(Htop * (T + R), 0.0));
    float rho = H * x.y;
    alt = rho * rho / (sqrt(rho * rho + R * R) + R);
    float r = R + alt;
    float dmin = Htop - alt;
    float dmax = rho + H;
    float d = dmin + x.x * (dmax - dmin);
    mu = d <= 1e-5 ? 1.0 : clamp(((Htop - alt) * (T + r) - d * d) / (2.0 * r * d), -1.0, 1.0);
}

// PUBLIC: transmittance from a point at altitude heightKm (km above sea level/ground) to the top
// of the atmosphere along a direction with cosine sunCosZenith vs. local vertical. No planet shadow.
vec3 atmoSunTransmittance(float heightKm, float sunCosZenith) {
    return texture(uTransmittance, atmoTransmittanceUV(heightKm, sunCosZenith)).rgb;
}

// PUBLIC: direct sun illuminance (rgb) on a horizontal-orthogonal-to-sun surface at sea level.
// Multiply by max(dot(n, sunDir),0) * albedo/pi in the caller.
vec3 atmoSunIlluminanceAtGround(float sunY) {
    float sr = max(G.sunIrr.w, 1e-4);
    float cut = smoothstep(-sr, sr, sunY);
    return G.sunIrr.rgb * atmoSunTransmittance(0.0, sunY) * cut;
}

// ---------------------------------------------------------------------------------------------
// Multi-scattering LUT (32x32): u = cosSunZenith*0.5+0.5, v = altitude / atmosphere height
// ---------------------------------------------------------------------------------------------
vec2 atmoMultiScatUV(float alt, float cosSun) {
    vec2 x = vec2(clamp(cosSun * 0.5 + 0.5, 0.0, 1.0), clamp(alt / atmoHeightTop(), 0.0, 1.0));
    return atmoUnitToSubUv(x, ATMO_MULTISCAT_RES);
}
void atmoMultiScatFromUV(vec2 uv, out float alt, out float cosSun) {
    vec2 x = clamp(atmoSubUvToUnit(uv, ATMO_MULTISCAT_RES), 0.0, 1.0);
    cosSun = x.x * 2.0 - 1.0;
    alt = x.y * atmoHeightTop();
}
vec3 atmoMultiScat(float alt, float cosSun) {
    return texture(uMultiScat, atmoMultiScatUV(alt, cosSun)).rgb;
}

// ---------------------------------------------------------------------------------------------
// Sky-view LUT (192x108). Frame: vertical = +Y, sun horizontal azimuth = +X.
//  v: 0 = zenith, 0.5 = geometric horizon (concentrated by squaring), 1 = nadir
//  u: sqrt((1-cos(azimuth rel. to sun))/2), 0 = toward sun azimuth, 1 = away
// ---------------------------------------------------------------------------------------------
vec3 atmoSkyViewDirFromUV(vec2 uv, float alt) {
    vec2 x = clamp(atmoSubUvToUnit(uv, ATMO_SKYVIEW_RES), 0.0, 1.0);
    float Vh = sqrt(max(atmoCross(alt), 0.0));
    float beta = atan(G.atmo.x, max(Vh, 1e-4));           // angle between nadir and horizon
    float zha = ATMO_PI - beta;                            // zenith angle of horizon
    float theta;
    if (x.y < 0.5) { float c = 1.0 - 2.0 * x.y; theta = zha * (1.0 - c * c); }
    else           { float c = 2.0 * x.y - 1.0; theta = zha + beta * c * c; }
    float cosPhi = 1.0 - 2.0 * x.x * x.x;
    float sinPhi = sqrt(max(1.0 - cosPhi * cosPhi, 0.0));
    float st = sin(theta);
    return vec3(st * cosPhi, cos(theta), st * sinPhi);
}

vec2 atmoSkyViewUV(vec3 dir, float alt) {
    float Vh = sqrt(max(atmoCross(alt), 0.0));
    float beta = atan(G.atmo.x, max(Vh, 1e-4));
    float zha = ATMO_PI - beta;
    float theta = acos(clamp(dir.y, -1.0, 1.0));
    float v;
    if (theta < zha) v = 0.5 * (1.0 - sqrt(max(1.0 - theta / zha, 0.0)));
    else             v = 0.5 + 0.5 * sqrt(clamp((theta - zha) / beta, 0.0, 1.0));
    vec2 sunH = vec2(G.sunDir.x, G.sunDir.z);
    float sl = length(sunH);
    sunH = sl > 1e-4 ? sunH / sl : vec2(1.0, 0.0);
    vec2 dH = vec2(dir.x, dir.z);
    float dl = length(dH);
    float cosPhi = dl > 1e-5 ? dot(dH / dl, sunH) : 1.0;
    float u = sqrt(clamp(0.5 * (1.0 - cosPhi), 0.0, 1.0));
    return atmoUnitToSubUv(vec2(u, v), ATMO_SKYVIEW_RES);
}

// ---------------------------------------------------------------------------------------------
// Ray marching shared by sky-view and aerial LUTs. Returns inscattered radiance (E = 1).
//   alt: start altitude (km); dir: view dir (any frame where +Y is up); sunD: sun dir in same frame.
//   tMax: km to integrate; quad: quadratic step distribution (fine near the origin).
// ---------------------------------------------------------------------------------------------
vec3 atmoMarch(float alt, vec3 dir, vec3 sunD, float tMax, int steps, bool quad, out vec3 throughput) {
    float R = G.atmo.x;
    float r0 = R + alt;
    float rmuSun0 = r0 * sunD.y;
    float cosVS = dot(dir, sunD);
    float phR = atmoRayleighPhase(cosVS);
    float phM = atmoMiePhase(cosVS);
    vec3 L = vec3(0.0);
    vec3 thr = vec3(1.0);
    float tPrev = 0.0;
    for (int s = 0; s < steps; ++s) {
        float f = float(s + 1) / float(steps);
        if (quad) f *= f;
        float t1 = tMax * f;
        float dt = t1 - tPrev;
        float tm = tPrev + 0.5 * dt;
        tPrev = t1;
        float as = atmoAltAfter(alt, dir.y, tm);
        vec3 scatR, ext; float scatM;
        atmoMedium(as, scatR, scatM, ext);
        float muS = clamp((rmuSun0 + tm * cosVS) / (R + as), -1.0, 1.0);
        float vis = atmoPlanetVisibility(as, muS);
        vec3 sunT = atmoSunTransmittance(as, muS);
        vec3 ms = atmoMultiScat(as, muS);
        vec3 S = (scatR * phR + vec3(scatM * phM)) * sunT * vis + (scatR + vec3(scatM)) * ms;
        vec3 stepT = exp(-ext * dt);
        L += thr * (S - S * stepT) / max(ext, vec3(1e-8));
        thr *= stepT;
    }
    throughput = thr;
    return L;
}

// Lambertian ground bounce seen along a ray that hits the planet at distance tG (E = 1).
vec3 atmoGroundLuminance(float alt, vec3 dir, vec3 sunD, float tG, vec3 thr) {
    float R = G.atmo.x;
    float muSg = clamp(((R + alt) * sunD.y + tG * dot(dir, sunD)) / R, -1.0, 1.0);
    return thr * atmoSunTransmittance(0.0, muSg) * max(muSg, 0.0) * (G.atmo.w / ATMO_PI);
}

// ---------------------------------------------------------------------------------------------
// Camera ray from screen uv (0..1, y down as gl_FragCoord). Used by sky and aerial LUT.
// ---------------------------------------------------------------------------------------------
vec3 atmoRayDir(vec2 uv) {
    vec4 p = G.invViewProj * vec4(uv * 2.0 - 1.0, 0.99, 1.0);
    return normalize(p.xyz / p.w - G.camPos.xyz);
}

// ---------------------------------------------------------------------------------------------
// PUBLIC lookups
// ---------------------------------------------------------------------------------------------
vec3 atmoSkyRadiance(vec3 dir) {
    vec3 daylight = textureLod(uSkyView, atmoSkyViewUV(dir, atmoCamAlt()), 0.0).rgb;
    float night = 1.0 - smoothstep(-0.20, -0.035, G.sunDir.y);
    float moon = max(dot(-G.sunDir.xyz,dir),0.0);
    // Broad moonlit sky is projected into the existing SH lighting field.
    vec3 fill = mix(vec3(0.005,0.008,0.015), vec3(0.0013,0.0025,0.006), clamp(dir.y,0.0,1.0));
    fill += vec3(0.016,0.022,0.032) * pow(moon,48.0);
    return daylight * G.sunIrr.rgb * G.environment.y + fill * night * G.environment.x;
}

vec3 atmoSunDisk(vec3 dir) {
    float sr = max(G.sunIrr.w, 1e-4);
    vec3 sd = G.sunDir.xyz;
    float ang = atan(length(cross(dir, sd)), dot(dir, sd));     // stable for tiny angles
    float rho = ang / sr;
    if (rho >= 1.0) return vec3(0.0);
    const float u = 0.6;                                         // linear limb darkening
    float mu = sqrt(max(1.0 - rho * rho, 0.0));
    float limb = (1.0 - u * (1.0 - mu)) / (1.0 - u / 3.0);
    float edge = 1.0 - smoothstep(0.85, 1.0, rho);
    float alt = atmoCamAlt();
    float Vh = sqrt(max(atmoCross(alt), 0.0));
    float horizonCos = -Vh / (G.atmo.x + alt);
    float mask = smoothstep(horizonCos - 0.0004, horizonCos + 0.0004, dir.y);
    vec3 T = atmoSunTransmittance(alt, dir.y);
    vec3 L = G.sunIrr.rgb / (ATMO_PI * sr * sr) * (limb * edge * mask) * T;
    return min(L, vec3(60000.0));                                // stay inside fp16
}

// ---- Aerial perspective froxels (32^3): z -> distance = Dmax * z^2 (z = (k+0.5)/32 at slice centres)
float atmoAerialSliceDist(float k) {
    float z = (k + 0.5) / ATMO_AERIAL_SLICES;
    return G.atmo.z * z * z;
}

void atmoAerial(vec2 screenUV, float distMeters, out vec3 inscatter, out vec3 transmittance) {
    float Dmax = max(G.atmo.z, 1.0);
    float z = sqrt(clamp(distMeters / Dmax, 0.0, 1.0));
    vec4 s = texture(uAerial, vec3(screenUV, z));
    float z0 = 0.5 / ATMO_AERIAL_SLICES;
    float d0 = Dmax * z0 * z0;
    float f = clamp(distMeters / d0, 0.0, 1.0);                  // fade to (0, 1) before first slice
    inscatter = max(s.rgb, vec3(0.0)) * G.sunIrr.rgb * f;
    transmittance = vec3(mix(1.0, s.a, f));
}

// ---- L2 spherical harmonics (real basis; order: Y00, Y1-1(y), Y10(z), Y11(x), Y2-2(xy), Y2-1(yz), Y20, Y21(xz), Y22)
void atmoShBasis(vec3 d, out float b[9]) {
    b[0] = 0.282095;
    b[1] = 0.488603 * d.y;
    b[2] = 0.488603 * d.z;
    b[3] = 0.488603 * d.x;
    b[4] = 1.092548 * d.x * d.y;
    b[5] = 1.092548 * d.y * d.z;
    b[6] = 0.315392 * (3.0 * d.z * d.z - 1.0);
    b[7] = 1.092548 * d.x * d.z;
    b[8] = 0.546274 * (d.x * d.x - d.y * d.y);
}

// cosine-convolved irradiance / pi (diffuse ambient radiance equivalent) for normal n
vec3 atmoShIrradiance(vec3 n) {
    float b[9];
    atmoShBasis(n, b);
    const float k[9] = float[9](1.0, 2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.25, 0.25, 0.25, 0.25, 0.25);
    vec3 r = vec3(0.0);
    for (int i = 0; i < 9; ++i) r += uSH.shCoef[i].rgb * (b[i] * k[i]);
    return max(r, vec3(0.0));
}

// Radiance of the uniform ground the sky SH assumes below the horizon (stored in the .w channels).
vec3 atmoGroundRadiance() {
    return vec3(uSH.shCoef[0].w, uSH.shCoef[1].w, uSH.shCoef[2].w);
}

// Cosine-convolved irradiance / pi of the sky alone (upper hemisphere, no ground term). The ground
// only projects onto Y00 and Y1-1: its basis integrals over the lower hemisphere are 2pi*0.282095
// and -pi*0.488603. Global illumination replaces the ground with the traced terrain.
vec3 atmoSkyIrradiance(vec3 n) {
    float b[9];
    atmoShBasis(n, b);
    const float k[9] = float[9](1.0, 2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.25, 0.25, 0.25, 0.25, 0.25);
    vec3 ground = atmoGroundRadiance();
    vec3 r = vec3(0.0);
    for (int i = 0; i < 9; ++i) r += uSH.shCoef[i].rgb * (b[i] * k[i]);
    r -= ground * (1.7724539 * b[0] * k[0] - 1.5349850 * b[1] * k[1]);
    return max(r, vec3(0.0));
}

#endif
