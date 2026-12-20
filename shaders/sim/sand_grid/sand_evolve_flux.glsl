// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/grid.wgsl (the workgroup state and fluxes of evolve)
//
// One awake tile works in workgroup memory on its 16 x 16 cells plus a border of four: the region.
// Requires sand_grid_common.glsl.
#ifndef SAND_EVOLVE_FLUX_GLSL
#define SAND_EVOLVE_FLUX_GLSL

#define SAND_T 16    // cells per tile
#define SAND_A 4     // border
#define SAND_R 24    // region: tile and border
#define SAND_RR 576u
const float SAND_OPEN = 1000.0;   // no solid above, plus 100 times the nearness of one
const float SAND_FROZEN = 5000.0; // the roof of sand hidden in a fixed body, see sandPaint

shared float wHeight[2][576];
shared float wDamp[2][576];
shared uint wForce[576]; // strength, packed
shared float wRoof[576]; // sand above this height is pushed out by a solid
shared uint wLoad[576];  // bed load, packed; below a body the velocity of the body
shared uint wBusy;
shared uint wNote;
shared uint wSqueeze;

// First cell of the region.
ivec2 pCorner;

// Is there a grounded solid above this point?
float sandBlocked(vec2 uv, float y) {
	ivec2 size = textureSize(uSimRgba16[RGBA16_SOLIDS], 0);
	vec4 t = texelFetch(uSimRgba16[RGBA16_SOLIDS], clamp(ivec2(uv * vec2(size)), ivec2(0), size - 1), 0);
	return (t.w < y + 0.05 && t.x > y) ? 1.0 : 0.0;
}

const vec2 SAND_RING[8] = vec2[8](vec2(1.0, 0.0), vec2(0.7071, 0.7071), vec2(0.0, 1.0), vec2(-0.7071, 0.7071),
	vec2(-1.0, 0.0), vec2(-0.7071, -0.7071), vec2(0.0, -1.0), vec2(0.7071, -0.7071));

// The bed load of a cell (xy) and how close a solid is (z). In front of a stone the water dives, rolls
// up and is led around it like a horseshoe, behind it the flow is slack and drops its sand. A depth
// averaged flow knows neither, so both are rebuilt from the position of the stone and the flow that
// approaches it.
vec3 sandCellLoad(vec2 uv, float y, float depth, bool nearSolid) {
	vec2 u = sampleFlow(uv);
	float lee = 0.0;
	float close = 0.0;
	if (nearSolid) {
		vec2 toward = vec2(0.0);
		float near = 0.0;
		float ring = pReach() / pDomain();
		for (int k = 0; k < 8; k++) {
			vec2 d = SAND_RING[k] * ring;
			float w = 0.5 * sandBlocked(uv + d * 0.2, y) + 0.32 * sandBlocked(uv + d * 0.5, y) + 0.18 * sandBlocked(uv + d, y);
			toward += SAND_RING[k] * w;
			near += w;
		}
		float speed = length(u);
		if (speed > 0.05) {
			// Looking upstream: the share of the way that is blocked grows with the stone.
			vec2 back = -u / speed * pWake() / pDomain();
			lee = 0.50 * sandBlocked(uv + back * 0.12, y) + 0.45 * sandBlocked(uv + back * 0.28, y) + 0.38 * sandBlocked(uv + back * 0.5, y)
				+ 0.30 * sandBlocked(uv + back * 0.75, y) + 0.22 * sandBlocked(uv + back, y);
			lee = min(lee, 1.0);
		}
		if (near > 0.01) {
			vec2 n = -toward / max(length(toward), 1e-4);
			vec2 outside = uv + n * (1.1 * ring);
			vec2 far = sampleFlow(outside);
			float into = max(-dot(far, n), 0.0);
			close = smoothstep(0.0, 1.6, near);
			// The moat stops growing at a depth of a few run-up depths: a swash of 5 to 30 cm that runs a
			// few seconds each way and fills the hole again on the way back leaves 10 to 20 cm around a
			// boulder (Sumer and Fredsoe). Measured from the open sand beyond the moat; from the
			// undisturbed beach where another stone stands there.
			float open = sandBlocked(outside, y) > 0.5 ? sampleOrigin(uv).x : sampleHeight(outside);
			float deep = 1.0 - smoothstep(0.08, 0.2, open - y);
			u += close * deep * (1.0 - lee) * pScour() * ((far - n * dot(far, n)) * 0.75 + n * into * 0.32);
		}
	}
	return vec3(pTransport() * (1.0 - 0.85 * lee) * sandBedload(u, depth), close);
}

