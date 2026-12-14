# Rules 67 playtest

This is a local build beyond [0.9.62](release-0.9.62.md). Public downloads and APT still use rules 66. The version line in this preview says `0.9.62 (rules 67)`. Use the same rules on every machine in a room. The playtest launchers use a separate profile. On Linux, run `./dist/rules-67/playtest/ride.sh` for The Coop XL. On Windows, extract the portable ZIP from `dist/rules-67` to a fresh folder and run `ride.cmd`. The local build includes the Council riders.

## What to try

1. Start on The Coop XL. Run straight, look 90° left and roll from W through W+D to D. On a pad, roll the movement stick right while turning the view left. The bird and hands should keep their line. Cutting across the current run should shed speed gradually.
2. Ride through a landed weapon crate. Cycle the loaded slots with the wheel or Y. A gadget pickup fills or replaces the separate gadget slot. The default action is **right-click or X**. Space or A jumps and also mounts your bird when close. F is the keyboard mount backup.
3. Watch the short prompt by the sight. The lasso distinguishes a tug from a pluck at 16 m/s. The hook asks for a hold when a wall is in reach, then a release during the swing. The Lightning Rod and Hot Egg indicate a nearby opportunity and tell you when the previous effect is still active. The prompts use each rider’s bindings.
4. Open **Settings → Game options → Controller**. Release both sticks. Input shows the deflection reported by the controller and Output shows what remains after the deadzone and response curve. Raise that stick’s deadzone only until its resting output reaches zero. A guest opens their own settings with Start. Stick roles and tuning follow that seat.

The steering model stays the same. A pad pulling back now cancels keyboard Cruise even on the first tick. Tiny movement that rounds to zero no longer changes the input prompts. Guests keep held actions at the start and discard completed countdown taps. Swapping sticks waits for the new movement stick to centre. A replacement pad cancels an unfinished button assignment.

The Crates and gear page in the Field guide shows every item and its charges. It uses the current keyboard or controller bindings. During play, each split-screen rider gets cues for their own gadget and target.

The death recap now teaches a trot as the minimum speed for firing, consistent with the sight and Field guide.

## Graphics and art direction

The Council captures show Home, the opening, the three bird silhouettes and a matched low and Ultra shot from the saddle. Ultra keeps the same terracotta, cream and ink palette and adds richer track surfaces, more stand detail, directional shadows and combat glow. The weakest contrast is still a dark distant rider against the stands. Compare it again while playing at speed. [Illustrated art review](visual-r67.md)

Open **Settings → Game options → Graphics** to compare presets on a fixed view of your rider. Each costly effect can be adjusted individually. The four-rider capture led to larger crate labels in small views, position markers using each guest camera, and guards around the sight and respawn recap. The separate split-screen preset and quick revert let you try a higher setting without losing your previous choices.

## Match balance

[Paired route results](routes-r67.csv) cover 36 pairs of eight-bot Standard matches. The three original seeds are 19, 142 and 318. Six additional seeds on the small Coop are 53, 211, 610, 3, 85 and 105. Each pair uses the same arena, skill and seed. Laser share uses total scoring hits. Joust share uses total knock-offs. The final CSV column lists collected drops over landed drops at each horizontal position.

The elevated bridge accounted for 48 of 64 missed weapon pickups in the original Coop sample. Four additional landing sites on the banks give the existing drop selection more usable locations. They apply only to Standard free-for-all on the original Coop with bots at Club or Pro. Human-only rooms, team games, Rookie, mixed fields, Classic and XL keep their existing routes. The trial leaves damage and bot aim unchanged.

| Small Coop | Laser share, 66 → 67 | Drop collection, 66 → 67 | Joust share, 66 → 67 |
| --- | ---: | ---: | ---: |
| Club, original | 63.20% → 58.54% | 90.48% → 96.61% | 10.80% → 9.53% |
| Pro, original | 64.40% → 60.63% | 93.18% → 97.01% | 10.77% → 11.86% |
| Club, additional | 61.33% → 55.00% | 91.67% → 97.89% | 9.53% → 11.25% |
| Pro, additional | 67.18% → 59.88% | 90.79% → 97.44% | 9.91% → 10.83% |

Across all four arenas on the original seeds, laser share was 54.81% for Club and 57.03% for Pro. Joust share was 12.49% and 12.12%. Both aggregate targets passed. The original three Pro games on the small Coop and on Thornwatch still put laser share above 60%. These are bot matches. First-time rider comfort and voluntary rematches still need human evidence.

