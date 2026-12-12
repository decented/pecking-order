# Arena FPS playtest · rules 62

> **Playtest archive.** Rules 66 uses Arena FPS for everyone in Breakaway. The old steering menu below describes the earlier trial. See [current controls](../README.md#arena-fps-controls) and the [rules 66 results](controls-r66.md).

12 December 2026 · [Roadmap](../ROADMAP.md) · [Controls and setup](../README.md)

Choose **Ride** with standard rules. New profiles start with **Arena FPS**. On an existing profile, pause and check the steering setting. **Keys steer**, **Keys steer, steady aim** and **Look to steer** retain their previous movement. Classic matches and walking use their existing controls.

## A short handling check

Use the long straight in The Coop. Start on a Copper Kite and leave camera drift alone. Arena FPS only recentres on request.

| Input | Expected result |
| --- | --- |
| Hold W | The mount accelerates along the camera bearing. |
| Look 45° left with W+D, then 90° left with D alone | Travel continues straight. The neck and rein hands move out towards the right edge of the picture. |
| Stay looking left and switch D to W | The bird bends towards the camera, losing speed progressively. |
| Release the movement keys and look around | The bird coasts on its existing line. Press V to face that line again. |
| Face forwards and hold S | The bird brakes before running back. Looking backwards and pressing S instead keeps the original line. |
| Jump and look across the run | The view responds immediately. Steering in the air is weaker. |
| On a pad, rotate the left stick towards the right as you look left | The direction is continuous and partial tilt reduces the requested speed. |

Repeat one corner with each breed. Try the existing Keys steer setting for comparison. The most useful feedback is whether you can predict where the bird will land, whether the hard turn feels too wide or too sharp, and whether your arms obscure a target.

## Measured baseline

These are isolated 60 Hz movement tests on level ground with full input, without a draft, collision, slide or jump. Trot is 10 m/s. Full drive is 24 m/s. The final column starts at full drive and requests a 90° change.

| Breed | Time to trot | Time to full drive | Turn after 0.50 s |
| --- | ---: | ---: | ---: |
| Copper Kite | 0.93 s | 3.97 s | 63.1° |
| Salt Heron | 1.03 s | 4.40 s | 73.3° |
| Cinder Runner | 0.82 s | 3.50 s | 55.6° |

Copper Kite speed in the cut was 23.62 m/s after one tick, 20.24 after 0.25 s, 19.69 after 0.50 s and 20.69 after 0.75 s. It had completed the turn by 0.75 s. A compensated change of view matched straight travel with and without a draft. Run the measurements with `cargo test --locked --release -p peck-core arena_drive -- --nocapture`.

All breeds share jump height, collision dimensions and maximum speed. The live match keeps a rider’s personal breed fixed during a life. A saddle transfer uses the new mount. Breed handling applies to Arena FPS match movement. Bots, practice courses and older steering schemes retain their previous balance. Competitive parity between schemes remains an open playtest question.

## Camera and presentation

The head and rein hands follow the horizontal travel line. The shoulders turn up to about 26° and the elbow solver keeps the hand on the grip. A rear look lowers carried equipment. A stationary mount retains its last visible heading. Modern Breakaway views share the new riding pose across steering schemes. Older recordings retain their recorded simulation rules.

## Automated handling checks

Each of three breeds drove the same scripted 30-second turn in The Coop, Red Gorge and Thornwatch. The script swaps between W and the compensated 90° side look once a second, jumps every six seconds and deliberately drives into scenery. Before each tick the local predictor reads a fresh authoritative snapshot. All 16,200 predicted positions and velocities matched the authority. This isolates movement determinism. Network delay and packet loss require separate tests.

A first pass found a repeated turn penalty along walls. Arena FPS now checks for a blocking face within 18 cm when steering across the travel line. Once the bird has glanced along it, continued pressure follows the tangent. Steering out releases the assist. The longest continuous spell under 2 m/s in those nine runs was 52 ticks (0.87 s). Time at or above 10 m/s varied from 59% to 94% on these blind routes. The initial target of two thirds on every route was missed. The regression guards against a one-second stall, verifies that each run spends a majority of its time at a trot or above and checks the wall exit directly. Further tuning should compare deliberate cornering on a marked route.

For a local mixed room, build the release soak example, then run the following with loopback networking available. Alternating seats exercise Arena FPS and the older scheme. The usual workload remains available by omitting `SOAK_ARENA`.

```sh
cargo build --locked --release -p peck-session --example soak
SOAK_ARENA=1 SOAK_BIN=target/release/examples/soak SOAK_SEATS='8 16' SOAK_LINKS='rtt50 cap' SOAK_SECONDS=60 bash tools/soak.sh
```

## Rendered review

![Saddle view at fixed travel speed with six different camera angles](visuals/arena-controls-r62.jpg)

The top row shows forward and 45° left. The middle row shows 90° and 135° left. The lower row shows a 25° downward look and a 65° right look with the Egg Launcher. These are 24 m/s frames from The Coop on the High preset with shadows and speed FOV disabled for comparison.

The left grip remains just visible at 90° while the right hand and item leave the view. Looking right brings the held item into view. At 135° the saddle is clear of the picture. The downward view keeps the reins joined and the forearms visible. The camera test projects a point on the aim ray onto the screen centre, checks that changing equipment leaves the camera fixed and compares pixels at both side angles. Software Vulkan verifies composition and split-screen filter isolation. Frame pacing under real GPU load and motion comfort still need live play.

## Network evidence

The [network results](network-r62.csv) cover 60-second mixed rooms. The latency profile adds 25 ms in each direction. The limited bandwidth profile allows 7,000 bytes per second and a 1,800-byte queue. All runs use the same map and link seeds. Packet timing and player assignment can still vary. The correction limit stayed at 4 m throughout.

The first 16-player bandwidth test failed with a 4.78 m correction. At tick 1970, rider 9 was 21 input ticks ahead of the latest acknowledgement and followed rider 16 down a bank. The earlier forecast froze moving riders after two to four ticks. In a separate controlled 21-tick test the follower managed only 3.30 m. The revised client projects nearby runs for up to 24 ticks when measured motion matches the reported heading. Geometry limits the projection. The contact response considers the speed of a leader moving away.

A ground-only forecast lost the leader for a few ticks on the downhill. To isolate this effect, the same recording was replayed at each of 41 starting ticks from 1940 to 1980 with 21 recorded commands per prediction. With snapshots six ticks apart the worst position error fell from 7.94 m to 3.47 m after keeping horizontal motion through takeoff. That comparison measures future position against the recording. The live correction metric also includes the camera’s outstanding smoothing offset.

Another 16-player bandwidth test with the intermediate forecast recorded a 6.67 m correction at tick 3478. The authoritative rider went from 100 health to 1 and reversed direction immediately after an impact. The replay verified all 3,628 ticks. The initial failed recording also verified all 3,627 ticks. Late impact notification remains a distinct risk. Short passes do not establish sustained network reliability.

The bank forecast passed the earlier downhill replay but exposed two separate failures. The 16-player latency run hit 4.01 m when rider 16 took a sudden hit at tick 1829. The bandwidth run hit 4.92 m when rider 3 followed rider 15 over a low obstacle at tick 3258. Both recordings verified. In the latter case the horizontal collision sweep stopped a rising rival at the edge. The client now allows foot clearance and projects the observed rise up to jump speed when checking for obstructions. The boundary regression still prevents projecting through a full wall.

In the obstacle replay, using six ticks between snapshots and predicting 19 recorded commands from each of 41 ticks, mean position error fell from 1.54 m to 0.83 m. The worst fell from 6.79 m to 5.13 m. The start of a jump can still surprise a client before it sees the first airborne update. Keep jump approaches and sudden impacts in the longer 16-player tests.

### Final mixed-room run

| Seats | Link | Snapshots checked | 99th percentile age | Worst correction | Immediate change | Result |
| ---: | --- | ---: | ---: | ---: | ---: | --- |
| 8 | 50 ms round trip | 28,632 | 36.0 ms | 3.72 m | 0.72 m | Pass |
| 8 | Limited bandwidth | 7,213 | 216.0 ms | 1.44 m | 0.57 m | Pass |
| 16 | 50 ms round trip | 57,221 | 49.2 ms | 3.25 m | 0.25 m | Pass |
| 16 | Limited bandwidth | 11,133 | 232.9 ms | 6.02 m | 6.02 m | Fail |

The last failure involved client 14 using the older steering scheme. At tick 1392 the host acknowledged input 1371. The impact reduced health from 100 to 1 and changed forward and vertical speed abruptly. All 3,628 ticks verified independently. A deterministic replay can still produce a visible correction on a constrained network.

For the next network pass, measure how soon the affected seat receives an impact and how many inputs are outstanding at that moment. Compare immediate notification of major impacts with the existing snapshot schedule under the same bandwidth cap. Keep the 4 m limit and test both steering families. Do not count the short matrix as a release pass.

## Build and live checks

Run `./dist/rules-62/playtest/ride.sh` from the repository, or extract the Linux playtest archive and run `./playtest/ride.sh`. This uses a separate data directory. Choose **Skip** when first offered Basic training to go straight into Ride. If you use your normal game profile, check the steering setting in Pause.

![A live two-seat match showing forward, diagonal, left and pause views](visuals/arena-split-r62.jpg)

These are live game captures on a virtual 1080 × 648 display with the software Vulkan renderer. The top seat received keyboard and mouse events in sequence. The lower seat used the built-in padless QA guest. The bottom right shows the split pause menu. These views show independent cameras, controls and presentation. Their speeds include the bank and scenery contacts. Use the level-ground tests for exact speed comparisons.

The final release suite passed 970 tests with 75 ignored by default. Separate software checks covered viewing angles, split filter isolation, graphics presets, bloom, and menu captures. All nine earlier rules 61 network recordings replayed across 11,068 ticks. The Club and Council Linux packages passed two benchmark windows each on the software renderer. Windows x64 binaries matched their ZIP and installer payloads. Native Windows installation, physical controllers, listening tests and hardware frame times remain unverified.

## First live handling baseline

The player described the draft as the best movement version so far. Keep rules 62 as the comparison point. The Coop solo replay verified all 11,703 ticks. The Copper Kite spent 161.3 seconds mounted with Arena FPS active, averaging 18.8 m/s and peaking at 34 m/s. It was at or above the 10 m/s firing threshold for 85% of those ticks.

Of 474 mounted ticks with side input, 449 also had forward input. No mounted tick used right strafe alone. Test the full 90° left look with D alone separately. The steepest single-tick speed drop without a health change occurred at 2m 33s. Speed fell from 33.35 to 13.29 m/s as the bird redirected along a wall. Compare glancing and direct impacts before changing open-ground acceleration or cornering. This single session is a baseline for tuning, not a balance verdict.

## Crate and mouse wheel follow-up

In the first live match the Lasso Worm was collected at 1:08. Four cycle commands arrived between 1:23 and 1:31 while both extra weapon slots were empty. Three further crates came within pickup distance while the single gadget slot was occupied. An Egg Launcher entered slot 2 at 2:42 and again at 3:08.

The Linux playtest now keeps a gadget row with the Use binding and remaining uses above the numbered slots. Nearby crates indicate a full gadget slot. Scrolling without an alternative shows a short explanation. Wheel travel accumulates between ticks, including partial and multiple notches in either direction. The game still uses the two EGG pads for additional weapons in standard Ride. Crates do not replace a held gadget. This is a client update with no change to the rules or recording format.
