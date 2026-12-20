# Architecture

## Coordinate system and units
Meters, kilograms, seconds. Y is up, mean sea level is Y = 0. The simulation domain is a
square of `domain_size` (160 m) centred on the origin, discretised into N x N cells
(N = 512 / 1024 / 2048 by quality preset). uv = xz / size + 0.5.

## Source layout
| Path | Role |
|---|---|
| `src/vulkan/` | thin ash wrappers: context, swapchain, buffers, images, pipelines, the global descriptor set |
| `src/renderer/` | frame orchestration, render targets, atmosphere + ocean passes, post chain, readback, screenshots |
| `src/sim/` | sand / water solver ordering, tools (dig / deposit / push), GPU state resources |
| `src/world/` | CPU procedural island generation, noise, CPU height mirror for player collision |
| `src/game.rs`, `player.rs`, `camera.rs`, `input.rs` | gameplay |
| `src/profiler/`, `src/renderer/gpu_profiler/` | CPU scopes, GPU timestamps, frame statistics, the Profiler page and F3 window (`docs/profiler.md`) |
| `shaders/` | GLSL, grouped by subsystem; `bindings.glsl` defines the single shared descriptor set |

## GPU frame
1. FFT ocean (evolve, row FFT, column FFT, assemble, foam) for 3 cascades of 256x256.
2. Atmosphere LUTs: sky-view, aerial-perspective froxels, sky SH (transmittance + multi-scatter baked once).
3. Simulation: sand tool, avalanche iterations, shallow-water substeps (CFL-limited), erosion / moisture,
   sediment advection, foam, caustics.
4. Opaque pass (sky, terrain grid mesh), copy colour+depth, water pass, copy for post, TAA (resolve in HDR, sharpen).
5. Post: luminance, bloom chain, AgX tone mapping, HUD, blit to the swapchain.
6. Async readback: sand-removed counters, a 96x96 terrain/water window around the player, exposure.
All images stay in `GENERAL` layout; passes are separated with full memory barriers.

## Simulation state (see `shaders/bindings.glsl`)
* Terrain T (RGBA32F, ping-pong): sand height, moisture, disturbance, bedrock height.
* Water W: depth and velocity; virtual-pipe shallow-water flux texture (well balanced, positivity limited).
* Sediment S, foam F (ping-pong), caustics.

Sand: mass-conserving 8-neighbour avalanche with a moisture-dependent angle of repose
(dry ~32 deg, damp up to ~55 deg by capillary cohesion, saturated ~24 deg). Digging removes a measured
volume that goes into the carried inventory; deposit consumes it. Water: open-ocean boundary relaxes to the
FFT ocean in an outer sponge ring. Hydraulic erosion and deposition exchange sand with suspended sediment.

## Deviations from the brief (honest list)
* Shadows are ray-marched through the heightfield (the terrain is the only occluder) instead of cascaded shadow maps.
* The shallow-water solver is a virtual-pipe model (no momentum advection term), not a Riemann finite-volume scheme.
* No local MPM or hardware ray tracing in this milestone. TAA covers the whole scene (camera
  motion only, no motion vectors; see the TAA section of `docs/swash_port.md`).
