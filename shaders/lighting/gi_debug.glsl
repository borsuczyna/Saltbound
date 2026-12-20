// Global illumination debug views, selected by G.misc.x (panel "View" tab or --debug N).
//   16 = indirect light only, 17 = sky visibility (ambient occlusion), 18 = terrain bounce only,
//   19 = screen-space ambient occlusion only (applied in screen_ao.comp)
#ifndef GI_DEBUG_GLSL
#define GI_DEBUG_GLSL

const int GI_DEBUG_FIRST = 16;
const int GI_DEBUG_INDIRECT = 16;
const int GI_DEBUG_SKY_VISIBILITY = 17;
const int GI_DEBUG_BOUNCE = 18;
const int GI_DEBUG_SCREEN_AO = 19;
const int GI_DEBUG_LAST = 19;

vec3 giDebugColor(int mode, vec3 indirect, float skyVisibility, vec3 bounce) {
	if (mode == GI_DEBUG_INDIRECT) {
		return indirect;
	}
	if (mode == GI_DEBUG_SKY_VISIBILITY || mode == GI_DEBUG_SCREEN_AO) {
		return vec3(skyVisibility);
	}

	return bounce;
}

#endif
