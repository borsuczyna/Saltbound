# Water audio

Every water sound in Saltbound is synthesised procedurally from the live shallow-water simulation.
There are no recorded samples: the GPU measures what the water is doing around the listener, and
the CPU turns those measurements into physically motivated sound models.

```
water_flux / foam / water_update (unchanged)          GPU, every frame
        |  iW, iFlux, iFoamSrc, iTsrc (read only)
        v
shaders/audio/acoustic_analysis.comp  ->  binding 130 (1536 uint bins)  ->  host copy per frame slot
        |                                                                   (read after the fence)
        v
src/audio/descriptors.rs  AcousticField (decode)                          game thread
src/audio/scene.rs        SoundScene: 12 layers x (level, stereo image, distance, parameters)
        |  lock-free triple buffer (handoff.rs)
        v
src/audio/engine.rs       WaterSynth: 64-sample control blocks, 12 layer models, master bus     audio thread
src/audio/output.rs       cpal stream (48 kHz stereo f32 preferred)  |  capture.rs: offline WAV
```

## 1. GPU acoustic analysis

`acoustic_analysis.comp` (feature maths in `acoustic_features.glsl`, layout in
`acoustic_layout.glsl`) runs after the simulation, reads the solver outputs and writes nothing
else. Its result is a small grid:

| axis | size | meaning |
|---|---|---|
| sector | 16 | world azimuth around the listener (22.5 degrees each) |
| ring | 6 | 3D distance: 0-2, 2-5, 5-10, 10-20 m (near pass), 20-45, 45+ m (far pass) |
| feature | 16 | one physical sound process (below) |

Each bin holds the **received intensity** of a process: the sum over cells of
`feature per m^2 x cell area / (distance^2 + 0.5^2)`. Doing the inverse-square weighting per cell
on the GPU means the CPU never has to guess where inside a ring the source is; rings only carry
the distance class needed for air absorption and for separating the near field from the surf roar.
Values are accumulated as unsigned fixed point (2^20 per unit) with integer atomics, first in
shared memory per workgroup, then once per non-zero bin into the buffer. The rounding is dithered
with a per-cell hash, so contributions far below one count are still unbiased on average.

Two dispatches share the shader:

- **near pass**: every sim cell within 20 m of the listener (cell by cell, 10.4 cm on ultra);
- **far pass**: one sample per 0.75 m block of the whole 160 m domain beyond 20 m, each standing
  for its block's area. This is the "whole shoreline" surf estimate.

Each invocation evaluates 2 x 2 samples, and only the rings of the current pass live in shared
memory (4 KB), which keeps the per-workgroup clear and flush small.

### Features (all intensive, per square metre)

The depth rate `dh/dt` is rebuilt from the face fluxes (continuity, `(inflow - outflow) / dx`), so
the pass needs no history and no extra state.

| feature | formula (sketch) | physical meaning |
|---|---|---|
| breaking | `foam.a x min(h, 1.5) x (0.5 + |u|)` | the solver's compressive-front air injection: plunging / spilling breakers |
| entrained air | `foam.g x min(h, 1)` | bubble cloud volume, the main source of breaking-wave sound |
| bore | `shallow x (advancing x h u^2 + 0.3 max(dh/dt, 0) u)` | turbulent front running into shallower water (uprush) |
| sheet flow | `thin(h) x |u|^3` | bed friction dissipation of a thin film over sand (swash hiss) |
| backwash | `thin x u^2 x downhill x (0.3 + 0.7 draining)` | receding film running down the beach face |
| fizz | `nearly dry x drained(wash)` | sand that was flooded 0.1-2 s ago: air escaping between grains |
| foam pop | `foam.r` | surface foam cells bursting |
| turbulence | `min(h, 0.6) x |u| x (|vorticity| + |strain|)` | eddies and wakes inside fully wet flow |
| channel | `confinement(width) x h u^2` | fast flow with banks on both sides within 1.2 m: dug trenches, rivulets |
| pour | `sum over faces q g drop / dx` (drop > 4 cm, foot below the lip) | free fall over a step, e.g. into a pit |
| lapping | `|dh/dt| x calm` at waterline cells (dry neighbour) | the waterline rising and falling slowly |
| impact | wall ahead `x h u^2`, plus surge against the shore boulder | water hitting rock or a sand wall |
| wet area, channel speed / depth, pour drop | weights | means for synthesis parameters |

The channel detector walks perpendicular to the local flow on both sides until it finds a dry cell
or sand rising above the local water surface (a bank). Both banks within 1.2 m means the flow is
confined; confinement fades from 1 at 0.5 m width to 0 at 1.6 m. This is what makes the dug-trench
trickle distinct from a sheet of swash.

The optional shore boulder is not part of the water solver's bed, so water flows through it; the
analysis treats a ring of about 1 m around `G.rock` as the contact zone (approach velocity squared
plus surge). When the rock system provides a shared distance query, replace the `rock` block in
`acoustic_features.glsl` with it.

### Readback

