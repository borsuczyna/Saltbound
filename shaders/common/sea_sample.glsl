// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/ocean/seaSample.ts
//
// The swell in GLSL, one function for the rim of the shallow water solver (water_continuity.comp)
// and for the open sea that the water pass draws: seaAt(), with the cnoidal profile, the
// wavenumber for a depth and the depth of the open sea. The components come from a swell stage
// of uSimParams (src/sim/water/longwaves.rs forms the phases in double precision). Saltbound's
// island has open sea all round, so the shelter of the swash cay is 1 everywhere; the swell runs
// in from the side its heading points away from.
//
// On top of the swell rides the big solitary wave of the panel: a sech^2 hump on the same heading,
// added to the elevation and the velocity, so it enters the solver through the same rim.
#ifndef SEA_SAMPLE_GLSL
#define SEA_SAMPLE_GLSL

#include "bindings.glsl"
#include "sim_params.glsl"

#define SEA_GRAVITY 9.81
// Highest nome q of the cnoidal profile (swash SWELL_PEAK): the solver has no dispersion to keep
// sharper crests steady, they would steepen into fronts too early.
#define SWELL_PEAK 0.15

float seaShelfDepth(int stage) { return uSimParams.swell[stage].heading.z; }
float seaFarDepth(int stage) { return uSimParams.swell[stage].heading.w; }

// Distance from the simulated square, zero inside.
float seaSquareDistance(vec2 xz) {
	return length(max(abs(xz) - vec2(0.5 * G.sim.x), vec2(0.0)));
}

// Depth of the open sea r metres beyond the simulated square: the shelf, falling to the far depth
// within 150 m. At the rim it meets the sea floor inside, which reaches the shelf all round.
float seaDepthFar(int stage, float r) {
	float shelf = seaShelfDepth(stage);
	return shelf + (seaFarDepth(stage) - shelf) * smoothstep(0.0, 150.0, r);
}

// Wavenumber of a wave of angular frequency w in water d deep, from w^2 = g k tanh(k d): two steps
// of Newton's method from the estimate of Fenton and McKee (1990), which is within 1.6 %.
float seaWavenumber(float w, float d) {
	float w2 = w * w;
	float deep = w2 / SEA_GRAVITY;
	float k = deep / pow(tanh(pow(deep * d, 0.75)), 0.6666667);
	for (int i = 0; i < 2; i++) {
		float t = tanh(k * d);
		k -= (SEA_GRAVITY * k * t - w2) / (SEA_GRAVITY * (t + k * d * (1.0 - t * t)));
	}
	return k;
}

// The cnoidal profile: weights of the six harmonics for a wave of crest-to-trough height `height`
// and wavenumber k in water `depth` deep, scaled so that crest minus trough stays `height`. The
// nome q follows from the Ursell number, capped at SWELL_PEAK.
struct SwellShape { vec3 a; vec3 b; };

SwellShape swellShape(float height, float k, float depth) {
	float L = 6.2831853 / k;
	float ursell = height * L * L / (depth * depth * depth);
	float q = min(mix(ursell / 210.0, exp(-19.7392088 / sqrt(3.0 * max(ursell, 1e-6))), smoothstep(10.0, 40.0, ursell)), SWELL_PEAK);
	float q2 = q * q;
	float q3 = q2 * q;
	float q4 = q2 * q2;
	float q5 = q4 * q;
	float q6 = q3 * q3;

	// n q^(n-1) (1 - q^2) / (1 - q^2n), relative to the first harmonic.
	float s = 1.0 - q2;
	vec3 a = vec3(1.0, 2.0 * q * s / (1.0 - q4), 3.0 * q2 * s / (1.0 - q6));
	vec3 b = vec3(4.0 * q3 * s / (1.0 - q4 * q4), 5.0 * q4 * s / (1.0 - q5 * q5), 6.0 * q5 * s / (1.0 - q6 * q6));
	float odd = a.x + a.z + b.y;
	return SwellShape(a / odd, b / odd);
}

struct SeaSample {
	float height;  // elevation above the still sea level
	vec2 slope;    // of the elevation along x and z, as far as the footprint keeps it
	float lost;    // slope variance lost to the footprint
	vec2 velocity; // depth-mean velocity along x and z
};

// The big solitary wave: elevation and velocity at xz for this stage, shoaled with Green's law
// (H ~ d^-1/4) out where the sea is deeper than the shelf.
void seaSolitary(int stage, vec2 xz, float depth, inout SeaSample s) {
	vec4 big = uSimParams.swell[stage].big;
	if (big.y <= 0.0) { return; }
	vec2 heading = uSimParams.swell[stage].heading.xy;
	float shoal = pow(seaShelfDepth(stage) / depth, 0.25);
	float x = (dot(xz, heading) - big.x) / big.z;
	if (abs(x) > 9.0) { return; }
	float sech = 1.0 / cosh(x);
	float eta = big.y * shoal * sech * sech;
	s.height += eta;
	s.slope += heading * (-2.0 * eta * tanh(x) / big.z);
	s.velocity += heading * (big.w * eta / (depth + eta));
}

