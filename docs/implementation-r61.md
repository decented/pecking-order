# Rules 61 implementation and test register

12 December 2026 · [Release roadmap](../ROADMAP.md) · [Original review](review-0.9.61.md) · [Original captures](art-direction-0.9.61.md)

**Historical results for rules 61.** See the [current release record](controls-r66.md) for later changes and retests. The 0.9.61 Windows uninstaller can delete unrelated files in its folder. Follow the [Windows upgrade guidance](windows-upgrade.md).

## Findings

| ID | Implemented change | Evidence and remaining work |
| --- | --- | --- |
| R1 | Settlement separates displayed score, unit and credited knock-offs. Rewards, challenges, career and replay metadata use consistent values. | A 3,100 m win without knock-offs grants zero frag XP. Tests cover reload, ties, actual scoring knock-offs, Cup, Cake and Team Frag. Existing totals remain unchanged. Complete the live disconnect and repeat-Results matrix. |
| R2 | Club bots seek pickups and retain charged eggs between passes. | Both unchanged speed and ramp gates passed. Rules 61 is required for live peers. The version guard keeps prior recording behaviour. Playtest the new pacing. |
| R3 | Benchmark, tournament and network harnesses default to standard rules and accept classic. CI exercises both. The extended workflow runs balance and network checks on demand. | Both software benchmark smoke tests produced two windows and 24 columns. Three example tests passed. Hosted CI and WARP remain unverified. |
| R4 | Trim counts removed recordings even when their cards fail to delete. A later pass retries orphan cards. | File and byte limit tests include failed recording removal, failed card removal, starred recordings and the three-to-two case. |
| R5 | Gallery checks the CSV header, migrates supported older formats via a sibling file and reports errors while retaining the profile run. | Tested large history, unknown headers, interrupted migration and unwritable exports. Legacy migration still requires reading the old rows. |
| R6 | Setup checks file ownership, collisions and known 0.9.61 payloads. Uninstall leaves unrelated content and changed files in place. | NSIS 3.09 compiled both license configurations with warnings treated as errors. Used the existing Windows executable and a test icon. Run [the Windows script](../tools/test-windows-installer.ps1) on clean, custom and upgrade installations. |
| R7 | GIF export checks encoder finalization, flush and sync before publishing. | Tests cover failed final writes, partial writes, preserving an earlier clip and successful encoding. |
| R8 | Missing pads clear held controls and latches. A returning pad recovers its seat. Y on a spare claims the first disconnected guest seat. | Local and network input tests, three-guest recovery and middle-seat removal are covered. Physical unplug, replug and online drop-in remain open. |
| R9 | Added per-client diagnostics and an immediate snapshot on transition to on-foot play. | See network trials below. Repeat ten-minute cases and real cross-network recovery before approval. |
| R10 | The guide reads active Jump and Use bindings directly. It explains the trot requirement. A blocked trigger shows the threshold at the sight. | Keyboard, pad and fallback tests plus a [660 × 440 guide capture](visuals/r61-guide.png). Test the prompt with first-time riders. |
| R11 | Clear fixtures require three grounded rivals, clear sightlines and in-frame projected positions. Separate terrain shots retain the previous obstructed angles. | Checked 15, 30 and 50 m forward distances across all three arenas. Projection alone cannot establish readability through particles and HUD labels. |
| R12 | Every drawn view contributes to the frame’s glow decision. Downsampling, upsampling and final filtering clamp taps to the current seat. | Tests vary the bright seat across two to four views. A synthetic HDR source at a divider blooms inside its seat and leaves adjacent seats black. Repeat presented split-screen benchmarks. |
| R13 | Skip HUD layout where inset rectangles cannot fit. Skip zero-area split render regions. | Tests check 1 × 1 and restored layouts for one to four seats. Exercise live minimise and restore on both desktop platforms. |

## Fixed-seed balance

Nine standard matches per skill, three per arena. Counts below use scoring hits as the denominator. The original Club laser share was 62.8%. The new aggregate is 801 of 1,351 (59.3%). Joust share is 220 of 1,351 (16.3%). Median match length was 6.8 minutes for Club and 7.5 minutes for Pro.

| Arena | Club laser | Club joust | Pro laser | Pro joust |
| --- | ---: | ---: | ---: | ---: |
| The Coop | 59.3% | 15.3% | 57.9% | 14.5% |
| Red Gorge | 58.7% | 17.7% | 59.0% | 12.6% |
| Thornwatch | 59.8% | 16.0% | 55.6% | 16.4% |

All 63 ramp matches reached their targets. The largest increase in simulated newcomer deaths was 0.39 per minute, between steps 5 and 6. The step 3 to 4 increase was 0.12. Human learning and enjoyment still need observation.

## Network trials

[Per-client results](network-r61.csv) from Linux loopback with shaped traffic, rules 61, match seed 42 and link seed 99. The 16-seat cap was 7,000 bytes/s with a 1,800-byte queue per direction. The original 4 m correction limit and 1,024-byte snapshot limit remain in force.

