// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/common.wgsl
//
// The law of the sand, shared by every sand pass: how steep it stands, how water lives in it and how
// running water carries it.
//
// state: x = moisture 0..1, y = film 0..1, z = ripple amplitude 0..1, w = packing -1..1: positive is
// looser than the grown beach (1 = poured, dug out or slid down), 0 the grown beach, negative packed
// (-0.15 trodden, -0.4 patted by hand, -0.6 a ball pressed by hand, -1 stamped).
#ifndef SAND_LAW_GLSL
#define SAND_LAW_GLSL

// Penetration of a solid that the sand bears without yielding, m. Keeps a body that rests on the sand
// with a little overlap from sinking for ever.
const float SAND_BEARING = 0.003;

float sandLoose(float w) { return max(w, 0.0); }
float sandPack(float w) { return max(-w, 0.0); }

// ---- How steep sand can stand ----

struct SandStrength {
	float crit; // tangent of the steepest stable slope; SAND_RIGID: the wall does not slide at all
	float rate; // share of the excess that slides per iteration, at most 0.2
	float soft; // 0..1, undermines the neighbour above
};

// A wall that stands upright: steeper than 87 degrees by the law below. Wherever strengths are mixed
// or weakened it first counts as SAND_STEEP.
const float SAND_RIGID = 64.0;
const float SAND_STEEP = 12.0; // 85.2 degrees
float sandFirm(float crit) { return min(crit, SAND_STEEP); }

// Unit weight of damp beach sand, N/m3.
const float SAND_GAMMA = 16900.0;

// Apparent cohesion of sand in Pa. Capillary bridges hold damp sand together: their strength rises
// quickly with the first water and then stays nearly flat (Richefeu et al. 2006, Jindal 2016); dry
// sand has none. Packing raises it, loosening lowers it: 0.3 kPa poured loosely, 1 kPa the grown
// beach, 1.6 kPa patted, 2.5 kPa stamped (Mitarai and Nori 2006; Pakpour et al. 2012). Saturated sand
// loses it where the ground water rises through it, see sandStrengthOf.
float sandBond(float moisture) { return smoothstep(0.03, 0.20, moisture); }

float sandCohesion(float moisture, float w) {
	float packed = w >= 0.0 ? mix(1.0, 0.3, min(w, 1.0)) : mix(1.0, 2.5, min(-w, 1.0));
	return 1000.0 * sandBond(moisture) * packed;
}

// Steepest stable angle of a bank `wall` metres high, as its tangent (Culmann's wedge): the height
// that stands at an angle beta is (4c/gamma) sin(beta) cos(phi) / (1 - cos(beta - phi)), solved for
// beta. Without cohesion it is the angle of repose phi; damp grown sand stands upright to 0.45 m,
// patted sand to 0.7 m, stamped sand to 1.1 m, and above that leans back toward phi.
// repose: tan(phi).
float sandCulmann(float c, float wall, float repose) {
	if (c <= 1.0) {
		return repose;
	}
	float phi = atan(repose);
	float x = max(wall, 0.0) * SAND_GAMMA / (4.0 * c * cos(phi));
	float a = 1.0 + x * sin(phi);
	float b = x * cos(phi);
	float beta = clamp(3.14159265 - asin(min(x / sqrt(a * a + b * b), 1.0)) - atan(b, a), phi, 1.5533);
	if (beta >= 1.5184) {
		return SAND_RIGID;
	}
	return tan(beta);
}

