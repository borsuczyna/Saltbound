# Profiler

An in-game profiler for finding what to optimize: CPU scopes on every thread, GPU timestamps
around every pass, frame times, the audio synthesis load and GPU memory.

## Opening it

* **Tab → Profiler** (last page of the sidebar). The panel widens for it.
* **F3** toggles the same view as a separate window. While the game has the mouse the window
  only shows; open the panel (Tab) to click it, move it or resize it.
* `SALTBOUND_PROFILE=1` measures from the start and prints a line of averages every 120 frames
  (`cpu … | gpu … | ocean … | atmosphere … | …`), useful for headless `--screenshot` runs.

Measuring is on only while a profiler view is shown (or with **Capture in background**, or
the environment variable). Otherwise a CPU scope costs one relaxed atomic load and no GPU
timestamps are written. When measuring starts again the history is cleared, so averages never
mix old and new frames.

## Reading it

**Toolbar.** Pause / Resume freezes the numbers. Reset clears the history. *Average over (s)*
is the window of every statistic (default 2 s). *Copy as text* puts an aligned table on the
clipboard; *Save CSV* / *Save JSON* write `profile_<unix seconds>.csv/.json` into the working
directory (JSON also has the last GPU frame and the memory).

**Summary.** min / avg / max / p99 of
* *CPU frame*: wall time between two frames (what the player feels);
* *CPU busy*: CPU frame minus the waits;
* *Waits*: time blocked in `gpu_fence_wait` (the GPU is behind), `swapchain_acquire` and
  `present` (vsync);
* *GPU frame*: first to last timestamp of the command buffer.

If *GPU frame* ≈ *CPU frame* and the waits are large, the GPU is the bottleneck: look at the GPU
table. If *CPU busy* ≈ *CPU frame*, the CPU is: look at the CPU table.

**Frame graph.** The four series over the last 10 s, with the 16.7 ms (60 fps) and 33.3 ms
(30 fps) lines. Hover for the values of one frame.

**Last GPU frame / Last CPU frame.** Every scope of one frame laid out in time, one row per
nesting level (refreshed 4 times a second). Hover a bar for its milliseconds and share.

**GPU passes / CPU scopes / Other threads.** Trees of scopes with the average, maximum and
99th percentile milliseconds per frame (all calls of a frame summed), the share of the frame
(amber from 5 %, red from 20 %), calls per frame and a small history graph. Click a header to
sort (children are sorted within their parent; a third click returns to the order the work
runs in). `(outside scopes)` is CPU frame time no scope covers (window events, the OS).
*Other threads* shows the audio synthesis thread: its chunks as scopes and its load (synthesis
time / audio time; at 100 % it falls behind and the output gaps).

**GPU memory.** Heap usage against the driver's budget (VK_EXT_memory_budget, when supported)
and the game's own allocations, grouped by the source file that made them
(`renderer/targets`, `sim/water`, `renderer/flora`, …; `#[track_caller]` on `Buffer::new`,
`Image::new` and friends).

## What is measured

GPU (`src/renderer/frame.rs`, in order): `setup`, `ocean` (evolve, fft, assemble, foam, mips),
`atmosphere` (sky_view, aerial_perspective, sky_sh), `rocks_prepare`, `flora_prepare` (upload,
bend, cull, plant_shadows, rock_shadows), `simulation` (water: prepare, substeps, surface → damp, compose,
spread, faces, foam, raft, mips; sand: relief_transit, bodies, ground, evolve, seep, clumps,
particles, fine_relief → body_map, window, pick, refine, store; clump_fields; caustics), `audio`, `probes`, `rocks_wetness`, `gi` (radiance, gather), `litter`
(wash, cull, wake), `opaque` (sky, terrain → level_0 … level_6, one draw per clipmap
level, finest first: level k reaches about 1.25 · 2^k m from the camera; scatter, rocks,
sand_particles, sand_clumps),
`litter_draw`, `flora_draw`, `depth_copy`, `screen_ao`, `color_copy`, `water`, `post_copy`,
`taa` (depth_copy, resolve, history_copy, sharpen, output_copy), `post` (luminance, bloom,
tonemap_composite), `ui`, `present_blit`, `readback`.