// How much more a sheet of water carries over dry sand high above the ground water, where only poured
// water runs: its grains go at once, as in sheet flow, and on steep faces they also roll downhill
// (Bagnold's factor for the slope along the way the sand goes). As far up as the waves still run the
// load stays as it is. c: cell, y: its height, q: bed load.
float sandDryGain(ivec2 c, vec2 uv, float y, vec2 q) {
	float l = length(q);
	if (l <= 0.0) {
		return 1.0;
	}
	float dry = smoothstep(0.3, 0.45, y - sampleGround(uv).x);
	if (dry <= 0.0) {
		return 1.0;
	}
	float gx = loadHeight(c + ivec2(1, 0)) - loadHeight(c - ivec2(1, 0));
	float gz = loadHeight(c + ivec2(0, 1)) - loadHeight(c - ivec2(0, 1));
	float down = clamp(-dot(vec2(gx, gz), q / l) / (2.0 * pDx()), -0.4, 0.4);
	return mix(1.0, 2.0 * 0.63 / (0.63 - down), dry);
}

// Share of what a squeezed cell k may give towards `way` (a unit step on the grid): all of it, unless
// the cell lies below a body that moves away from that side. Its velocity is kept in wLoad.
float sandAhead(uint k, vec2 way) {
	if (wRoof[k] >= 900.0) {
		return 1.0;
	}
	vec2 v = unpackHalf2x16(wLoad[k]);
	float speed = length(v);
	if (speed < 0.02) {
		return 1.0;
	}
	return 1.0 - smoothstep(0.02, 0.08, speed) * (1.0 - smoothstep(-0.75, -0.25, dot(way, v / speed)));
}

// Sand that slides or is pushed from cell i to its neighbour j in one step, in metres. t is the index
// step along the face. Always called with i < j.
float sandSlide(uint b, uint i, uint j, uint t) {
	if (max(wRoof[i], wRoof[j]) >= SAND_FROZEN) {
		return 0.0;
	}
	float hi = wHeight[b][i];
	float hj = wHeight[b][j];
	float pi = max(hi - wRoof[i], 0.0);
	float pj = max(hj - wRoof[j], 0.0);
	if (pi + pj > 0.0) {
		// Not back into the furrow: a cell below a moving body gives nothing to the side it comes from.
		uint giver = pi > pj ? i : j;
		uint receiver = pi > pj ? j : i;
		float pressure = abs(pi - pj);
		if (wRoof[receiver] > 900.0) {
			// Where transit runs, what is pushed out onto open sand goes as transit (end of evolve).
			ivec2 at = pCorner + ivec2(int(giver) % SAND_R, int(giver) / SAND_R);
			if (sandOnMap(sandCellWorld(at))) {
				return 0.0;
			}
			// Outside the transit map the squeeze itself has to find an outlet. A blind gap between
			// lobes has nowhere to slide to. Elsewhere, sand heaped above the angle of repose presses
			// back until it has slid away. The remaining pressure spreads towards other exits.
			ivec2 to = pCorner + ivec2(int(receiver) % SAND_R, int(receiver) / SAND_R);
			SandAround a = sandAround(to);
			if (a.low > 1.0e8) {
				return 0.0;
			}
			float back = max(wHeight[b][receiver] - sandSpillHeight(a), 0.0);
			pressure = max(pressure - back, 0.0);
		}
		float dir = pi > pj ? 1.0 : -1.0;
		vec2 way = dir * (t == 24u ? vec2(1.0, 0.0) : vec2(0.0, 1.0));
		return dir * 0.235 * pressure * sandAhead(giver, way);
	}
	float dn = hi - hj;
	float dt = 0.25 * (wHeight[b][i + t] + wHeight[b][j + t] - wHeight[b][i - t] - wHeight[b][j - t]);
	float g = sqrt(dn * dn + dt * dt);
	bool down = dn > 0.0;
	SandStrength donor = sandUnpackStrength(wForce[down ? i : j]);
	SandStrength taker = sandUnpackStrength(wForce[down ? j : i]);
	// Standing water at the foot of a bank takes its cohesion away.
	float crit = mix(donor.crit, min(donor.crit, 0.55), taker.soft) * pDx();
	float rate = mix(donor.rate, min(donor.rate, 0.012), taker.soft);
	if (g <= crit + 2.0e-5) {
		return 0.0;
	}
	// The receiver lies at or above the underside of a body over it: nothing slides in below the body.
	if ((down ? hj - wRoof[j] : hi - wRoof[i]) > -1.0e-4) {
		return 0.0;
	}
	return dn * (1.0 - crit / g) * rate * pPace();
}

