# Pecking Order 0.9.62 · rules 66

[Release notes](release-0.9.62.md) · [Controls](../README.md#arena-fps-controls) · [Roadmap](../ROADMAP.md) · [Windows upgrade](windows-upgrade.md)

## One way to ride

The rider preferred the Arena FPS trial and the extra room in The Coop XL. The strongest objection was how quickly bots could finish a thrown rider. Both arena sizes remain available. The following measurements are bot simulations and engineering checks. Pad comfort and transfer to first-time players still need hands-on testing.

In Breakaway and on gallop courses, W or the left stick runs relative to the view. Roll right as you look left to keep the same line. A sharp cut bleeds speed over time. The bird and hands follow the run, with limited shoulder movement when glancing aside. The Copper Kite is the baseline, the Salt Heron turns more tightly and the Cinder Runner accelerates faster. Classic matches retain their rules. Old steering names can still appear in historical Gallery exports.

Open **Settings → Game options → Gameplay** to tune mouse sensitivity and vertical scale. **Controller** has stick sensitivity, vertical scale, separate movement and aim response, individual deadzones, rumble, stick swap, inversion and aim assist. D-pad left and right adjust a slider. In split-screen, press **Start** on a guest pad for that rider's settings. **B** or **Start** closes the sheet outside rebinding. Bindings remain editable in Controls.

| Mouse | Player 1 controller |
| --- | --- |
| ![Gameplay options at 660 pixels, including the two mouse sliders](visuals/r66-mouse.png) | ![Controller options at 660 pixels with separate aim controls](visuals/r66-controller.png) |

![Player 2's pad settings in a 540 by 324 split view with the largest text size](visuals/r66-guest.png)

These are interface test renders. The plain backdrop in the menu captures isolates the controls. The guest's position count and scroll indicator stay visible without hovering. The guest test steps through the whole list on a 330 × 220 surface and checks that every slider and the reset button fit when selected. At this size, Pause stacks the weekly challenges and combat tips below the controls. Tab and Down scroll both headings fully into the player's view.

Each rider sees their own shortcuts in the inventory. A slot without a direct shortcut shows the cycle button if one is bound. The fourth slot on a default pad reads **Y cycle**. A narrow guest view puts the four slots in two rows beside the health gauge. Layout checks cover a full inventory, remapped buttons and the largest text setting. At quarter-screen sizes, the joust reminder moves above the sight if the score or health gauge would be in its way.

A local pause discards guest button taps and clears latched fire. A paused LAN host leaves guests in the match. Opening the guest sheet while steering, or claiming that seat with a different controller, waits for the stick to return to centre before navigation. The D-pad still works immediately. A focused guest slider accepts that rider’s D-pad, keyboard and pointer input. Player 1’s simulated menu keys cannot adjust it.

## Ride difficulty

In Standard Speed Kills, Rookie bots wait to reacquire a thrown opponent. Club bots with only their starter also pause briefly. Bots take time to remount. Human recovery, protection and damage use the normal game rules. Earlier recordings keep the old timing. Clearing training no longer jumps a newcomer straight to seven Club bots.

The stand-in drives like a Rookie and never attacks. All four arenas play once per seed, per step. Each step must have a median of four to eight minutes, at most one timeout and an increase of at most 0.50 stand-in deaths per minute over the previous step. A top-two finish promotes a rider. Two last places in succession move them down a step.

| Step | Rookie / Club opponents | Standard seeds, deaths/min | Further seeds, deaths/min | Further seeds, median minutes |
| --- | --- | ---: | ---: | ---: |
| 1 | 3 / 0 | 0.85 | 0.92 | 6.0 |
| 2 | 2 / 1 | 1.24 | 1.16 | 5.1 |
| 3 | 2 / 2 | 1.65 | 1.60 | 5.2 |
| 4 | 3 / 3 | 2.00 | 2.08 | 5.1 |
| 5 | 2 / 4 | 2.41 | 2.31 | 6.2 |
| 6 | 2 / 5 | 2.68 | 2.53 | 6.2 |
| 7 | 0 / 7 | 3.03 | 2.88 | 6.8 |

All 84 original matches and 335 of 336 further matches reached the target. The single timeout was on step 1. An exploratory subset of the extra seeds (53, 211 and 610) saw a 0.60 increase on step 3. The full twelve-seed check measured 0.44 there. Test that promotion with new riders. On the original opening field, 27 of 198 frags followed an unseat in under a second, including 24 on the same tick. These counts cover the whole field. See [both runs](ride-r66.csv).

The speed probe completed 48 matches on target. Club bots scored 56% of hits with Laser Eyes and 13% of knock-offs from jousts. Pro figures were 58% and 12%. The aggregate targets are under 60% laser and 8–20% jousts. The smaller Coop still favours lasers, with 63.2% for Club and 64.4% for Pro. Compare the crate routes there against XL at 54.6% and 56.3% before changing damage again. See the [per-arena breakdown](balance-r66.csv).

Reproduce from the repository root.

```sh
cargo build --locked --release -p peck-session --example design
PROBE=speed target/release/examples/design
PROBE=ramp target/release/examples/design
PROBE=ramp-wide target/release/examples/design
```

## Network prediction

The shaped loopback test uses real local clients with a fixed simulation seed and link seed. Wall-clock scheduling, joins and seats vary. A pass needs settled final prediction, a verified recording, no correction above 4 m, no payload above 1,024 bytes and a 99th-percentile snapshot age below 100 ms for the 50 ms round-trip profile.

- Sparse updates could make a leader appear stationary on a rising bank. The forecast follows drivable slopes and glancing contacts, keeps the horizontal motion of thrown riders and stops at head-on obstructions.
- During an input stall the host may keep riding while its acknowledgement stays the same. Reconciliation now accounts for elapsed movement and keeps unacknowledged commands available for retransmission.
- The first revised 60-second runs measured 2.83 m with eight seats and 2.96 m with sixteen under the 7,000 byte/s cap. A longer eight-seat run found a 4.60 m change at a blind corner. The sixteen-seat run reached 8.01 m in a multi-rider collision before the process was interrupted. Those runs do not qualify as sustained passes.
- A sudden horizontal impulse now triggers a rate-limited early update for the affected rider. The client keeps room for new commands when an early latency spike would otherwise fill the host queue.
- The next ten-minute trials still exceeded the limit at 4.01 m and 5.44 m. Both replays verified. A delayed view can miss a rider arriving at a corner even when the host sends the collision promptly.
- Rules 66 can now send just the changed bytes of a confirmed snapshot when that saves space. Independent refreshes still arrive at the same cadence. In the eight-second checks, both Standard and Classic passed on the 50 ms and bandwidth-capped profiles.
- The revised ten-minute eight-seat cap trial passed with 82,910 checked snapshots, a 3.22 m maximum correction and all 36,026 ticks replayed. The sixteen-seat trial was interrupted. It had already crossed the limit at tick 4,894. Four riders were thrown together as a stationary EMP went off. One client's predicted position changed by 4.07 m, including 1.07 m immediately. The next investigation is whether the existing countdown can help predict the throw for riders who are still in range.

The sustained matrix started with two more ten-minute passes for eight riders. The clean link peaked at 2.51 m of correction. At 50 ms round trip, the peak was 2.30 m and the 99th percentile snapshot age was 33.2 ms. The 100 ms round-trip and packet-loss trials passed at 3.18 m and 2.13 m respectively. The jitter trial passed at 2.05 m. All five recordings replayed to the final tick. The process stopped during the next bandwidth-capped trial.

### Completed 0.9.62 matrix

The repeat on the same rules 66 binary ran all twelve ten-minute Standard rooms, one at a time. All 432,079 recorded ticks replayed successfully. Ten rooms passed. Both failures were corrections over 4 m in the sixteen-player room. At 100 ms round trip a rider went off the saddle at tick 35,787 and the correction reached 5.65 m. Under the cap a throw at tick 1,205 produced a 5.19 m correction. R9 remains open.

| Link | 8 players, maximum correction | 8 players, p99 age | 16 players, maximum correction | 16 players, p99 age |
| --- | ---: | ---: | ---: | ---: |
| Clean | 2.50 m | 16.5 ms | 3.15 m | 16.0 ms |
| 50 ms round trip | 2.50 m | 36.0 ms | 3.85 m | 32.7 ms |
| 100 ms round trip | 3.73 m | 66.5 ms | **5.65 m** | 66.0 ms |
| Packet loss | 2.14 m | 32.9 ms | 2.63 m | 32.5 ms |
| Jitter | 2.48 m | 16.5 ms | 2.90 m | 16.0 ms |
| 7,000 bytes/s | 2.45 m | 231.8 ms | **5.19 m** | 216.3 ms |

The clients checked 4,507,800 snapshots in total. The largest payload used 1,019 of 1,024 bytes. These results use The Coop, world seed 42, link seed 99 and shaped local UDP. The digest of the tested executable is `f4c1067003501e06a4ad730a5efd14292d2f5de30425f46f1cdad9069b306473`. See rows marked `repeat` in the table of measurements. Real internet recovery and cross-machine results are outstanding.

See the [run log](network-r66.csv) for each build, including failed and interrupted trials. The durations are requested durations. An interrupted trial has no final statistics. The 100 ms age criterion applies only to the 50 ms round-trip profile. Recordings are kept out of the public log.

To run the full twelve-case matrix on a host with local socket access, allow about two hours and free space for recordings.

```sh
cargo build --locked --release -p peck-session --example soak
SOAK_BIN=target/release/examples/soak bash tools/soak.sh
```

## Compatibility and verification

Old match recordings from the rules 62, 63 and 65 trials replayed through 11,703, 6,437 and 14,361 ticks respectively. Only synthetic fixtures are in the repository. Hosts and clients need matching rules 66 for live play.

Results tests cover Ride, Cup retry, Team Frag, Cake, Nobody Dies and Furthest Run. LAN reconnect preserves earned knock-offs within the same match. The client exposes a finish before consuming a waiting lobby reset, including on reconnect. A tied team match produces a Draw card. Previously saved profile totals are left intact.

The render checks exercise each quality preset, the four arenas, controller and mouse options, guest sheets and bright-seat isolation in two to four views. Software Vulkan checks correctness. The [earlier device measurements](gpu-0.9.61.md) remain historical. The next hardware checks are a quiet GPU run, two real pads with reconnect and a Windows upgrade using the published older installer.

The local release workspace suite passed 1,061 tests with 75 opt-in tests skipped. Separate runs passed 65 offline render, sound and capture checks, the second-launch handoff, the full Ride difficulty test and six design, tournament and network harness tests. Live relay probes and six diagnostic simulations were left out.

Club and Council Linux packages both ran the Standard and Classic smoke tests. The Council package produced 77 asset previews. Each edition's Windows installer and ZIP contained identical game executables. On Windows, CI exercised installation, upgrade and removal with inert fixtures. A separate test with an actual older installation remains open.
