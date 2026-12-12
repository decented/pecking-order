# Extended validation of Pecking Order 0.9.61

11 December 2026 · rules 60 · [Review](review-0.9.61.md) · [Roadmap](../ROADMAP.md) · [Network measurements](network-0.9.61.csv)

The original evidence follows. See the [rules 61 register](implementation-r61.md) for subsequent fixes and retests.

**Release decision — hold the next Windows installer until uninstall preserves unrelated files.** On all platforms, correct the distance payout and replay cleanup before submitting a release candidate. Both defects now have failing examples. The multiplayer checks provide a useful short baseline, with a remaining question about responsiveness at low bandwidth.

## Files, saves and release engineering

### R6 · P0 · Uninstall can remove unrelated files

**Source finding.** The directory page in `tools/windows-installer.nsi:31–34` lets the player choose a destination. The game section copies its executable and documents there. The uninstaller at line 106 uses `RMDir /r "$INSTDIR"`. Files added by the player or already present in that directory can be removed alongside the application. No Windows uninstall was performed.

Use an explicit list of installed files and remove directories only when empty. Guard against overwriting unrelated files on install. Test a default install, a custom folder containing a sentinel file and subfolder, and a 0.9.61 upgrade in a disposable Windows VM. Add another file after installation. Verify all unrelated files and profile data survive removal. Verify owned shortcuts and protocol registration are removed only when still pointing at this installation. Include guidance for users of the older uninstaller.

### R1 and R4 · Two failures reproduced

Both probes ran in a temporary club-edition copy. They used synthetic state and temporary files. The reviewed tree and real profiles were untouched.

| Case | Setup and expected result | Observed |
| --- | --- | --- |
| Distance payout | Supply eight free-for-all scores headed by 3,100 and 2,900, an empty event log and House Rules. Pass the winner through the existing summary, award, career and replay functions. Expect zero frag credit. | 77,500 frag XP, 3,100 career frags and a replay card reading “1st of 8 · 3100 frags”. This exercises the result functions downstream of the simulation. |
| Replay cleanup | Create three unstarred six-byte files with valid cards. Set the file limit to two and byte limit to 1,024. Inject a card unlink error immediately after the first recording is removed. Expect two files left. | The trim reported one removal. Only one recording remained. |

### R7 · P2 · GIF export reports success on a failed final write

**Reproduced.** Calling `clip_export::encode` with four identical 32 × 18 RGBA frames and Linux's simulated full device returned `Ok("/dev/full")`. The small output fits inside the buffer. In `crates/peck-app/src/clip_export.rs:21–43`, the function finishes its frame loop and returns the path without checking encoder finalization or the buffered writer's final flush.

Write to a temporary sibling, explicitly finish the encoder, check the flush, then rename. Test a failed final flush and a failure midway through a longer export. Both should yield a visible failure, leave no published partial clip and preserve prior exports. Retain the existing looping GIF decode test.

### Distribution checks

The three local 0.9.61 downloads matched the local SHA-256 manifest. The portable Windows ZIP passed its archive test. The Debian package was extracted in temporary storage. Its game reported 0.9.61 and rules 60, desktop entry validation passed and AppStream passed with one pedantic notice. The packaged host verified **32,486 ticks across all 12 new recordings**. A muted Linux two-launch test passed with a single visible game window.

These checks establish local consistency. Signing, installation, operating-system integration, upgrade and rollback need separate release tests. The Debian packaging script copies only the README from the review documents. Bundle the linked reports too or use repository URLs in the packaged copy.

## Gameplay and input

The seven-step Ride ramp passed its existing check across **63 simulated matches**. The newcomer is a scripted stand-in. Use a human study for learnability.

| Ramp step | Matches reaching target | Median minutes | Stand-in deaths per minute |
| --- | --- | --- | --- |
| 1 | 9/9 | 4.3 | 0.98 |
| 2 | 9/9 | 6.1 | 1.29 |
| 3 | 9/9 | 4.2 | 1.34 |
| 4 | 9/9 | 5.8 | 1.83 |
| 5 | 9/9 | 6.6 | 1.93 |
| 6 | 8/9 | 6.5 | 1.83 |
| 7 | 9/9 | 7.2 | 2.29 |

