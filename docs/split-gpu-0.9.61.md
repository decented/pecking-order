# Split-screen rendering on Intel Iris Xe

12 December 2026 · 0.9.61 · rules 60 · [Raw measurements](split-gpu-0.9.61.csv) · [Roadmap](../ROADMAP.md)

**All 18 configurations averaged at least 59.72 FPS in both short windows.** The highest p95 frame interval was 16.81 ms and the highest p99 was 18.89 ms, both in The Coop with two views at 1080p. The longest individual interval was 54.14 ms with four views at 720p in The Coop. Check that case for startup stalls in a longer test. Keep Medium as the starting preset for full couch validation.

**Correct the shared glow decision before final performance sign-off.** Earlier cameras requested bloom while the last did not on 557 of 17,263 frames (3.23%). This affected 51 two-view frames, 240 three-view frames and 266 four-view frames. See R12 below.

| Arena | Views | Output | Mean FPS, windows 1 / 2 | Interval p95 ms | Interval p99 ms | GPU span p99 ms | Max interval ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| The Coop | 2 | 1080p | 59.84 / 60.00 | 16.81 | 18.89 | 17.29 | 37.84 |
| The Coop | 2 | 720p | 59.83 / 60.00 | 16.79 | 18.10 | 16.27 | 39.74 |
| The Coop | 3 | 1080p | 59.84 / 60.00 | 16.76 | 17.60 | 15.34 | 37.19 |
| The Coop | 3 | 720p | 59.83 / 60.00 | 16.77 | 16.84 | 14.21 | 39.53 |
| The Coop | 4 | 1080p | 59.85 / 60.00 | 16.78 | 18.53 | 16.41 | 36.88 |
| The Coop | 4 | 720p | 59.72 / 59.99 | 16.78 | 18.12 | 16.66 | 54.14 |
| Red Gorge | 2 | 1080p | 59.78 / 60.00 | 16.76 | 17.84 | 16.44 | 45.49 |
| Red Gorge | 2 | 720p | 59.75 / 60.00 | 16.76 | 16.80 | 13.42 | 50.17 |
| Red Gorge | 3 | 1080p | 60.00 / 60.00 | 16.77 | 17.73 | 15.55 | 32.58 |
| Red Gorge | 3 | 720p | 59.84 / 60.00 | 16.78 | 17.83 | 15.80 | 37.18 |
| Red Gorge | 4 | 1080p | 59.82 / 60.00 | 16.77 | 16.82 | 14.78 | 40.09 |
| Red Gorge | 4 | 720p | 59.79 / 60.00 | 16.78 | 17.49 | 16.01 | 43.93 |
| Thornwatch | 2 | 1080p | 60.00 / 60.00 | 16.75 | 16.78 | 11.45 | 35.54 |
| Thornwatch | 2 | 720p | 59.81 / 60.00 | 16.77 | 16.88 | 13.12 | 42.05 |
| Thornwatch | 3 | 1080p | 59.82 / 60.00 | 16.77 | 16.82 | 9.10 | 40.08 |
| Thornwatch | 3 | 720p | 60.00 / 60.00 | 16.77 | 17.86 | 16.15 | 33.84 |
| Thornwatch | 4 | 1080p | 60.00 / 60.00 | 16.78 | 17.55 | 16.11 | 32.63 |
| Thornwatch | 4 | 720p | 59.73 / 60.00 | 16.77 | 16.81 | 9.11 | 52.29 |

### R12 · P1 · The last view controls glow for everyone

The client prepares a separate scene for each camera in `crates/peck-app/src/main.rs:5193–5234`. Each preparation replaces the emissive flag in `scene.rs:3036–3047`. After the views share one render target, `gpu.rs:669` sends the last value to `bloom.rs:381`. A rider can lose the glow around an effect because another rider is looking elsewhere.

The probe counted frames in which at least one earlier view requested bloom and the last view did not. The `earlier_light_only` column counts conflicting decisions. It does not measure how many players noticed a difference. The benchmark kept the existing behavior, so a fix may change performance.

**Acceptance test** — accumulate the flag across all rendered views, reset it each frame and preserve reduced-flash behavior. Stage one bright effect in the first viewport with the other riders facing away. Reverse player order and verify that the same effect retains its glow. Check the next calm frame, the unused fourth quadrant in three-player mode and bleed across dividing lines. Repeat the timing runs after the fix.

### Method and limits

- Hardware was Intel Iris Xe (TGL GT2) with Vulkan and Mesa 25.2.8-0ubuntu0.24.04.5. Two-second samples of Intel engine counters were taken before each run. The runner paused above 15% background activity. This check cannot rule out other GPU use during a run.
- A temporary release build used the council rider pack, standard Speed Kills rules and 16 simulated riders across all tests. Each view followed a distinct bot. Two views use stacked halves. Three and four views use the game's quadrant layouts. Medium renders the combined world at 1152 × 648 for 720p output or 1440 × 810 for 1080p output.
- The probe used the game’s layout, scene preparation, view-state swap and rendering functions. It reproduced the viewport, scissor, separate submissions and shared resolve in the offscreen benchmark. It did not open a game window. The normal camera was saddle with the fallen camera while down. GPU elapsed time spans the first arena pass through final resolve and can include gaps between submissions.
- Every configuration ran twice for eight seconds using seeds 247 and 248. Frame intervals include the 60 FPS limiter and synchronous GPU timestamp readback. Each timing column reports the higher result from the two windows. Maximums include startup. The CSV omits the benchmark's redundant camera breakdown because these runs have no overview phase.
- Actual couch play also involves guest input, local clients, per-player HUD, audio, display presentation and controller changes. Repeat with physical pads and a full match before publishing hardware requirements. The earlier single-view test used classic rules and different cameras, so it cannot establish a split-screen slowdown percentage.

### Reproduction

Copy the [benchmark-only patch](split-gpu-0.9.61.patch) into `docs/` in a separate copy of revision `70f8089` with the council submodule present. It leaves the shipping branch untouched. The patch corrects the inherited camera description from the temporary run and formats the probe. Use the same build for all cases.

```bash
git apply docs/split-gpu-0.9.61.patch
cargo build --locked --release --workspace --bin pecking-order
export WGPU_BACKEND=vulkan
export PECK_DATA_DIR="$(mktemp -d)"
for arena in thornwatch coop red-gorge; do
  for views in 2 3 4; do
    for height in 720 1080; do
      flags=()
      if [[ $height == 1080 ]]; then flags+=(--1080p); fi
      PECK_VIEWS=$views target/release/pecking-order --benchmark 8 --bots 16 \
        --arena "$arena" --recommended "${flags[@]}" > "$PECK_DATA_DIR/$arena-$views-$height.txt"
    done
  done
done
```
