// Ported from swash (https://github.com/Zicore/swash), MIT License, Copyright (c) 2026 Zicore.
// Source: src/sim/sand/grid.wgsl (sandsim_loosen, sandsim_press, sandsim_mark)
//
// What the tools do to the moisture, the ripples and the packing of the sand. Requires
// sand_grid_common.glsl.
#ifndef SAND_MARKS_GLSL
#define SAND_MARKS_GLSL

// Cut packed sand stays packed, with a little less hold; cut grown sand loosens as `by` says.
float sandLoosen(float w, float by, float worked) {
	return w < 0.0 ? min(w + 0.2 * worked, 0.0) : max(w, by);
}

// Pressing pulls the packing toward `firm` (negative), by `share`; loose sand firms up first.
float sandPress(float w, float firm, float share) {
	float v = w > 0.0 ? w * (1.0 - 0.8 * share) : w;
	return v > firm ? mix(v, firm, 0.35 * share) : v;
}

// bare: moisture of the sand a cut lays bare here; before: the height of the ground here before the
// tools.
vec4 sandMark(vec4 s0, vec2 p, float bare, float before) {
	vec4 s = s0;
	for (uint k = 0u; k < sandOpCount(); k++) {
		vec4 b = sandOpB(k);
		float far = sandOpDistance(k, p);
		if (far > b.w + pDx()) {
			continue;
		}
		uint kind = uint(b.z + 0.5);
		float x = far / b.x;
		if (kind == SAND_SMOOTH) {
			s.z *= 1.0 - smoothstep(1.0, 0.6, x) * min(b.y * 12.0, 1.0);
			continue;
		}
		vec4 feel = uSandTiles.feel[k];
		float moved = sandOpCell(k, p, pDx(), feel, before);
		float worked = smoothstep(0.00005, 0.0010, abs(moved));
		s.z *= 1.0 - worked;
		// A cut lays damp sand bare at once, wherever the ground holds it.
		if (moved < 0.0 && kind != SAND_RILL) {
			s.x = max(s.x, bare * worked);
		}
		if (kind == SAND_DIG || kind == SAND_POUR || kind == SAND_MOUND || kind == SAND_RILL || kind == SAND_LUMP) {
			float added = max(moved, 0.0);
			s.x = (s.x * 0.02 + feel.x * added) / (0.02 + added);
			// Dug and heaped sand comes in clods, poured sand runs even in a thin layer.
			float piled = kind == SAND_POUR ? smoothstep(0.0, 0.0002, moved) : worked;
			if (kind == SAND_RILL) {
				// The bed of a rill and the sand the water laid down are packed by the water.
				s.w *= 1.0 - worked;
			} else if (kind == SAND_LUMP) {
				// A lump has the packing of the ball it was pressed from.
				if (moved > 0.0) {
					s.w = mix(s.w, -clamp(sandOpC(k).x - 1.0, 0.0, 1.0), smoothstep(0.0, 0.0004, moved));
				} else {
					s.w = sandLoosen(s.w, 0.15 * worked, worked);
				}
			} else if (kind == SAND_MOUND && moved > 0.0) {
				// The heap of a ball of damp sand is packed and keeps a steep edge; a dry one runs.
				s.w = mix(s.w, 1.0 - 0.65 * smoothstep(0.08, 0.3, feel.x), worked);
			} else if (moved > 0.0) {
				s.w = s.w < 0.0 ? mix(s.w, 1.0, piled) : max(s.w, piled);
			} else {
				// The walls of a cut are the grown sand, only scratched by the spade.
				s.w = sandLoosen(s.w, 0.15 * worked, worked);
			}
		} else if (moved < 0.0 || (kind == SAND_PRESS && sandOpC(k).x > 0.5 && distance(p, sandOpA(k).xy) < b.x)) {
			// Pressed sand is firm: a hand that pats it toward -0.4, a third of the way at each pat, feet
			// toward -0.15. A pat (the first frame of a press) packs the whole palm and leaves it smooth.
			float share = moved < 0.0 ? worked : 0.0;
			float firm = -0.15;
			if (kind == SAND_PRESS) {
				firm = -0.4;
				if (sandOpC(k).x > 0.5) {
					float pat = smoothstep(1.0, 0.7, distance(p, sandOpA(k).xy) / b.x);
					share = max(share, pat);
					s.z *= 1.0 - pat;
				}
			}
			s.w = sandPress(s.w, firm, share);
		} else {
			// What is pushed aside is loose, unless it was packed.
			s.w = sandLoosen(s.w, 0.6 * worked, worked);
		}
	}
	return s;
}

#endif