Step 4 raises the death rate by 0.49 per minute, just inside the 0.50 limit. Observe the transition from step 3 to 4 and the single timeout on step 6 before raising difficulty. The separate Club Laser Eyes balance failure still stands.

All six additional core diagnostics passed. Rules 60 produced zero wedged runs in the 96-run movement survey. In the separate lane survey, The Coop's service-lane time fell from 46.6% in rules 59 to 0.0% in rules 60. Time below a trot fell from 24.9% to 7.2%. Preserve these cases when adjusting steering.

### R8 · P1 · A disconnected guest pad can leave stale input

**Source trace pending a physical test.** `gamepad.rs:195–249` clears the active controller on disconnect and builds the guest list from connected devices. `main.rs:3134–3165` updates guests present in that list. A missing guest gets no neutral sample. In `guest.rs:233–250,296–310`, the saved stick values and button states persist until updated or released. A guest whose stick was held can continue moving while their device is absent.

Track disconnects by guest ID and clear sticks, latches and steering immediately while retaining the seat for reconnection. Test player 2 disconnecting while steering and holding a toggle, then reconnecting on the same and a different device. Repeat online and with three guests. Assert neutral input on the next tick, no reassignment of player 1 and no guest inheriting another player's open controls sheet when a middle seat leaves.

## Network and replay

The existing soak executable ran with standard rules (48 for rules 60), a local host, real clients and shaped loopback traffic. Three cases ran concurrently at a time. Each session ran for 45 seconds after join. All 12 returned success and verified **333,776 snapshots** in aggregate. Each client settled to the authoritative state at its final received tick.

| Simulated link | 8 seats, p99 age | 16 seats, p99 age | 16 seats, largest correction |
| --- | ---: | ---: | ---: |
| Clean | 31.8 ms | 25.4 ms | 2.92 m |
| 50 ms round trip | 49.6 ms | 50.8 ms | 3.06 m |
| 100 ms round trip | 82.9 ms | 82.4 ms | 3.08 m |
| 2% loss | 33.0 ms | 32.4 ms | 1.51 m |
| 10 ms jitter | 28.3 ms | 32.3 ms | 1.39 m |
| 7,000 B/s cap, 1,800-byte queue | 166.4 ms | 261.7 ms | 3.70 m |

Age measures how old the latest received simulation state was when sampled. The correction column is the prediction error metric. The largest immediate correction in the capped 16-seat case was 0.70 m. Neither metric directly measures input-to-screen delay.

**R9 · P1 · Validate constrained links over a full match.** The capped 16-seat trial counted 157 downstream queue drops. The soak applies its 100 ms age limit only to the 50 ms round-trip profile. Its 4 m correction limit applies across profiles. The highest snapshot payload in any trial was 1,020 bytes against the 1,024-byte limit. Measure per-client age, snapshot size, actual wire size and visible corrections over ten minutes before setting a cap-specific threshold. Include crowded starts, split-screen guests and reconnects. No evidence here justifies increasing the payload limit.

## Visual, accessibility and sound review

All 15 selected capture and rendering tests passed, producing 258 PNGs and 21 WAV files. Selected images were inspected. The training offer presents a clear Skip choice and the lesson card explains the minimum speed. Preserve that clarity when bringing the guide into line with training.

### R10 · P1 · The Field guide shows Fire for remounting

**Confirmed in a rendered fixture and in source.** At 660 × 440 with Huge text, the Field guide's “Stay in the fight” panel labels the remount instruction **Left click**. The controls panel correctly shows Space for Jump and F for Use. The simulation checks Use, Jump or a pending jump beside the bird in `crates/peck-core/src/weapons.rs:1057–1069`.