// The way out of the print of a body that does not move over the ground, for the sand it displaces
// below cell k: towards the neighbour below which the underside of the body lies highest, zero where
// none lies higher. The underside of a rounded body rises towards its outline from wherever it is
// pressed in, so this leads the shortest way out, as Sumner et al. ("Animating sand, mud, and snow",
// 1999) move what a body displaces straight to the edge of its print. Without it the sand a body
// pressed in left only by the squeeze between the cells below it, which spreads it like heat: below a
// boulder two metres wide that took 5 to 15 s, and the heap beside it grew all that time.
vec2 sandOutward(uint k) {
	float best = wRoof[k];
	vec2 way = vec2(0.0);
	float x0 = wRoof[k - 1u];
	float x1 = wRoof[k + 1u];
	float z0 = wRoof[k - 24u];
	float z1 = wRoof[k + 24u];
	if (x0 > best && x0 < SAND_FROZEN) {
		best = x0;
		way = vec2(-1.0, 0.0);
	}
	if (x1 > best && x1 < SAND_FROZEN) {
		best = x1;
		way = vec2(1.0, 0.0);
	}
	if (z0 > best && z0 < SAND_FROZEN) {
		best = z0;
		way = vec2(0.0, -1.0);
	}
	if (z1 > best && z1 < SAND_FROZEN) {
		way = vec2(0.0, 1.0);
	}
	return way;
}

// Does the transit `given` at p go on instead of landing here? Behind a moving body, where it would
// fill the furrow, and below a moving one, where it is owed (negative): there it would dig the sand
// out from under the body, the fine relief would keep to the body again and owe more.
bool sandTravels(vec2 p, float roof, int given) {
	if (given == 0 || roof >= SAND_FROZEN) {
		return false;
	}
	if (roof > 900.0) {
		return any(notEqual(sandOnward(p), vec2(0.0)));
	}
	return given < 0 && length(sandMotionAt(p)) > 0.03;
}

// What of the open cell k of height h slides off towards the body beside it in this step, by the same
// law as sand slides on sand (sandSlide): the surface of the body counts as the neighbour's height,
// and sand stands on it no steeper than its strength allows, so damp sand stands as a wall and dry
// sand at its angle of repose. The sand cannot stay on the body and runs on to the lowest open
// neighbour, as far as that lies lower.
float sandOffFlank(uint k, SandAround a, float h) {
	if (a.top > 1.0e8 || a.low > 1.0e8) {
		return 0.0;
	}
	SandStrength force = sandUnpackStrength(wForce[k]);
	float crit = sandFirm(force.crit) * pDx();
	float dn = h - a.top;
	if (dn <= crit + 2.0e-5) {
		return 0.0;
	}
	return min((dn - crit) * force.rate * pPace(), max(0.5 * (h - a.low), 0.0));
}