| Trial | Seconds | P99 age | Largest correction | Immediate movement | Max snapshot |
| --- | ---: | ---: | ---: | ---: | ---: |
| 16 seats capped, before early updates | 45 | 261.7 ms | 8.67 m | 8.67 m | 1,015 B |
| 16 seats capped, after early updates | 45 | 233.0 ms | 3.50 m | 0.50 m | 1,015 B |
| 16 seats capped, second repeat | 45 | 249.2 ms | 3.02 m | 0.22 m | 1,015 B |
| 8 seats, 50 ms round trip, standard | 8 | 49.9 ms | 1.30 m | 0.00 m | 618 B |
| 8 seats, 50 ms round trip, classic | 8 | 50.8 ms | 2.21 m | 0.04 m | 1,001 B |

The second 8-seat check passed both profiles with p99 ages of 49.8 ms on standard and 50.3 ms on classic.

A delayed EMP ejection reproduced the 8.67 m correction. The client reconciled to the correct position, but the camera jumped. The host now sends the transition between its regular paced updates. Both repeats passed and replayed 2,729 and 2,727 ticks. Seat assignment and timing varied. Downstream queue drops were 87 initially and 150 and 152 in the repeats, and only nine bytes of snapshot headroom remained. These short trials ran during other local build and test work. They cannot establish sustained improvement. The [extended matrix](../.github/workflows/extended.yml) runs one room at a time.

## Visual review of the implementation

The selected rider now faces the Ride menu. The cream card and right-hand progress panel frame the rider. Compact layouts reveal the weekly list on demand. The opening camera holds a clear title beat and suppresses the spawn protection rings during the introduction. Live play keeps those rings.

![Home with the rider between the two cards](visuals/r61-home.png)

[Opening](visuals/r61-opening.png) · [Compact Home](visuals/r61-compact.png) · [Graphics controls](visuals/r61-quality.png)

The reins now curve into the bridle, the cuffs have a seam and the glove moves with recoil. Ultra adds filtered surface grain, worn lines, enamel highlights, softer sunlight, reflected warmth, distance haze, crowd colour variation and a longer full-detail mount range. The changes are subtle in the fixed-camera comparison and the stands still compete with distant riders. More distinct fan groups, authored feather and crest variations, stronger contact shading and motion-tested anti-aliasing remain art tasks.

[Low](visuals/r61-low.png) · [High](visuals/r61-high.png) · [Ultra](visuals/r61-ultra.png)

These are raw offscreen captures from software Vulkan. Menu fixtures use the game camera with an SDR layout pass. The riding comparison uses the HDR effects chain with a fixed 1280 × 720 render target and shared scene assets to isolate shading and geometry. It does not measure preset render scale, texture residency, presented frame time or hardware headroom. Ultra is opt-in. The existing hardware recommendations remain in place.

## Validation and reproduction

The Linux release suite passed 937 tests with 74 ignored by default. The focused run passed 12 tests including explicit graphics captures, glow isolation, slipstream, sight brightness, controller labels, daily-board version checks and profile persistence. Some tests overlap the suite. The harness examples added three passes. Both software smoke profiles passed. Clippy completed with the repository’s existing approximate-constant allowance and outstanding warnings. These results cover the local council build. No release artifacts were published.

Run the following from the repository root. The graphics command needs a Vulkan or equivalent adapter. The captures here used Mesa llvmpipe. Loopback network tests require local socket access.

```bash
cargo test --locked --release --workspace --no-fail-fast
cargo test --locked --release -p peck-session --example tournament --example soak
cargo clippy --locked --workspace --all-targets -- -A clippy::approx_constant
PROBE=speed cargo run --locked --release -p peck-session --example design
PROBE=ramp cargo run --locked --release -p peck-session --example design
PECK_CAPTURE_DIR=target/review-frames cargo test --locked --release --workspace --bin pecking-order -- \
  --include-ignored --test-threads=1 capture_preset_views capture_readability split_filters_keep \
  every_arena_has_three ultra_round_trip guide_remount hud_survives capture_review_menus \
  events_for_another_day hdr_bloom_keeps own_laser_bloom capture_slipstream_scene
bash tools/benchmark-smoke.sh target/release/pecking-order 4 standard
bash tools/benchmark-smoke.sh target/release/pecking-order 4 classic
SOAK_BUILD_PROFILE=release SOAK_SEATS=16 SOAK_LINKS=cap SOAK_SECONDS=45 bash tools/soak.sh
SOAK_BUILD_PROFILE=release SOAK_SEATS=8 SOAK_LINKS=rtt50 SOAK_RULES="standard classic" SOAK_SECONDS=8 bash tools/soak.sh
```

The [roadmap](../ROADMAP.md) retains the human onboarding, audio, accessibility, animation, platform, signing, consented beta and post-launch gates. Completing the engineering changes does not establish a shipping quality level.