The guide in `crates/peck-app/src/ui.rs:5759–5793` takes the second tip's control and attaches a fixed remount description. In Speed Kills the second tip is Fire. Only the classic array places Remount there. Use the existing `remount_binding` helper and resolve each action by purpose. Verify keyboard, pad, rebinding, unbound inputs, classic and standard rules. Add a text assertion beside the visual checks. A screenshot can render successfully while teaching the wrong action.

### R11 · P2 · Visibility fixtures can pass without showing rivals

The six range views target 15, 30 and 50 m. The second Coop and Red Gorge views face a bank and a rock wall respectively. In `crates/peck-app/src/vfx_capture.rs:1140–1172`, placement can skip a rival when a ground trace fails and there is no visibility assertion. Keep these views as occlusion tests. Add a clear route per arena, check line of sight and screen bounds for every required rival, and fail when a required subject is missing. Repeat in busy scenes with the gameplay HUD.

### Presentation observations

- **Track identity** — The Coop's oval, Red Gorge's stone arches and Thornwatch's elevated crossings read distinctly from above. At saddle height, the Gallery's pale lanes and small distant targets compete with the horizon. Test a stronger shape or contrasting edge at the next objective, especially on the low preset. Compare missed turns and time to orient.
- **Effects** — the software-rendered 12 m slipstream produces a visible wake. The same test rejected the 50 m and off-axis cases. Reduced flashes suppressed bloom in the tested scene. The local sight brightness checks passed on Low and High. Preserve these tests during lighting changes.
- **Small screens** — the 660 × 440 Huge Home sample truncates the next reward and a weekly objective. The quarter-screen 640 × 360 Controls list needs scrolling and displays small key labels. Check focus-driven scrolling and a way to reveal complete objectives with a pad. Avoid shrinking critical values just to fit a row.
- **Audio** — all 21 isolated PCM captures contained signal. No sample reached full scale. The highest observed peak was about −2.04 dBFS in the redline layer. Multiple simultaneous cues may still mask one another or overload the mix. Verify the combined output with music, crowd and gameplay active.

### Remaining validation

The original graphics captures used software rendering. A [hardware benchmark on 12 December](gpu-0.9.61.md) covered short offscreen tests on Intel Iris Xe. The [split-screen follow-up](split-gpu-0.9.61.md) measured two to four Speed Kills views and found a shared bloom issue (R12). Sustained gameplay with controllers and the complete HUD remains open. Human play, physical controller reconnects, live listening, full ten-minute network profiles, public internet rooms, Windows execution and macOS still require dedicated validation. No production source was modified.

## Repeating the checks

Run from the repository root. The loop below runs one case at a time to isolate load. Use a fresh directory on each run. The numerical rules value is specific to this version.

```bash
set -eu
cargo test --locked --release -p peck-core -- --ignored --nocapture
cargo test --locked --release -p peck-session --test ramp -- --ignored --nocapture
cargo build --release --locked -p peck-session --example soak --bin peck-host
out=$(mktemp -d)
for seats in 8 16; do
  for link in clean rtt50 rtt100 loss jitter cap; do
    run="$out/$seats-$link"
    SOAK_TWISTS=48 target/release/examples/soak "$seats" "$link" 45 "$run" >"$run.log" 2>&1
    target/release/peck-host replay "$run"/records/*.peck
  done
done
```

For the visual and audio checks, select the software adapter through the environment when the hardware is busy. In this run the sandbox exposed only software rendering. The command below uses the Mesa Vulkan software driver path on this Linux host.

```bash
out=$(mktemp -d)
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json PECK_DATA_DIR="$out/profile" PECK_CAPTURE_DIR="$out" \
  cargo test --locked --release -p pecking-order --bin pecking-order -- --ignored --test-threads=1 \
  capture_readability capture_arenas capture_preset_views capture_feel_sounds capture_training_pages \
  capture_front_door capture_round18_split capture_round18_huge_text capture_slipstream_scene \
  hdr_bloom_keeps own_laser_bloom capture_gorge capture_narrows capture_gallery capture_round16_access
```