// The sea at xz, seen with a footprint of `footprint` metres (0 for the solver). The swell
// components are summed into one wave with a local amplitude and phase, which gets the cnoidal
// profile: peaked crests, flat troughs. Every harmonic fades once the footprint can no longer hold
// it. Beyond the square the water deepens and the swell is what it was before it came onto the
// shelf: longer, lower and rounder. Upstream of the square the crests also draw apart (WKB, with
// the wavenumber ratio of the carrying wave for all components). Inside the square all of this is
// the shelf swell of the solver's rim.
SeaSample seaAt(int stage, vec2 xz, float footprint) {
	vec4 w0 = uSimParams.swell[stage].wave[0];
	vec2 heading = uSimParams.swell[stage].heading.xy;
	float shelf = seaShelfDepth(stage);
	float gain = 1.0;
	float depth = shelf;
	float ratio = 1.0;
	float rho = 1.0;
	float stretch = 0.0;
	float r = seaSquareDistance(xz);
	if (r > 0.0) {
		// In deeper water the carrying wave's wavenumber falls from k0 to kd, and its height with the
		// group velocity: the energy flux stays, so H goes as cg^-1/2.
		float k0 = seaWavenumber(w0.z, shelf);
		depth = seaDepthFar(stage, r);
		float kd = seaWavenumber(w0.z, depth);
		float n0 = 0.5 + k0 * shelf / sinh(2.0 * k0 * shelf);
		float nd = 0.5 + kd * depth / sinh(2.0 * kd * depth);
		gain *= sqrt(kd * n0 / (k0 * nd));
		ratio = kd / k0;

		// Upstream of the square the distance along the heading is stretched into a phase coordinate
		// that runs rho times as fast.
		float out_ = max(-dot(xz, heading) - 0.5 * G.sim.x * (abs(heading.x) + abs(heading.y)), 0.0);
		if (out_ > 0.0) {
			float span = min(out_, 150.0);
			for (int j = 0; j < 8; j++) {
				stretch += 1.0 - seaWavenumber(w0.z, seaDepthFar(stage, (float(j) + 0.5) * span / 8.0)) / k0;
			}
			rho = seaWavenumber(w0.z, seaDepthFar(stage, out_)) / k0;
			stretch = stretch * span / 8.0 + (out_ - span) * (1.0 - rho);
		}
	}
	vec2 p = xz + heading * stretch;

	float f2 = footprint * footprint;
	vec2 z = vec2(0.0);   // sum of a e^(i phase)
	vec2 zx = vec2(0.0);  // and its derivatives along x and z
	vec2 zz = vec2(0.0);
	vec3 lin = vec3(0.0); // the plain sum as far as the footprint keeps it: elevation, slope x, slope z
	float lost = 0.0;
	vec2 vel = vec2(0.0); // and its velocity
	for (int i = 0; i < SWELL_COUNT; i++) {
		vec4 w = uSimParams.swell[stage].wave[i];
		vec4 a = uSimParams.swell[stage].amp[i];
		// The stretch shortens the wavenumber along the heading only.
		vec2 kv = w.xy + heading * ((rho - 1.0) * dot(w.xy, heading));
		float k2 = dot(kv, kv);
		float keep = exp(-0.5 * k2 * f2);
		float phase = dot(w.xy, p) + w.w;
		vec2 e = a.x * vec2(cos(phase), sin(phase));
		z += e;
		zx += kv.x * vec2(-e.y, e.x);
		zz += kv.y * vec2(-e.y, e.x);
		lin += vec3(e.x, -e.y * kv) * keep;
		lost += 0.5 * a.x * a.x * k2 * (1.0 - keep * keep);
		vel += (e.x * keep * a.y) * a.zw;
	}

	float A = length(z);
	SeaSample result;
	if (A < 1e-6) {
		result = SeaSample(lin.x * gain, lin.yz * gain, lost * gain * gain, vel * gain);
		seaSolitary(stage, xz, depth, result);
		return result;
	}

	// The shape takes the wavenumber of the solver at the rim, scaled with the depth.
	SwellShape shape = swellShape(2.0 * A * gain, length(w0.xy) * ratio, depth);
	vec2 c = z / A;
	vec2 dA = vec2(dot(c, zx), dot(c, zz));
	vec2 dPhase = vec2(c.x * zx.y - c.y * zx.x, c.x * zz.y - c.y * zz.x) / A;
	float weight[5] = float[5](shape.a.y, shape.a.z, shape.b.x, shape.b.y, shape.b.z);
	vec4 s = vec4(lin, lost * shape.a.x) * shape.a.x;

	// Harmonic n keeps exp(-n^2 kc^2 f^2 / 2) of itself, kc the drawn wavenumber of the carrying wave.
	vec2 k0v = w0.xy + heading * ((rho - 1.0) * dot(w0.xy, heading));
	float kc = length(k0v);
	float e1 = exp(-0.5 * kc * kc * f2);
	float e2 = e1 * e1;
	float keep = e2 * e2;
	float rise = keep * e1;
	vec2 h = vec2(c.x * c.x - c.y * c.y, 2.0 * c.x * c.y);
	for (int j = 0; j < 5; j++) {
		float n = float(j + 2);
		float wn = weight[j];
		s += vec4(A * h.x, dA * h.x - n * A * h.y * dPhase, 0.0) * (wn * keep);
		s.w += 0.5 * (A * wn) * (A * wn) * n * n * kc * kc * (1.0 - keep * keep);
		h = vec2(h.x * c.x - h.y * c.y, h.y * c.x + h.x * c.y);
		keep *= rise;
		rise *= e2;
	}

	// Bound harmonics travel with the local wave, so their water moves with it: along the gradient
	// of the local phase. Where the components all but cancel, that gradient has no clear direction;
	// there they take the heading of the swell.
	vec4 a0 = uSimParams.swell[stage].amp[0];
	float kd = length(dPhase);
	vec2 along = (kd > 0.5 * kc && kd < 2.0 * kc) ? dPhase / max(kd, 1e-6) : heading;
	vec2 v = shape.a.x * vel + (s.x - shape.a.x * lin.x) * a0.y * along;
	result = SeaSample(s.x * gain, s.yz * gain, s.w * gain * gain, v * gain);
	seaSolitary(stage, xz, depth, result);
	return result;
}

#endif
