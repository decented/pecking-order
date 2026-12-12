# Intel Iris Xe benchmark

12 December 2026 · 0.9.61 · rules 60 · [Split-screen follow-up](split-gpu-0.9.61.md) · [Raw window data](gpu-0.9.61.csv) · [Roadmap](../ROADMAP.md)

**All 12 configurations held close to the 60 FPS cap.** Across 24 short windows and 17,269 frames, mean FPS ranged from 59.79 to 60.00. The highest p99 frame interval was 18.07 ms on Thornwatch with 16 bots at 1080p. That is inside the proposed 25 ms p99 budget, though it exceeds a single 60 Hz refresh interval. Background Intel engine counters sampled for two seconds before each run showed approximately 6.7–8.6% activity. Other applications were left running.

**Keep Medium as the first preset to test on Iris Xe.** Prioritize a sustained Speed Kills run on Thornwatch with 16 riders and the HUD active. Inspect the overview camera first. Its arena pass reached 14.91 ms at p99 in that configuration. Across the matrix the highest p99 bloom time was 0.79 ms and the highest resolve time was 1.61 ms. Profile scene rendering before reducing post-processing quality.

| Arena | Bots | Output | Mean FPS, windows 1 / 2 | Interval p99 ms | GPU p99 ms | Overview p99 ms | Saddle p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| The Coop | 8 | 720p | 59.88 / 60.00 | 17.14 | 14.80 | 14.37 | 13.14 |
| The Coop | 8 | 1080p | 60.00 / 60.00 | 16.82 | 9.15 | 7.39 | 8.52 |
| The Coop | 16 | 720p | 59.82 / 60.00 | 16.87 | 14.52 | 13.42 | 13.76 |
| The Coop | 16 | 1080p | 59.89 / 60.00 | 16.82 | 11.26 | 9.74 | 7.84 |
| Red Gorge | 8 | 720p | 60.00 / 60.00 | 16.82 | 14.36 | 13.83 | 12.97 |
| Red Gorge | 8 | 1080p | 59.90 / 60.00 | 16.88 | 15.28 | 13.57 | 14.28 |
| Red Gorge | 16 | 720p | 59.88 / 60.00 | 17.32 | 15.33 | 14.73 | 13.99 |
| Red Gorge | 16 | 1080p | 59.89 / 60.00 | 16.83 | 14.54 | 12.78 | 13.13 |
| Thornwatch | 8 | 720p | 59.79 / 60.00 | 16.82 | 9.56 | 5.70 | 9.06 |
| Thornwatch | 8 | 1080p | 60.00 / 60.00 | 16.83 | 7.93 | 6.11 | 6.33 |
| Thornwatch | 16 | 720p | 59.87 / 60.00 | 16.83 | 12.13 | 12.28 | 8.74 |
| Thornwatch | 16 | 1080p | 59.90 / 60.00 | 18.07 | 15.64 | 14.91 | 13.88 |

### How to read the numbers

The game ran on Intel Iris Xe Graphics (TGL GT2), Vulkan, Mesa 25.2.8-0ubuntu0.24.04.5. Each row uses a separate game process and two 12-second windows with seeds 247 and 248. Each window spends six seconds in overview and six in the saddle camera. Both windows count, including startup work. The table shows each window's mean FPS and the higher of the two p99 values for each timing column. These percentiles come from separate distributions and cannot be added.

The recommended Medium preset uses edge smoothing and scales the world to 1152 × 648 at 720p output and 1440 × 810 at 1080p output. The test waits for GPU queries and caps the loop at 60 FPS. Frame intervals include pacing. GPU time covers world rendering, bloom and resolve. The camera columns cover the arena pass alone.

The benchmark uses classic rules. It excludes the live HUD, split-screen and presentation to the display. Short samples on one integrated GPU cannot establish sustained performance, minimum specifications or input latency. No per-frame trace or p95 interval was collected.

### Reproduction

Use a quiet GPU and check the adapter line before accepting results. Run from the repository root with the release binary built. To repeat the first configuration, run the following command.

```bash
WGPU_BACKEND=vulkan target/release/pecking-order --benchmark 12 --arena coop --bots 8 --recommended
```

Run the same command for each arena in order, using `coop`, `red-gorge` and `thornwatch`. Within each arena the order was 8 bots at 720p, 16 at 1080p, 16 at 720p and 8 at 1080p. Add `--1080p` for the larger output and use `--bots 16` for a full field.
