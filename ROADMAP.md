# Pecking Order release roadmap

Updated 12 December 2026 · Starting point 0.9.61, rules 60 · [Game and code review](docs/review-0.9.61.md) · [Extended validation](docs/validation-0.9.61.md) · [Illustrated graphics review](docs/art-direction-0.9.61.md) · [Build and play](README.md)

## 0.9.62 · rules 66

Read the [release notes](docs/release-0.9.62.md), [controls and validation record](docs/controls-r66.md) and [Windows upgrade instructions](docs/windows-upgrade.md). The [original implementation register](docs/implementation-r61.md) maps the 13 review findings to code and tests.

- **Handling.** The [Arena FPS trial](docs/arena-controls-r62.md) was the preferred ride. It is now the only steering scheme for Breakaway and gallop courses. Existing profiles keep personal bindings. Mouse and pad adjustments live in Game options and each guest has a separate pad sheet.
- **Arena and pickups.** [The Coop XL](docs/coop-xl-r65.md) gave the playtester more room. Keep both sizes. The [first inventory trial](docs/inventory-r63.md) led to [airdrop weapons and automatic gadget replacement](docs/inventory-r64.md). Next, measure how long players need to recognise a gadget and act on it at a gallop.
- **Bot difficulty.** The playtester found the bots too strong on XL. New riders face three Rookies. All seven difficulty steps passed the original checks and the twelve-seed cross-check. Watch the second Club bot joining and laser use in the smaller Coop during human testing.
- **Delivery.** Windows users should avoid uninstallers from 0.9.61 and earlier. Setup can upgrade an official 0.9.61 installation in place. Registered older installations need the portable ZIP in a separate folder.

### Next work, in priority order

1. **R9.** Finish sustained, recorded 8- and 16-player trials. The [capped eight-player run](docs/network-r66.csv) passed at 3.22 m. The interrupted sixteen-player run exceeded 4 m on a stationary EMP at tick 4,894. Test prediction through that throw, blind corners and remounts. Preserve the 4 m limit and publish failed runs.
2. **Inputs and readability.** Check guest handover and controller feel with real pads. Give each rider a short cue for when their gadget is useful. Check two, three and four views at the largest text size, with reduced motion enabled.
3. **Visual quality.** Refine close-up hands, reins and track surfaces. Keep expensive effects optional. Compare fixed views at every preset and repeat the time and memory measurements on a quiet GPU.
4. **Release confidence.** Retest a real Windows upgrade in a disposable account. Verify the setup file, shortcuts, ownership and preservation of unrelated files. Track crash-free sessions separately from automated tests.

This plan proposes a premium desktop release on Linux and Windows. Apple Silicon remains a source-build smoke target. The thresholds below are proposed acceptance criteria unless identified as existing checks. Owners are roles. Calendar dates depend on staffing and hardware. Each checkbox requires evidence on the candidate build.

## Premium release readiness

These checks describe the target for a premium release. A published development build can still have open hardware and playtest checks.