CPU, main thread: `panel`, `flora_rebuild` / `flora_replant` / `island_regenerate` (when they
happen), `game_update` (player, rocks_and_bodies → physics → physics_step → integrate, rapier,
contacts; ground_cover → litter_bodies, branch_field), `frame_input` (sand_tool,
ground_cover), `rock_upload`, `imgui_render`, `render` (gpu_fence_wait, readbacks,
simulation_plan, swapchain_acquire, globals_upload, command_recording, queue_submit, present),
`apply_feedback` (terrain_mirror), `audio_update`. Other threads: `saltbound-audio-synth` → `synthesis_chunk`.

## Adding a scope

CPU, anywhere (any thread):

```rust
let _scope = crate::profile!("my_system");        // until the end of the block
let wait = crate::profile_wait!("my_wait");       // blocked time, counts as a wait
drop(wait);
```

GPU, wherever a `Dispatcher` is at hand:

```rust
dispatcher.gpu_timed("my_pass", || self.my_pass.record(&dispatcher, variant)); // one line per pass
let _gpu = dispatcher.gpu_scope("my_pass");       // or: until the end of the block
dispatcher.gpu_mark("sub_step");                  // the work since the previous boundary
dispatcher.gpu_mark("group/sub_step");            // ... grouped under "group"
```

Marks inside a pass that `frame.rs` wraps with `gpu_timed` become its children. The older
`self.profiler.mark(context, command_buffer, slot, "name")` still works (a flat stage).
Names must be `&'static str`; nesting builds the tree, so short names (`cull`, not
`flora_cull`) read best.

## How it works

* `src/profiler/cpu.rs`: the guard pushes a finished span into a thread-local list. The main
  thread's list is taken at the frame boundary (`profiler::frame_boundary()`, top of
  `App::frame`); other threads hand theirs to a shared sink when their outermost scope ends,
  with `try_lock` (a busy sink drops the batch, a real-time thread never waits).
* `src/renderer/gpu_profiler/`: one timestamp query pool per frame in flight (512 queries).
  `begin_frame` reads the slot's previous frame right after its fence was waited on (2 frames
  late, never stalls), resets the pool and installs the frame being recorded in a thread-local,
  so `dispatcher.gpu_*` need no profiler argument. Timestamps (`ALL_COMMANDS`: when all earlier
  work has finished) are masked to the queue's `timestampValidBits` and scaled by
  `timestampPeriod`; a queue without timestamps switches the GPU side off and says so.
  `recorder.rs` holds the scope book-keeping without Vulkan (unit tested).
* `src/profiler/tree.rs`: scopes merged by path into a tree; every node keeps 4096 frames of
  milliseconds and calls in ring buffers. `report.rs` computes the window statistics
  (nearest-rank p99, `stats.rs`) four times a second for the tables and exports.
* `src/profiler/ui/`: the page and the window (ImGui tables and draw lists).

## Cost

Hidden: one atomic load per CPU scope (about 60 per frame) and per audio chunk; nothing on the
GPU. Shown: two `Instant::now()` per scope (well under 0.01 ms per frame in total), about 120
timestamps per frame on the GPU (not measurable), and the panel itself (`panel` and
`imgui_render` scopes, `ui` on the GPU). The history takes about 4 MB.

## Known gaps

* GPU work is one queue; async compute would need per-queue pools.
* The timestamps mark when all earlier work has finished, so passes that could overlap are
  shown back to back (the frame is fully serialised by barriers anyway).
* Descriptor sets are only written at start-up and on resize, so there is no per-frame
  descriptor update scope.
* Memory per group counts the game's own allocations; the driver, the swapchain and the Dear
  ImGui renderer are only in the heap totals.