// w: packing; wall: height above the foot of the slopes around (ground.y); depth: water above the
// sand, m; perched: 0..1, see sandPerched.
SandStrength sandStrengthOf(float moisture, float w, float wall, float depth, float perched) {
	float under = smoothstep(0.004, 0.025, depth);
	float soaked = max(smoothstep(0.84, 0.985, moisture), under);
	float loose = sandLoose(w);
	// Where ground water seeps out of a face, it lifts the grains and soaked sand runs down to half the
	// angle of repose. High above the ground water the water soaks into the sand and presses the grains
	// together: wet sand there does not run. It also soaks sideways into the walls of a rill or a
	// puddle, which keep part of their hold.
	float wet = mix(0.31, 0.675, perched);
	float repose = mix(0.675, wet, soaked) * (1.0 - 0.10 * loose);
	float c = sandCohesion(moisture, w) * (1.0 - soaked * (1.0 - 0.4 * perched));
	SandStrength s;
	s.crit = sandCulmann(c, wall, repose);
	s.rate = mix(mix(0.20, 0.07, soaked), 0.016, under);
	s.soft = smoothstep(0.03, 0.14, depth);
	return s;
}

// ---- Water in the sand ----

// Mean level of the ground water: waves pump it up behind the waterline. shore: distance inland.
float sandRestingTable(float sea, float shore) {
	return sea + 0.15 * (1.0 - exp(-max(shore, 0.0) / 5.0));
}

// Share of the pores filled with water at a height `above` the ground water table, m: the drying
// branch of the retention curve of a North Sea beach (Hallin et al. 2023, van Genuchten with alpha
// 0.035/cm, n 4.5, m 0.42). Nearly saturated 0.2 m above the table, a third at 0.5 m, 0.12 at 1 m.
float sandRetained(float above) {
	return 0.0286 + 0.9714 * pow(1.0 + pow(max(3.5 * above, 1.0e-6), 4.5), -0.42);
}

// The damp band that capillary rise holds at the surface, out of reach of the waves: up to about
// half a metre above the ground water, gone at 0.9 m, where the surface dries in the sun (Schmutz and
// Namikas 2018). Where the ground water seeps out it is wetter.
float sandBand(float above) {
	return min(sandRetained(above), mix(0.9, 0.70, smoothstep(0.015, 0.10, above))) * (1.0 - smoothstep(0.45, 0.9, above));
}

// Moisture of the sand that a cut lays bare `dug` metres below the undisturbed surface: below a dry
// skin, which is thicker high on the beach, the retention curve. above: height of the cut over the
// ground water, above0: of the undisturbed surface. The capillary fringe just above the ground water
// counts as damp (0.8): its water hangs in the pores under suction and holds the grains together.
// Below the ground water the pores are full under pressure and the sand is soaked (1).
float sandBare(float above, float above0, float dug) {
	float skin = 0.01 + 0.07 * smoothstep(0.3, 1.2, above0);
	return max(min(sandRetained(above), 0.8), smoothstep(0.0, -0.05, above)) * smoothstep(skin, skin + 0.03, dug);
}

// Wet sand far above the ground water, 0..1: there water only soaks downward, and the downward
// seepage presses the grains together (Nielsen 1992; Turner and Masselink 1998). above: height of the
// sand over the ground water table, m.
float sandPerched(float above) { return smoothstep(0.5, 0.65, above); }

// crit in 16 bits up to 16 (86.4 degrees), 0xffff for a rigid wall.
uint sandPackStrength(SandStrength s) {
	uint c = s.crit >= SAND_RIGID ? 0xffffu : uint(clamp(s.crit / 16.0, 0.0, 1.0) * 65534.0);
	return c | (uint(clamp(s.rate * 4.0, 0.0, 1.0) * 255.0) << 16u) | (uint(clamp(s.soft, 0.0, 1.0) * 255.0) << 24u);
}

SandStrength sandUnpackStrength(uint v) {
	uint c = v & 0xffffu;
	SandStrength s;
	s.crit = c == 0xffffu ? SAND_RIGID : float(c) * (16.0 / 65534.0);
	s.rate = float((v >> 16u) & 0xffu) * (0.25 / 255.0);
	s.soft = float(v >> 24u) / 255.0;
	return s;
}

// ---- Water at work ----