- [ ] **Network prediction · R9** — complete the [sustained matrix](docs/controls-r66.md#network-prediction) and test reconnection on separate networks. The [rules 62 baseline](docs/arena-controls-r62.md#final-mixed-room-run) reached a 6.02 m correction in the 16-seat capped room.
- [ ] **Arena FPS and couch play · R8** — verify strafe compensation, turn radius, shoulder comfort, breed differences and unplug recovery with two physical pads. Include an existing profile and a fresh one.
- [ ] **Windows packaging · R6** — run the [published-installer upgrade test](docs/windows-upgrade.md) in an isolated Windows account. The automated fixtures use inert replacements for the legacy executables.
- [x] **Progression · R1** — verify the 3,100 m test now yields zero frag XP instead of 77,500.
- [x] **Replays · R4** — repeat the card deletion fault test. After a card removal fails, a three-recording library trimmed to two must retain two.

The tables below preserve the acceptance plan. See the register for partial completions. The [extended validation report](docs/validation-0.9.61.md) describes the fault injections, the Windows source finding and the short network trials. Unchecked boxes still need evidence for at least one criterion.

## 1. Correctness and coverage

| Order | Lead | Work | Acceptance evidence |
| --- | --- | --- | --- |
| 1 | Gameplay engineering | [R1](docs/review-0.9.61.md#p0--r1--distance-enters-the-frag-economy) Separate score, score unit and reward credit. Write the failing test first. | A 3,100 m finish with no eliminations grants zero frag XP. Placement, challenges, career, replay and saved totals agree after restart. |
| 2 | Client engineering | R4 Account for a deleted replay even if its card cannot be removed. | Fault injection at both deletion steps proves starred files and the next eligible recording survive. |
| 3 | QA and build | R3 Add named standard and classic profiles to tournament, benchmark and network jobs. Record rules version, flags, seed, edition and adapter in output. | CI reports the selected rules and completes a match on each profile. [Extended validation](.github/workflows/extended.yml) runs the full probes and network matrix on demand. |
| 4 | Design and AI | R2 Compare Club pickup routes and attack choices on fixed seeds. Validate the best candidate with players. | Existing speed probe passes unchanged. Laser share below 60% and jousts at 8–20% for Club and Pro. Retain the current pacing checks and publish per-arena results. |
| 5 | Client engineering | R5 Stream the Gallery header check and protect old exports. | An interrupted migration preserves the original file. Failed exports report once and the run still saves to the profile. |
| 6 | Client engineering | R7 Check GIF finalization and buffered writes before announcing success. | A simulated full disk produces a visible failure and leaves no partial export. |
| 7 | Input engineering | R8 Clear stale guest input and retain seat ownership on controller loss. | Unplug during a held turn and a latched action. The next input tick is neutral and reconnect restores the correct guest. |

- [ ] Run the result matrix across Ride, Cup retry, Team Frag, Cake, Nobody Dies and Furthest Run. Include ties, disconnects, replays and repeat visits to Results. No duplicate award. Preserve old saves and recordings. Document any optional profile repair separately.
- [ ] Keep the three-crate boundary and the extracted settlement functions. Establish formatting and lint baselines in a separate change. Block new warnings in touched code and track remaining exceptions.
- [ ] Promote the balance job to a required release check once green. Attach before and after output to the candidate. No open progression or recording loss defects.
- [x] **R10 · UI** — correct the Field guide remount action. Verify the rendered label against active Jump and Use bindings for keyboard and controller across both rulesets.
- [x] **R13 · HUD** — guard tiny viewports against inverted bounds. Test a 1 × 1 surface, window restore and each split layout.

## 2. One polished Ride · The Coop

Start observation while milestone 1 is underway. Lock the reference experience only after scoring and balance are stable.

### Art direction and scalable graphics

Use the [illustrated review and reference shots](docs/art-direction-0.9.61.md) to approve the look of the game before expanding the rendering budget.

- [ ] **Every preset** — reframe Home around the selected rider, clear the opening shot, refine gloves and reins, unify typography and signs, and improve rider contrast against the stands. Preserve the cream, ink, orange and mint palette.
- [ ] **Optional Ultra** — prototype material highlights, contact shading, richer rider detail, atmosphere and crowd variation in The Coop. Give each costly feature a lower setting or an Off switch. Preserve Ultra low through High, Custom, saved settings and accessibility overrides. Add a separate split-screen choice and a quick revert.
- [ ] **Visual acceptance** — compare identical scenes and motion on each preset. Measure GPU time and memory after lowering settings. Verify that the new passes stop, optional resources are released and every gameplay cue remains visible. Validate Ultra on a discrete GPU before recommending it.

### Play and presentation

- [ ] **Design and research** — recruit 12 first-time players, six per input family. Include players who skip training. From a clean profile, ask them to play and rematch without coaching. Observe the jump from ramp step 3 to 4, where the baseline simulated death rate rose by 0.49 per minute and the new probe shows a rise of 0.12. Record time to first deliberate hit, slow-fire attempts, cause-of-death recall and voluntary rematch. At least 5 of 6 in each group should explain the speed requirement and land a hit within two minutes of gaining control. Retest failures with fresh players.
- [ ] **Controls and camera** — compare keyboard, mouse and pad through banked corners, wall recovery, remount, focus loss and guest drop-in. Capture input and presented frames together. Target p95 input-to-visible response under 100 ms locally at 60 Hz. No stuck toggles, lost rebinds or wrong-seat input.
- [ ] **UI and accessibility** — prototype a contextual slow-fire cue. Break up the guide around player questions. Check rematch, death replay, mute, rebind and return to play with pad alone. Test Huge text, reduced motion, reduced flashes and captions at 720p and 1080p. No blocked actions, overlapping critical labels or colour-only instructions.
- [ ] **Art and animation** — verify the R11 visibility fixtures show every intended rider before judging distance readability. Approve a reference sequence of launch, bank, slipstream, charged egg, joust, fall and remount. Inspect at game speed and frame by frame. Fix visible foot sliding, saddle gaps, camera clipping and distracting detail changes. Compare club and council riders at near and far distances.
- [ ] **Audio** — record stereo and mono mixes of the sequence with crowd, calls and music active. Verify transitions, threat direction in stereo and impact timing. At least 10 of 12 players identify the speed transition and incoming danger with audio enabled, then with captions alone. Test device loss and recovery.

**Exit evidence** — retain the build ID, anonymised observations with consent, reference clips, measured frame times and a list of outstanding defects. Design, art, audio and QA approve the same playable build.

## 3. Apply the quality standard across the game

**[Intel Iris Xe baseline](docs/gpu-0.9.61.md)** — all 12 short offscreen classic configurations averaged at least 59.79 FPS on Medium. Repeat Thornwatch at 1080p with 16 riders first. It recorded the highest p99 interval at 18.07 ms. The release check remains open for sustained Speed Kills play, frame presentation and p95 measurement.

**[Split-screen Speed Kills baseline](docs/split-gpu-0.9.61.md)** — two, three and four rider views met the proposed frame-time budgets in short offscreen runs. The rules 61 build combines glow requests and isolates filter samples across seat boundaries. Camera order, reduced flashes and divider tests passed. Repeat the measurements with controllers, HUD and live presentation.

| Lead | Coverage | Pass condition |
| --- | --- | --- |
| Rendering and QA | Reserve a quiet GPU with other test workloads stopped. Name minimum and recommended machines, drivers and presets before testing. Run each arena for 10 minutes after warm-up, twice, with 8 and 16 riders. Include full HUD, effects and actual presentation. | Proposed recommended 1080p60 target of p95 frame interval ≤17 ms and p99 ≤25 ms. Minimum 720p30 target of p95 ≤34 ms and p99 ≤50 ms. Record every hitch over 100 ms and resolve repeatable gameplay stalls. |
| Multiplayer | R9 Extend the [rules 61 retests](docs/network-r61.csv) and repeat the [original trials](docs/network-0.9.61.csv) for ten minutes each with standard rules and one room at a time. Test 8 and 16 seats under clean, 50 ms, 100 ms, loss, jitter and bandwidth cap profiles. Add real cross-network rooms, host exit, relay loss and rematch. | No state divergence, duplicate seat, stale public listing beyond expiry or repeated reward. For each supported recovery path, 20 forced drops return the correct seat or show an actionable timeout. Report recovery times. Investigate the 261.7 ms capped-link p99 age and 1,020-byte peak snapshot against the 1,024-byte limit. |
| Couch play | Run two, three and four views on both platforms. Unplug and reassign pads while joining, paused and reconnecting. | Each rider keeps their own inputs and readable critical HUD. Publish measured split-screen presets meeting at least the minimum frame target. |
| Design and content | Repeat the reference sequence in Red Gorge and Thornwatch. Test Cups, all courses, weekly rollover, old saves and the daily board offline. | Every scored mode explains its unit before play and after finishing. Progress survives upgrade and restart. No blocked course or unreachable reward. |
| Community and privacy | Walk through guest play, public listing, invites, passes, blocking, sign-out and diagnostics. | Private rooms stay unlisted. Revoked access stays revoked after restart. Shared diagnostics omit credentials and private invite details. |

- [ ] Keep replay fixtures for each supported rules generation and compare final outcomes across Linux and Windows. Require an explicit compatibility decision before changing simulation or recording format.
- [ ] Profile CPU, GPU, memory, audio and disk activity during repeated match transitions. Run a two-hour loop on each supported platform. No crash, lost save or sustained memory growth after warm-up.
- [ ] Decide supported languages before translation. Test long strings, glyph coverage and gamepad navigation against every supported language and text size.

## 4. Release candidate and support

- [ ] **Release engineering** — build both rider editions from pinned inputs. Verify asset rights and credits, sign Windows packages, publish checksums and test clean installation, upgrade, uninstall and rollback with existing profiles. Verify deep links on installed builds.
- [ ] **QA** — complete 200 consented beta sessions across the target matrix. Require at least 199 crash-free sessions, zero known data loss, progression blockers or repeatable crashes. Report sample sizes by platform and retest every fix. Long-term reliability needs a larger sample.
- [ ] **Production** — publish hardware requirements, accessible controls, online expectations, known issues and a recovery guide. Assign a release owner and rehearse restoring the prior build with compatible data.
- [ ] **Support** — review crashes, failed joins, save warnings and first-match feedback after 24 hours and seven days. Pause distribution on confirmed data loss or a repeatable launch failure. Reproduce, patch and repeat the affected gates.

Defer additional modes, larger rooms and new platforms until these checks pass. Revisit scope using observed player demand and measured headroom.