// Sand carried by water through the face between i and its neighbour j, in metres.
float sandWash(uint i, uint j, uint axis) {
	float ri = wRoof[i];
	float rj = wRoof[j];
	if (max(ri, rj) >= SAND_FROZEN) {
		return 0.0;
	}
	// Below a body wLoad holds its velocity, not a load.
	vec2 a = ri < 900.0 ? vec2(0.0) : unpackHalf2x16(wLoad[i]) * (1.0 / 1024.0);
	vec2 b = rj < 900.0 ? vec2(0.0) : unpackHalf2x16(wLoad[j]) * (1.0 / 1024.0);
	float stir = pLevelling() * 0.5 * (length(a) + length(b)) * pDt() / (pDx() * pDx());
	float hi = wHeight[0][i];
	float hj = wHeight[0][j];
	if (min(ri, rj) < 900.0) {
		// The current fills a gap below the edge of a solid. Sand that a body presses down stays where
		// it is.
		float flux = min(5.0 * stir, 0.2) * (hi - hj);
		return ((flux > 0.0 ? hj - rj : hi - ri) > -1.0e-4) ? 0.0 : flux;
	}
	// Moving grains roll downhill. This also keeps the bed free of grid noise, which needs more help
	// along the stepped outline of a solid.
	float close = 0.01 * (max(ri, rj) - SAND_OPEN);
	return 0.5 * (a[axis] + b[axis]) * pDt() / pDx() + min((1.0 + 4.0 * close) * stir, 0.2) * (hi - hj);
}

// The sand of a frozen cell lies hidden in a fixed body, but the B-spline that draws the cells beside
// it reaches two cells in. It follows the open sand nearest to it, in height and in its state, so that
// the drawn surface runs on into the stone as it lies outside and the stone cuts it along its own
// outline. It stays above the underside of the body and below its top, unless the sand beside it has
// risen over the top: then it covers the stone there again and is open. Hidden, it is not booked.
// k: place in the region, b: layer with the heights after this step, c: cell, body: see sandBodyAt,
// h, s: height and state now. Returns the offset of the open cell nearest to it, (9, 9) where there
// is none.
ivec2 sandPaint(uint k, uint b, ivec2 c, vec2 body, inout float h, inout vec4 s) {
	float sum = 0.0;
	vec4 look = vec4(0.0);
	float weight = 0.0;
	float best = 0.0;
	ivec2 nearest = ivec2(9);
	for (int j = -2; j <= 2; j++) {
		for (int i = -2; i <= 2; i++) {
			uint n = uint(int(k) + j * SAND_R + i);
			float r = wRoof[n];
			if (r > 900.0 && r < SAND_FROZEN) {
				float w = 1.0 / float(i * i + j * j);
				sum += w * wHeight[b][n];
				look += w * loadState(c + ivec2(i, j));
				weight += w;
				if (w > best) {
					best = w;
					nearest = ivec2(i, j);
				}
			}
		}
	}
	if (weight <= 0.0) {
		h = clamp(h, body.x + 0.001, body.y - SAND_HELD - 0.001);
		return nearest;
	}
	float y = sum / weight;
	// Rounded as stored, without noise: a tile around a stone falls asleep as soon as its open sand does.
	vec4 m = look / weight;
	s = vec4(sandDither(m.x, 0.5), sandDither(m.y, 0.5), sandDither(m.z, 0.5), sandDither(m.w, 0.5));
	// 2 mm between burying and laying bare, so that a cell on the edge does not flicker.
	h = y > body.y - SAND_HELD + 0.002 ? y : clamp(y, body.x + 0.001, body.y - SAND_HELD - 0.001);
	return nearest;
}

#endif