// Bed load in m2/s for a current u in water of the given depth: Meyer-Peter and Mueller with friction
// after Manning. The threshold keeps slow water clean, the cap is the share of sand a thin sheet can
// carry.
vec2 sandBedload(vec2 u, float depth) {
	float speed = length(u);
	if (speed < 0.05 || depth < 0.0006) {
		return vec2(0.0);
	}
	float friction = 0.00433 / pow(max(depth, 0.003), 1.0 / 3.0);
	float shields = friction * speed * speed / 0.00486;
	float excess = max(shields - 0.06, 0.0);
	float rate = 1.67e-4 * excess * sqrt(excess);
	float limit = 0.10 * min(depth, 0.12) * speed;
	return u / speed * rate * limit / (rate + limit + 1e-9) * smoothstep(0.0006, 0.004, depth) * smoothstep(1.15, 0.55, depth);
}

// Levelling (SandStep b.w, the Levelling slider) at which the wipe runs at swash's rate.
const float SAND_LEVELLING_NATURAL = 0.3;

// How fast running water wipes fine relief, 1/s: prints, furrows, the walls of holes and the edges
// of lumps. A strong uprush (0.85 m/s, a centimetre deep or more) takes a print in a few passes; a
// thin or slow film only softens its edges; dry sand above the swash keeps it. Scaled with the
// Levelling slider, which sets the wash of the main grid as well.
float sandWipe(float speed, float depth) {
	float levelling = uSimParams.sand.b.w / SAND_LEVELLING_NATURAL;
	return 0.42 * levelling * smoothstep(0.10, 0.85, speed) * smoothstep(0.0008, 0.010, depth);
}

// Water that passes through the surface in m/s: positive wells up, negative soaks in.
// table = ground water level, sand = surface, damp = moisture.
float sandExchange(float table, float sand, float depth, float damp) {
	float head = table - (sand + depth);
	if (head > 0.0) {
		return min(0.05 * head * smoothstep(0.0, 0.02, head), 0.012);
	}
	float room = smoothstep(0.0, 0.09, sand - table);
	float thirst = mix(0.0026, 0.0011, smoothstep(0.1, 0.8, damp));
	return -thirst * room * mix(0.4, 1.0, smoothstep(0.03, 0.01, depth));
}

// ---- Rounding for rgba16f ----

// Slow changes are smaller than one step of a 16 bit float and would vanish. Rounding up or down at
// random keeps them right on average; a value that did not change stays exactly as it is.
// random = 0.5 rounds to the nearest step.
float sandDither(float v, float random) {
	float a = abs(v);
	if (a < 1.0e-4) {
		return 0.0;
	}
	float ulp = exp2(floor(log2(a)) - 10.0);
	return floor(v / ulp + random) * ulp;
}

// ---- Solids ----

// Underside of solid bodies above a point: (coverage 0..1, height). Empty texels of the map hold
// +1000 and must not leak into the result. On the rim of a body the outermost value counts; a mean
// would cut notches into the sand beside it. bottom: the gathered undersides around uv.
vec2 sandUndersideOf(vec4 g, vec2 f) {
	vec4 w = vec4((1.0 - f.x) * f.y, f.x * f.y, f.x * (1.0 - f.y), (1.0 - f.x) * (1.0 - f.y));
	bvec4 there = lessThan(g, vec4(500.0));
	if (all(there)) {
		return vec2(1.0, dot(w, g));
	}
	vec4 h = mix(vec4(-1000.0), g, there);
	return vec2(dot(w, vec4(there)), max(max(h.x, h.y), max(h.z, h.w)));
}

// Bodies that never move, the boulders, print nothing: where a fixed body stands in the sand, the
// sand there is frozen, out of reach of the water and of the slides; it follows the open sand beside
// it (sandPaint in sand_evolve.comp). room: underside of the body plus the bearing, top: its top,
// below -500 where it has none, sand: the surface. A body must stand this much above the sand to hold
// it rather than lie under it.
const float SAND_HELD = 0.005;
bool sandFrozen(float sand, float room, float top) { return sand > room && sand < top - SAND_HELD; }

#endif