The device buffer (binding 130) is cleared with `vkCmdFillBuffer`, filled by the two dispatches and
copied into a host-visible buffer of the current frame slot. `Renderer::render` reads it right
after waiting on that slot's fence, exactly like the existing counter / height-window readback, so
nothing ever stalls. The latency is two frames (33 ms at 60 fps), well inside the smoothing times.

### Cost

See the profile numbers in the merge notes / final report (GPU pass `audio` in the profiler, `docs/profiler.md`; the synthesis thread's load is on its Other threads section).

## 2. Sound scene (game thread)

`scene.rs` sums, per layer, the features it listens to over its rings and sectors:

| layer | rings | features |
|---|---|---|
| surf roar | 20 m+ | breaking, entrained air, bore |
| breaking | < 20 m | breaking, entrained air |
| bore | < 20 m | bore |
| swash hiss | < 20 m | sheet flow |
| backwash | < 20 m | backwash |
| fizz | < 20 m | fizz |
| foam pops | < 20 m | foam pop |
| trickle | < 20 m | channel (+ mean speed, mean depth) |
| pour | < 20 m | pour (+ mean drop) |
| turbulence | < 20 m | turbulence |
| impact | < 20 m | impact |
| lapping | < 20 m | lapping |

Incoherent sources add in power, so a layer's RMS target is `gain x sqrt(received intensity)`.
Its stereo image (`spatial.rs`) is computed from the 16 sector energies rotated into the listener
frame with the camera yaw of the *current* frame (the descriptor itself is two frames old, but
turning the head must respond immediately):

- coherent part: share = length of the mean resultant vector, one signal panned with equal power
  to the mean direction;
- diffuse part: two decorrelated signals whose left / right powers are the energy-weighted pan laws
  of all sectors;
- rear fraction: energy from behind drives a head-shadow low pass (20 kHz in front, 6.5 kHz behind);
- distance: the intensity-weighted ring distance drives an air-absorption low pass fitted to
  ISO 9613-1 (about -3 dB at 16 kHz after 10 m, 8 kHz after 35 m, 4 kHz after 110 m).

Grains (bubbles, clicks, slaps) pick a sector with probability proportional to its energy and are
panned individually with a small random spread, so a trickle on the left really ticks on the left.

## 3. Synthesis (audio thread)

The engine runs 64-sample control blocks. Every target (level, image gains, cut-off, parameters)
is smoothed with one-pole filters per block (level attack 25 ms / release 90 ms, image 60 ms,
tone 80 ms) and every gain is ramped linearly per sample, so nothing clicks. Filters are
topology-preserving state-variable filters, stable under per-block modulation.

Building blocks:

- **Noise bed** (`noise_bed.rs`): turbulent flow radiates as countless independent sources, i.e.
  Gaussian noise with a process-specific spectrum. Colour (white / pink / brown) -> high pass ->
  optional resonant band -> 2-pole low pass (process roll-off, air absorption, head shadow). Three
  decorrelated chains render the coherent and diffuse parts of the image.
- **Random modulator** (`control.rs`): band-limited noise around 1, the seething / gurgling motion.
- **Grains** (`bubbles.rs`): a fixed pool of 384 voices: Minnaert bubbles (damped sine at
  `f0 = 3.26 / a`, damping `d = 0.043 f0 + 0.0014 f0^1.5`, chirp `f(t) = f0 (1 + xi d t)`, after
  van den Doel 2005), clicks, and resonant noise bursts.
- **Poisson event streams** (`events.rs`): the event rate sets the texture (sparse drips versus a
  dense fizz), and amplitudes are normalised by the running mean grain energy so the layer's power
  always equals its target. Onsets are spread inside the block, so dense streams never lock to the
  block rate.

Models, per layer (header comments in `surf.rs`, `swash.rs`, `flow.rs` give the details):

| layer | model |
|---|---|
| surf roar | pink noise below 1.8 kHz (and air absorption) + brown rumble below 180 Hz |
| breaking | brown rumble < 160 Hz (impact of the plunging mass), pink "crash" band 0.7-1.6 kHz brightening with intensity with a 12 Hz seethe, Minnaert cloud 0.6-8 mm radii, `p(a) ~ a^-2`, up to 2200 bubbles / s |
| bore | frothy pink band 1-1.6 kHz with 15 Hz modulation + small bubbles 0.3-3 mm |
| swash hiss | white noise high-passed at 1.2-1.8 kHz, 30 Hz shimmer + sand-grain ticks 3-9 kHz (0.2-0.4 ms) up to 1500 / s |
| backwash | drain hiss band 2.5 kHz + gravelly rattle: irregular clicks 1.2-4 kHz with strengths spread over 20 dB |
| fizz | micro-bubbles 0.15-0.6 mm (5-20 kHz, < 1 ms) up to 4000 / s as a crackle + faint 4 kHz hiss |
| foam pops | 0.5-3 mm bubbles with three times free-bubble damping (bursting film), up to 500 / s |
| trickle | brook model: Minnaert bubbles 1 mm to depth / 3, `p(a) ~ a^-2.4`, rising chirp xi = 0.1, rate up to 320 / s scaled by speed; pink "babble" band 0.5-1.4 kHz (rises with speed) with 7 Hz gurgle |
| pour | bubbles 1 mm to 3-7 mm (larger with drop height) up to 700 / s, splash band 1.8-2.6 kHz with 20 Hz churn, low thrum for big drops |
| turbulence | pink band wandering 300-800 Hz, 4 Hz pulsing, occasional 2-6 mm bubbles |
| impact | resonant slaps 0.6-2.5 kHz (3 ms attack, 35-80 ms decay) + following bubbles; sudden rises of the impact intensity trigger extra slaps |
| lapping | soft slaps 0.3-1.2 kHz (slow attack), occasional 3-9 mm "plops", brown slosh < 700 Hz breathing at 0.8 Hz |

Master bus (`mixer.rs`): 20 Hz DC blocker, a small 4-line feedback delay network for ambience
(0.6 s, damped, low send: an open beach is nearly anechoic), underwater muffling (2-pole low pass
sweeping to 450 Hz when the camera is below the surface), volume / mute (smoothed), and a 1.5 ms
look-ahead peak limiter with a -1 dBFS ceiling plus a soft clipper above the ceiling.

## 4. Threads and robustness

- The cpal stream is created on a dedicated `saltbound-audio` thread that only waits for shutdown;
  cpal's callback thread does the synthesis.
- The callback never locks or allocates; it takes the newest scene from the triple buffer if one
  arrived. A panic inside it is caught and turns the output silent instead of unwinding into cpal.
- No device, an unsupported format or a failing stream only print a message; the game runs silently.
- `--no-audio` disables output. Screenshot and shoot-all runs are silent.

## 5. Controls

- Panel tab **Audio**: mute, master volume, output peak, limiter reduction and a meter per layer.
- CLI: `--no-audio`, `--audio-capture <file.wav>`, `--audio-seconds <s>` (default 20),
  `--audio-start <s>` (simulation time skipped before recording, default 2.5 s = swell spin-up).

## 6. Offline verification

`--audio-capture` forces the fixed 1/60 s step, renders exactly `dt x 48000` samples per frame with
the same `WaterSynth`, and writes a 16-bit WAV plus `<file>.csv` (per frame: intensity, target level
and measured RMS of every layer, output peak, limiter gain). Presets added for audio scenarios:

| preset | scene |
|---|---|
| `wave_in`, `wave_out` | existing swash presets (surf, uprush, backwash) |
| `calm_water` | the waterline on a calm sea (0.06 m swell): lapping |
| `trench_flow` | calm sea; `--tool trench` digs a pit 4.5 m inland, then a 0.5 m wide channel to the sea; water trickles through it until the pit has filled |
| `pit_pour` | calm sea; `--tool pour` digs a deep pit 2.2 m inland and a wide, shallow channel; water cascades into the pit |

The excavation (`src/excavation.rs`) starts after the swell spin-up, digs each point until the CPU
height mirror reaches its target floor, and places the camera beside the channel.

Example:

```
saltbound --preset trench_flow --no-gi --audio-capture B:/Saltbound_work/audio/trench_flow.wav --audio-seconds 60
ffmpeg -i trench_flow.wav -lavfi showspectrumpic=s=1600x800:scale=log:legend=1 trench_flow.png
ffmpeg -i trench_flow.wav -af ebur128 -f null -
```

## 7. Film calibration

Reference: clean water segments from the reference film (31–47 s swash, 150–171 s surf,
242–256 s close rock); tonal/underwater parts (208–231 s, ~257 s) are excluded.
`tools/audio_compare.py profile <wav>[@start-end]` reports RMS, 50 ms envelope modulation,
wave-cycle autocorrelation, transient rate and 1/3-octave levels relative to the total.

| 1/3-oct (dB rel.) | 125 | 250 | 500 | 1k | 2k | 4k | 8k | 16k |
|---|---|---|---|---|---|---|---|---|
| film swash 31–47 s | -13.4 | -10.3 | -11.1 | -13.3 | -15.6 | -19.3 | -22.0 | -31.5 |
| wave_in before | -15.6 | -14.8 | -11.0 | -11.9 | -12.6 | -15.1 | -18.2 | -31.2 |
| wave_in after | -14.2 | -13.8 | -11.0 | -11.6 | -14.4 | -19.0 | -26.0 | -39.5 |

Changes: more low rumble in roar/breaking/bore, crash and bore bands lowered, swash hiss
band moved down (high-pass 900-300a, low-pass cap 6000+4000a), swash/backwash/fizz/pops gains
reduced, lapping halved, trickle x3.3 and pour x4.8.

Master bus now starts with a slow RMS leveler (`src/audio/leveler.rs`: -20 dBFS threshold,
ratio 3, 80 ms attack, 1.5 s release) ahead of the peak limiter, so Storm/Huge and
"Send big wave" do not pump the limiter. Test `big_wave_stays_clean` (+24 dB surf for 4 s):
peak 0.81, audible rise 9 dB, deepest gain reduction -15.8 dB.

Flow channels: a bank is any bed higher than `bed + max(0.5 depth, 2 cm)`, so shallow
runnels in flat sand count as channels. The trench and pour scenarios sit near the
waterline (pit 0.5–2 m inland) so the wave run-up actually feeds them.