The [broader 12-seed study](routes-wide-r67.csv) added 192 simulations across the four arenas and both difficulty settings. In rules 67 the aggregate laser share was 54.90% for Club and 58.31% for Pro. Joust shares were 12.53% and 12.29%. Pro still exceeded the per-arena 60% laser target on the small Coop (61.48%) and Thornwatch (63.44%). Each set of rules finished at the target in 95 of 96 matches. Both versions timed out on the same Pro Red Gorge seed with the leader on 24 of 25.

The [Ride difficulty simulations](ride-r67.csv) reached the target score in 84/84 original and 335/336 additional matches. The one timeout was on step 1. The steepest rise in the larger sample was from 1.60 to 2.08 deaths per minute between steps 3 and 4. A broader route change raised the step 4 increase above 0.5 per minute and was dropped.

## Network and recording compatibility

The [published build’s 12 trials](controls-r66.md#completed-0962-matrix) passed 10 rooms. Replaying the two failures identified three large corrections on stationary EMP throws and two more from contact on banks. The host now confirms whether an individual rider is susceptible during the warning. The client can anticipate movement at the end of a confirmed countdown. The host retains damage, inventory, the loose bird and scoring. Ordinary warnings, expired signals and riders with protection do not receive a speculative throw.

A regression based on the earlier 16-player incident at tick 4,894 models a rider strafing with 12 pending inputs. A local reconstruction reduced a 4.066 m correction to 0.0024 m. In 112 deliberately marginal cases, allowing for outward travel cut false forecasts from 25 to zero. The trade-off was deferring 42 genuine edge cases to the host, up from 11. The near-boundary sample deliberately overrepresents difficult cases.

A packed position could also leave a rival 4.4 mm inside a wall. A repair applies to a forecast that stops anywhere along its path, with at most 15 mm of separation and 1 mm vertically, and only if the corrected path extends farther. Falling rivals use observed descent when two airborne frames agree. In twelve simulated ten-minute bandwidth-capped cases, these changes cut corrections above 4 m from 19 to 15. The worst remained 8.19 m when the latest delivered snapshot predated an incoming egg. These are packet simulations. The release check uses recorded UDP rooms with the original 4 m limit.

The replay reader recognises the original header formats, the versions that share a schema and the new version. Unknown and unissued headers fail closed. A synthetic recording from the published tag checks an eight-Club-bot game on seed 19 through tick 840. Six additional rules 62, 63, 65 and 66 recordings verified 140,508 ticks. Personal recordings stay outside the repository.

### Snapshot traffic and remaining corrections

The preview adds two packed formats that compress missing or unchanged byte groups. It picks the shortest encoding and retains the existing rules for reference frames. We decoded 613,644 recorded snapshot cases byte for byte across eight and sixteen seats and three acknowledgement gaps. No candidate grew a packet or exceeded 1,024 bytes. At sixteen seats and a gap of six ticks, mean payload fell from 249 to 166 bytes and p99 fell from 589 to 484 bytes. Median encoding took about 2.3 μs longer in that isolated test.

| Simulated link and sample | Original encoding, rooms over 4 m | Packed encoding, rooms over 4 m | Worst correction, original → packed |
| --- | ---: | ---: | ---: |
| First twelve capped rooms | 7 of 12 | 5 of 12 | 8.188 → 6.332 m |
| Additional twelve capped rooms | 7 of 12 | 9 of 12 | 6.168 → 6.332 m |
| Additional twelve with 100 ms RTT | 8 of 12 | 8 of 12 | 5.046 → 5.046 m |

Packed encoding delivered more snapshots on both capped samples. It also increased queue drops. Some encounters recur across seeds in the scripted model. Smaller packets and more deliveries have therefore earned a preview trial. The fixed 4 m correction requirement remains open. A later change replaced the narrow bank guard with the full momentum exchange described below. Remounts and uncertain airborne contact still account for some larger corrections.

A separate prototype forecasts a visible returning bird's next step and rules out some contacts above a clearly descending rider. It improved the room peak in nine of 31 Coop comparisons and reduced corrections over 4 m from 32 to 18. It also introduced two new readings over 4 m. In two of 15 observed forecasts, the client anticipated a confirmed catch before its impact tick. In 12 shorter cases on Coop XL, Red Gorge and Thornwatch, the prototype made no difference to the worst correction. The recorded peaks on those arenas were 3.59, 4.49 and 5.07 m. The playable preview keeps the earlier prediction behavior while this work needs live UDP and visual remount evidence. [Paired results for all four arenas](network-remount-study-r67.csv)

The earlier rules 67 forecast build passed all six eight-seat UDP rooms and the sixteen-seat clean room. The eight-seat 100 ms RTT room reached 3.80 m and the capped room reached 3.34 m. A concurrent build replaced the executable after the sixteen-seat clean room started. Later cases used the packed build. Eleven of twelve exploratory cases passed. The packed sixteen-seat 50 ms RTT, 100 ms RTT, loss and jitter cases passed with worst corrections of 2.95, 3.86, 2.40 and 2.41 m. The CSV records the build boundary and the verified replay lengths. A single-build matrix still needs to run. The runner now pins a copy of the executable before starting the first room. [UDP room results](network-r67.csv)

The sixteen-seat capped room failed at 4.78 m against the 4 m limit. It delivered 167,601 verified snapshots with p99 age 232.6 ms, and the host replay verified through tick 36,053. Rider 9 had a 4.78 m correction at source tick 8,318 with 14 commands pending. The replay shows its direction reversed in a close rider encounter four ticks later. Rider 7 had a 4.68 m correction at source tick 17,086 with 19 commands pending. Rider 7 and rider 5 changed velocity close together two ticks before that snapshot, while rider 7 remained mounted at full health. At the first encounter, rider 9 was falling and rider 16 had just grounded on the bank. The host reversed rider 9’s longitudinal velocity from −12.37 to +8.07 m/s. In a replay from the echoed snapshot, the client first met a projected rival a tick early and still had −3.47 m/s after the impact. At the second encounter, rider 5 reversed direction on the bank before touching rider 7. Replaying the two echoed frames through equal inputs reproduced 4.677 m of separation.

A guarded trial allowed coupled contact for up to four replay ticks when two observations showed stable approach and a clear path. Both variants left all 972 sampled poses in these windows unchanged. The shorter straight approach and the bank transitions leave too little evidence for that trial to act. The experimental rebound remains in research. Echoes in the host replay establish some accepted snapshot ticks. Exact arrival order and the camera’s existing offset are uncertain. The soak now logs the previous accepted frame, its acknowledgement, the immediate correction, the predicted rider state and the nearest rival at the first crossing.

The pinned capped-link repeat passed at both seat counts. Its worst corrections were 2.98 m at eight seats and 3.81 m at sixteen. Both host replays verified through tick 36,026. At sixteen seats the p99 snapshot age was still 232.6 ms. Admission timing and the resulting match differed from the earlier 4.78 m room. That failure keeps the network gate open. Run another homogeneous twelve-room matrix after a candidate addresses the bank contact.

A reconnect can receive a snapshot before the reliable history. The client now merges the available messages for the same seat and round, deduplicates by event sequence and retains older history it already received across another drop. A new seat or round starts a new history. The host catch-up is bounded, so events never delivered during an extended absence may still be unavailable.

### Rival contact and wall seams

The client now predicts the whole momentum exchange with an oncoming rival and replays that rival on its new path. It applied only part of the impact before. A rival running ahead only absorbs the speed at which you catch up. In the failing sixteen-seat recording, prediction errors over 4 m fell from 11 to 7 with 14 inputs pending and from 109 to 54 with 19. The encounter at tick 8,318 fell from 3.58 to 0.22 m.

A second fault parked a leading rival at a seam between two wall sections, so a follower galloping behind was predicted to brake almost to a halt. In the Red Gorge recording, the seam repair cut errors over 4 m from 40 to 19 with 19 inputs pending and added none. Neither change touches authority rules or recordings. These offline figures measure prediction error, which differs from the live soak correction.

A final matrix on the build with both fixes passed 10 of 12 rooms. The two 100 ms rooms failed, at 6.03 m with eight seats and 5.03 m with sixteen, both at a remount. The other rooms peaked at 3.79 m. In the three-minute capped arena rooms, Coop XL reached 2.65 m and Thornwatch 3.58 m, and Red Gorge failed at 4.63 m. No snapshot exceeded 1,020 bytes. The network gate stays open.

The same build then ran bot matches for two hours: 3,564 matches, no crash, and memory between 17 and 30 MB with no sustained growth. The playtest changes made afterwards are not covered by these runs.

## Results and audio

The result tests cover Ride, Cup retry, Team Frag, Cake, Nobody Dies and Furthest Run, plus ties, replay and revisiting Results. A transient result save failure leaves a retry pending for exit. That retry writes the settled profile without granting the award again. Cup speed resets between runs. Retrying an old saved heat preserves its prior credit even when the save predates the credit ledger. A persistent filesystem failure can still prevent saving. A test now blocks every write across repeated visits to Results, then restores the disk and checks for exactly one award.

Slowing a joust sound could push its low-pass filter beyond the valid rate and produce non-finite samples. The cutoff now follows the playback rate. An incoming joust is panned from its position relative to the listener. Mono devices receive the average of both channels. The six-second offline test plays music, crowd, calls and ride effects together. It checks finite samples, mute, mono agreement, warning direction and cue onset. Speakers, headphones, captions and real audiovisual timing still need a listening test.

## Graphics benchmark

`--benchmark` renders two repeatable offscreen windows. `--views 1` to `--views 4` selects distinct riders and uses the couch rendering layout. Leaving out `--views` alternates overview and saddle. Use `--preset ultra-low|low|medium|high|ultra`, `--warmup` and `--1080p` for a named configuration. Each CSV row includes p95, p99 and maximum frame interval, allocator samples and the hitch count. The diagnostic log places each hitch over 100 ms at its frame, seed and match tick. Frame intervals include pacing and waiting for offscreen GPU queries.

```sh
target/release/pecking-order --benchmark 600 --arena thornwatch --bots 16 --views 4 --preset medium --1080p --warmup 30
BENCH_RESOLUTION=720p BENCH_PRESETS='ultra-low low' BENCH_VIEWS='1 4' bash tools/benchmark-matrix.sh target/release/pecking-order
```

The software smoke covered the original camera path, one through four rider views, both rule profiles, an odd internal resolution and 1080p output. The matrix runner also collected two cases and cross-checked its CSV and hitch logs. These tests verify configuration and renderer behavior. Frame delivery with the full HUD, real controllers and measured input latency still requires target hardware.

## Verification on Linux

13 December, rules 67, the build in `dist/rules-67`:

| Check | Result |
| --- | --- |
| Workspace release suite | 1,140 passed, 84 opt-in tests skipped, zero failures. No new formatting or Clippy findings against the baseline. |
| Tool paths | Standard and Classic quick tournaments, eight-second shaped rooms and benchmark smokes passed. The packaged Linux game passed a four-view Standard smoke and a Classic smoke. |
| Code and packages | Both archives pass their checksums. The Linux launcher reports rules 67. All workspace targets, including tests, pass the Windows cross-check. The ZIP still needs a native Windows launch. |
| Lint | `tools/lint-baseline.py` records 224 existing formatting differences and Clippy warnings and fails on new ones. |
| Accessibility renders | Every menu page and the riding HUD at Huge text with reduced motion, reduced flashes and captions, at 720p and 1080p. Three faults were fixed: the lobby rider count sat under the rules button, the menu text buttons ran off their card, and the comfort list cut off with no sign of more below. Reduced mode removes the blast flash, hit sparks and camera punch-in; the rider's recoil and fall remain as the hit cue. |
| Audio | A six-second mix exported to stereo and mono without clipping. The mono file matches the stereo downmix and cues start within one tick. Nobody has listened to it. |
| Crate routes | No route change established. [Study and unapplied patch](studies/r67-crate-routes.md). |

## Reproduce the checks

Run from the repository root. The workspace suite uses loopback sockets. Capture tests require a graphics adapter. A software adapter is suitable for visual comparisons. Only hardware measurements can establish frame-time budgets.

```sh
cargo test --locked --release --workspace --no-fail-fast
cargo build --locked --release -p peck-session --example design
PROBE=routes target/release/examples/design > routes.csv
PROBE=routes-wide target/release/examples/design > routes-wide.csv
PROBE=speed target/release/examples/design
PROBE=ramp target/release/examples/design
PROBE=ramp-wide target/release/examples/design
PECK_CAPTURE_DIR="$PWD/target/preview-67" cargo test --locked --release \
  -p pecking-order --bin pecking-order -- --ignored --test-threads=1 \
  capture_ride_mix capture_review_menus capture_opening_sequence \
  capture_saddle_reins capture_grandstand_rivals capture_gadget_opportunities \
  capture_couch_match capture_guide_topics capture_guest_controls_sheet capture_readability
```

To repeat the focused HUD and capture run, use the same test filters.

```sh
PECK_CAPTURE_DIR="$PWD/target/preview-67-hud" cargo test --locked --release \
  -p pecking-order --bin pecking-order -- --include-ignored --test-threads=1 \
  ui::split_hud:: ui::hud_audit:: capture_couch_match
```

For a two-hour headless Linux loop of matches, settlement, rematches and replay verification, use the isolated profile test. It samples process RSS after each match. This covers the local client and profile path under accelerated simulation.

```sh
PECK_ENDURANCE_SECONDS=7200 cargo test --locked --release -p pecking-order --bin pecking-order local_match_endurance -- --ignored --nocapture --test-threads=1
```
