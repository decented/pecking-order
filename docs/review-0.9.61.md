# Pecking Order game and code review

11 December 2026 · [70f8089](https://github.com/decented/pecking-order/tree/70f8089) · 0.9.61 · rules 60 · [Roadmap](../ROADMAP.md) · [Extended validation](validation-0.9.61.md)

## Whole review · updated 12 December 2026

**Follow-up** — The [rules 61 implementation register](implementation-r61.md) records the changes, verification and outstanding release work. Findings and source line references below describe the original 0.9.61 build.

**Hold release for three player-data risks.** Isolated tests reproduced incorrect progression rewards and excess replay deletion. The Windows uninstaller can also remove unrelated files from a custom install directory. That finding comes from source inspection and still needs a Windows test.

The [roadmap](../ROADMAP.md) covers all 13 numbered findings. P0 blocks a release candidate, P1 affects the main experience or its verification, and P2 covers narrower reliability and production improvements. The register supersedes these baseline statuses.

| Priority | Finding | Evidence |
| --- | --- | --- |
| P0 | [R1 · Furthest Run distance counts as frags](validation-0.9.61.md#r1-and-r4--two-failures-reproduced) | A 3,100 m result paid 77,500 frag XP in an isolated test. |
| P0 | [R4 · Replay cleanup can delete an extra recording](validation-0.9.61.md#r1-and-r4--two-failures-reproduced) | Injecting a card deletion error left one recording instead of two. |
| P0 | [R6 · Windows uninstall can remove unrelated files](validation-0.9.61.md#r6--p0--uninstall-can-remove-unrelated-files) | The installer permits a custom location and recursively removes that directory. |
| P1 | [R2 · Club bot balance](#p1--r2--the-standard-balance-check-fails) | Laser Eyes accounted for 62.8% of scoring hits against a target below 60%. |
| P1 | [R3 · Default test coverage](#p1--r3--default-checks-miss-the-advertised-rules) | Default benchmark and tournament runs use classic rules. |
| P1 | [R8 · Guest controller disconnects](validation-0.9.61.md#r8--p1--a-disconnected-guest-pad-can-leave-stale-input) | Source inspection found a path that retains the last input. Physical testing is pending. |
| P1 | [R9 · Constrained links](validation-0.9.61.md#network-and-replay) | All 12 short trials passed. At 16 seats the capped link reached 261.7 ms p99 snapshot age. |
| P1 | [R10 · Incorrect remount prompt](validation-0.9.61.md#r10--p1--the-field-guide-shows-fire-for-remounting) | The rendered guide displayed Fire where the game expects Jump or Use. |
| P1 | [R12 · Split-screen glow](split-gpu-0.9.61.md#r12--p1--the-last-view-controls-glow-for-everyone) | On 557 frames the last camera suppressed bloom requested by an earlier view. |
| P2 | [R5 · Gallery CSV export](#p2--r5--gallery-export-mixes-file-migration-with-match-completion) | Source inspection found synchronous history reads and ignored write failures. |
| P2 | [R7 · GIF export](validation-0.9.61.md#r7--p2--gif-export-reports-success-on-a-failed-final-write) | An export reported success on a simulated full disk. |
| P2 | [R11 · Visibility checks](validation-0.9.61.md#r11--p2--visibility-fixtures-can-pass-without-showing-rivals) | Terrain obstructed two views intended to assess distant riders. |
| P2 | [R13 · Tiny viewport HUD crash](art-direction-0.9.61.md#r13--p2--guard-tiny-viewports-during-hud-layout) | A 1 × 1 X11 surface triggered inverted clamp bounds in the riding HUD. |

**Graphics and styling** — The [illustrated art direction review](art-direction-0.9.61.md) examines the running game, including the opening, Home, saddle and combat views. It proposes a visual upgrade across presets and optional Ultra features with individual controls.

**Performance** — The [single-view benchmark](gpu-0.9.61.md) and [split-screen benchmark](split-gpu-0.9.61.md) averaged close to the 60 FPS cap on Intel Iris Xe. Both were short offscreen tests. The single-view run used classic rules and the split-screen run used Speed Kills. See [remaining validation](validation-0.9.61.md#remaining-validation) for the limits of these results and outstanding playtests.

## First-pass findings and source references

Paths below are relative to `crates/`. Line references describe the reviewed commit.

### P0 · R1 · Distance enters the frag economy

**Source trace and isolated result test.** In Furthest Run, `peck-core/src/furthest.rs:237–243` credits whole metres to `r.score`. The eight-rider target is 3,100. In `peck-core/src/matchplay.rs:1424–1427` this becomes `ScoreEntry.frags`. The place calculation needs that score. The reward calculation needs a different unit.

* `peck-app/src/main.rs:4464–4479,4558–4591` uses it for lifetime frags and builds a match summary. Setting the mode to House Rules leaves the value intact.
* `peck-app/src/progression.rs:521,549–550,573–597,965–974` pays 25 XP per unit. A 3,100-point finish implies **77,500 frag XP** before completion, medals and placement. The same value reaches the frag challenge at line 1127, career tally in `career.rs:178–184` and replay card in `replay_files.rs:57–78,366–376`.
* Regression case — finish a distance match with 3,100 points and zero credited eliminations. Expect first place, the correct distance, zero frag XP, zero frag challenge gain and no extra lifetime frags after reload. Compare with a seven-frag Ride worth 175 frag XP. Cover an actual knock-off separately and decide its reward explicitly.

Keep the recorded numeric score compatible. Introduce a mode-aware result at the point where standings become rewards, with distinct placement score, display unit and eligible frag count. Use it for live and reconstructed results. Never infer old overpayments from a large lifetime total alone.

### P1 · R2 · The standard balance check fails

**Measured.** The release design probe ran nine eight-bot matches per difficulty and nine more with jousting off. All 27 standard matches hit their target. Median durations were 5.2 minutes Rookie, 6.3 Club and 7.5 Pro. Preserve that pacing.

Club Laser Eyes accounted for **819 of 1,305 scoring hits (62.8%)**, failing the strict under-60% check in `peck-session/examples/design.rs:905–933`. Jousting accounted for 14%, inside the existing 8–20% band. Removing jousting raised the laser share to 73%. These are bot outcomes. They cannot establish human weapon preference.

First log time with alternative equipment, pickup routes, missed opportunities and conversion by arena in `peck-core/src/brains.rs`. Compare one change at a time with identical seeds. Check human replays before changing damage. A global change could make a beginner's first successful attack harder.

### P1 · R3 · Default checks miss the advertised rules

Ride selects `Twists::STANDARD` in `peck-app/src/main.rs:1326`. In `peck-core/src/matchplay.rs:100–138,472–483` the derived default is zero, while standard enables Breakaway and Joust. The benchmark at `main.rs:6401` and `peck-session/examples/tournament.rs:7–15` inherit zero. The soak script also starts with zero unless extra cases are requested. The first-match HUD fixture already selects standard explicitly.

The Windows smoke check verifies frames, CSV shape and crash reports. Neither CI job invokes the failing balance probe. Add named standard and classic cases, print the selected rules and assert them in the harness. Avoid changing the shared default globally because Cups and compatibility tests depend on classic play.

### P0 · R4 · Replay cleanup can remove an extra recording

**Reproduced by injecting a card deletion failure.** `peck-app/src/replay_files.rs:136–146` removes the recording first and can then return an error removing its card. At lines 296–312 the trim reduces its count and bytes only on success. If the first card removal fails, the next unstarred recording can be deleted even though the limit is already met.

Use a temporary library one file above the limit. Inject a card unlink failure after a successful recording unlink. Assert exactly one recording disappears, the orphan is reported and a retry touches only the card. Repeat for the byte limit and a starred neighbour. Return separate outcomes for the two removals.

### P2 · R5 · Gallery export mixes file migration with match completion

`peck-app/src/main.rs:4747` calls `gallery_runs.rs:158–191` synchronously. Every finish reads the entire CSV to inspect its header. A changed header triggers an in-place rewrite and write failures are discarded. The in-profile history is separately bounded. The risk concerns export integrity and finish latency. No hitch was measured.

Read the first line only on the normal path. Migrate known formats via a sibling temporary file, preserve unknown formats and surface a non-blocking export warning. Test a large history, interrupted migration and a read-only folder independently of XP.

## Game experience and production review

| Area | Evidence and decision |
| --- | --- |
| Learning and controls | Basic training observes steering, firing, egg charge, jousting and a finish in sequence. The Ride difficulty ramp offers a natural next step. Keep the training skippable. Observe first-time keyboard and pad players who skip it, especially when stationary fire appears unresponsive. |
| HUD and accessibility | In the 720p first-match fixture the reticle has space, but speed and equipment sit in opposite corners. Six samples show 6–7 panels and 0–1 world labels. The Field guide packs two columns of dense copy into one screen. Test a short speed requirement beside the reticle on failed input, using shape and text as well as colour. Verify with actual scenery, Huge text and four views. |
| Results and replay | The sampled Huge results screen gives Rematch strong priority. XP, friend requests and standings compete on the right. Test whether players can explain a death and find its replay before adding more post-match notifications. |
| Art and animation | Copper Kite's run sheet and turntable show a clear long-neck silhouette and strong wing contrast. Preserve that identity. Review foot contact, saddle slip, rider clipping, distant silhouettes and shadow stability in motion on banks and landings. Static sheets cannot settle these questions. |
| Audio and feedback | `sound.rs` already prioritizes crowd reactions, ducks ambience and pans cues. Test whether players hear the speed transition and locate danger over crowd, music and calls. Repeat muted with captions and reduced flashes. Listening quality remains unverified. |
| Modes and progression | Cups deliberately use classic rules. Basic training explicitly enables standard plus Joust in `basic_training.rs:65`. Label the transition in Cup setup. Keep experimental rules opt-in and show scoring units before launch. |
| Online and couch play | Prediction, rejoin, room discovery, optional identities and guest seats create many transitions. Exercise disconnect during rematch, controller reassignment and a guest leaving while the host rotates arena. Verify seat ownership, results and privacy settings after each. |
| Architecture | The deterministic core, session layer and desktop client are useful boundaries. Inside the client, `ui.rs` spans 11,747 lines and `main.rs` 7,361 including tests. Start extraction with result settlement where the scoring bug crosses systems. Add equivalence tests before moving input, page routing or audio logic. |
| Delivery | CI exercises Linux and Windows with club riders. This checkout includes the council pack. Test both editions, clean installs and upgrades. The README describes unsigned Windows builds. Plan signing, reproducible release manifests and rollback before wider distribution. |

## Verification record


Run from the repository root on Linux with the council submodule present. The initial sandbox run blocked network tests and was stopped. The complete rerun with socket access is the result below.

| Check | Result |
| --- | --- |
| `cargo test --locked --release --workspace --no-fail-fast` | 896 passed, 0 failed, 72 ignored |
| `cargo clippy --locked --workspace --all-targets -- -A clippy::approx_constant` | Passed the CI lint policy with warnings, including 59 for the game binary |
| `cargo fmt --all -- --check` | Failed with differences in 35 files |
| `PROBE=speed cargo run --locked --release -p peck-session --example design` | Failed the Club laser-share gate described in R2 |
| `cargo run --locked --release -p peck-session --example tournament` | Six classic matches completed over three arenas, four and eight riders |
| `bash tools/benchmark-smoke.sh target/release/pecking-order 4` | Passed both windows, 24 CSV columns, no crash report. Software Vulkan llvmpipe at 720p, three bots. |
| `target/release/pecking-order --asset-check /tmp/po-art` | Completed. Inspected selected turntables and run frames. |
| `PECK_CAPTURE_DIR=/tmp/po-shots cargo test --locked --release -p pecking-order -- --ignored --test-threads=1 capture_first_match_hud capture_round20_merged` | Two additional capture tests passed. Reviewed selected UI fixtures. Their blank backgrounds and portrait placeholders do not represent the live scene. |

The asset and smoke checks used the local release executable reporting 0.9.61, rules 60. This is a system-level review with targeted source tracing and automated play. During the first pass no interactive human playtest, physical controller or listening session, hardware GPU benchmark, Windows or macOS run, public internet session or full shaped network soak was performed. The roadmap makes these gaps explicit. No gameplay fixes were applied during that first pass.
