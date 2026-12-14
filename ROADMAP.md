# Pecking Order release roadmap

Updated 14 December 2026 · Starting point 0.9.61, rules 60 · [Game and code review](docs/review-0.9.61.md) · [Extended validation](docs/validation-0.9.61.md) · [Illustrated graphics review](docs/art-direction-0.9.61.md) · [Build and play](README.md)

## Current work · rules 67 local preview

**0.9.63 (rules 68) is the public release**, published 14 December: see the [release notes](docs/release-0.9.63.md). The text below was written while it was a preview. The [preview notes](docs/preview-r67.md) track changes beyond that tag. Rules 67 rooms need peers on the same build. Keep the public packages, player profiles and the preview separate. The archives in `dist/rules-67/` include the prediction fixes below.

Work is ordered by what it waits for. The first list needs no people or extra hardware. The second holds until they are available.

### Network evidence · 14 December, rules 68

Two ten-minute matrices on small Coop, each with the three capped arena rooms. No snapshot exceeded 1,020 bytes, and p99 snapshot age at 50 ms was 34 ms or less.

| Run | Pinned executable | Matrix | Arena rooms | Rooms over 4 m |
| --- | --- | --- | --- | --- |
| First | `2504c42b…` | 11 of 12 | 3 of 3 | Sixteen seats, 100 ms: 4.38 m |
| Second, first fix | `91f48665…` | 10 of 12 | 2 of 3 | Sixteen capped 5.03 m, sixteen 100 ms 4.15 m, Red Gorge 4.17 m |
| Third, both fixes and drain reported apart | `fcee0e53…` | 11 of 12 | 2 of 3 | Sixteen capped 4.31 m, Red Gorge 6.70 m |

Traced causes:

- **Rival parked at a bank corner (fixed).** The forecast slid off an angled wall into the bank and back until its path ran out, so the follower braked behind a rival the forecast had stopped. It now runs up the corner, as the rider does.
- **Slipstream behind a rival who has left (fixed).** On a capped link the client can replay 50 or more inputs from one snapshot. With no forecast it drafted the whole way behind where a rival had been, and ran 9 m/s too fast. Past 24 ticks it now starts no slipstream the host has not reported. The recorded encounter falls from 5.02 to 3.38 m.
- **Harness drain (test fault).** In the last second the test client stops sending input and only waits for the host to catch up. No player does that. The Red Gorge 4.17 m fell there, with the acknowledgement frozen at the client's last input. The harness now reports that second as `drain_correction_m`, apart from the limit. Earlier results are left as measured.
- **Remount (open, known).** A jockey on foot catches a returning bird and leaves at 42 m/s before the client hears of it: 4.15 m.
- **Graze beside a corner (open).** The forecast put a rival a few centimetres inside contact range beside a wall corner: 4.04 m.

Rules and recordings are unchanged by both fixes. Scored offline against all 30 recordings from the two runs, no recording has more errors over 1 m or over 4 m, or a higher peak, than the original client. **The gate is still not met.** The third run passed 13 of 15 rooms. Both failures were on the capped link. In Red Gorge a slow rival against the wall swerved away and sped off just after a snapshot; the client had braked behind it, and no forecast could know the rival would steer. In small Coop the 4.31 m peak was a rider knocked off two ticks before the client heard of it. Two smaller readings in that room, 4.04 and 4.15 m beside a rival, were not replayed. Red Gorge’s 6.70 m is the largest of the three runs; the original client scores the same peak on that recording with 30 inputs pending, so the two fixes did not cause it. No further matrix runs are planned until there is other work for them to run behind.

### Latest network evidence · 13 December

Two client prediction faults are fixed. Authority rules and recordings are unchanged.

- **Rival contact.** The client now predicts the whole momentum exchange with an oncoming rival and replays that rival on its new path. It applied only part of the impact before. In the failing sixteen-seat recording, prediction errors over 4 m fell from 11 to 7 with 14 inputs pending and from 109 to 54 with 19. The encounter at tick 8,318 fell from 3.58 to 0.22 m.
- **Leader parked at a wall seam.** A packed rival position just inside a wall stopped its projected path at the next wall section, and a follower galloping behind it was predicted to brake almost to a halt. The seam repair now applies however far ahead the seam is. In the Red Gorge recording, errors over 4 m fell from 40 to 19 with 19 inputs pending, with none newly over the limit.

Offline figures measure prediction error from every recorded authority pose. They are a different figure from the live soak correction.

**Live rooms on the final build** (both fixes, pinned executable `0a644d39…`, small Coop, ten minutes each unless stated):

| Rooms | Result |
| --- | --- |
| Eight seats: clean, 50 ms, loss, jitter, capped | 5 of 5 passed, worst 2.67 m |
| Eight seats, 100 ms | **failed at 6.03 m** |
| Sixteen seats: clean, 50 ms, loss, jitter, capped | 5 of 5 passed, worst 3.79 m |
| Sixteen seats, 100 ms | **failed at 5.03 m** |
| Sixteen seats capped, three minutes: Coop XL and Thornwatch | 2.65 and 3.58 m passed |
| Sixteen seats capped, three minutes: Red Gorge | **failed at 4.63 m** |

The matrix passed 10 of 12, so **the network gate stays open** and the 4 m limit is unchanged. No snapshot exceeded 1,020 bytes, and p99 snapshot age at 50 ms was 34 ms or less.

- Both 100 ms peaks are remounts the client learns of from the host. In the eight-seat room a jockey on foot caught a returning bird and left at sprint speed in one tick. A forecast for that catch was [tried earlier](docs/preview-r67.md) and not adopted.
- Red Gorge also had a 4.34 m remount. Its 4.63 m peak followed a wall stop at about 30 m/s with 18 inputs pending, and is untraced. So is a 4.02 m correction in the sixteen-seat 100 ms room.

An earlier build with only the first fix failed both sixteen-seat 100 ms and capped rooms (6.04 and 4.61 m) and Red Gorge (4.73 m). The older correction at tick 17,086 does not reproduce from its recording and remains unexplained.

### 1 · Can proceed now

Status on 13 December. The final rooms and the endurance loop ran on one pinned build in `reports/r67-final-20261213T125223Z/`.

| Order | Work | Status |
| --- | --- | --- |
| 1 · R9 | Twelve-room matrix and Red Gorge comparison. | Run on the final build: 10 of 12 matrix rooms and 2 of 3 arena rooms passed. The gate is not met. |
| 2 · R9 | Trace the corrections over 4 m. | Wall seam fixed with a test. Remount and unseat corrections have written causes. Three readings stay untraced: tick 17,086, Red Gorge 4.63 m and a 4.02 m at 100 ms. |
| 3 · R1, R3, R4, R5, R7 | Fault tests and tool paths. | Done on rules 67: card and replay deletion, simulated full disk, interrupted export migration, persistent save failure and recovery, the result matrix across modes, Standard and Classic tool paths. Hand play is still needed for real match finishes in each mode, a restart of the running game, a genuinely full disk and link loss between two machines. |
| 4 · R2 | Pro crate routes. | [Studied](docs/studies/r67-crate-routes.md). No change established; one patch held for playtesting. |
| 5 | Huge text, reduced motion and flashes, captions, stereo and mono. | Three layout faults fixed. Listening and player judgement stay in list 2. |
| 6 | Formatting and lint baselines. | `tools/lint-baseline.py` detects new findings, and CI now has a job for it (see 12). |
| 7 | Preview archives, suite, Windows cross-compile, notes. | Done. [Preview notes](docs/preview-r67.md) |
| 8 | Two-hour Linux endurance. | Passed on the pinned build: 3,564 matches, no crash, memory 17 to 30 MB with no growth. Later client changes need it repeated for a release. Repeated 14 December on rules 68 with the review fixes (`reports/r68-endurance-20261214T071642Z/`): 5,266 matches in two hours, no crash, memory 17 to 30 MB with no growth. That build predates Clover Downs, the all-riders map and the 15-damage peck. |
| 9 | Finish real bot matches in all six modes of the result matrix, reload the profile from disk and compare Results, replay and career totals. | Done. A test has bots finish Ride, Team Frag, Cake, Nobody Dies and Furthest Run, plus a retried Cup heat to its time limit, then restarts and compares settings, career and the replay card. It passes. |
| 10 | Loopback tests for host exit, relay loss, rematch and seat recovery across LAN, room codes and Keeps. | Done. Rematch and seat recovery already had tests. Added one: a seated match outlives losing its relay, and ends cleanly when the host closes. Cross-network rooms stay in list 2. |
| 11 | Old saves, Cups, courses, weekly rollover and offline daily play after an upgrade. | Done. Old saves, Cups and course data already had tests. Added weekly rollover and a saved daily best. The stored ghost record is unchanged since 0.9.62. |
| 12 | Enforce the lint baseline and the balance probes in CI with a pinned toolchain. | Written: `lint` (pinned Rust 1.100.1) and `balance` jobs in CI. Not yet run there. That needs a push, which needs your approval. |
| 13 | Check the rider visibility fixtures and distant rider contrast against the stands from captures. | Done. Every required rider is in view in all four arenas. A rival 30 m away is very hard to pick out against the grandstand on the lowest and High presets. **14 December:** in play, scenery beyond about 24 m and above the floor is now paler and less saturated, so riders stand out in all four arenas. It waits for your eye. |

### 2 · Waits for people, hardware or a decision

**The controller session is the pivotal one.** It can retune handling, and a retune means repeating items 1, 4, 7 and 8 above. Hold the final candidate matrix and endurance run for release until it is done.

| Order | Needs | Check | Evidence to retain |
| --- | --- | --- | --- |
| 1 | Owner and two physical pads | Use The Coop XL with a fresh profile and an existing one. Try look-left/strafe-right, per-guest settings, a held action across unplug and replug, and an unprompted gadget pickup. Extend to four players at Huge text when pads are available. | Controller models, connection type, seat, settings, observed behaviour and a short clip of any fault. |
| 2 | A decision | Is rules 67 heading for public release? Is Pro laser share under 60% per arena a release requirement? Which machines and languages are supported? | The answers set which checks below block a release. |
| 3 | A disposable Windows account | Run the [published-installer upgrade](docs/windows-upgrade.md). Test the portable ZIP with a fresh profile using `ride.cmd`, then a disposable copy of a real-format 0.9.62 profile using `PECK_DATA_DIR`. Run the two-hour Windows loop. | Installer sentinel and removal results kept apart from profile migration. Bindings, settings, XP, Cup credit and starred replays after restart. |
| 4 | A quiet GPU and a real display | Start with sixteen-rider Thornwatch at 1080p Medium with the full HUD, in one and four views. Validate Ultra on a discrete GPU. | Build hash, driver, display, presented-frame capture, memory after warm-up and hitches. |
| 5 | A second machine on another network | Real cross-network rooms, redial and rejoin across LAN, room codes and Keeps, host exit and rematch. | Recovered, timed out and failed attempts with recovery times. |
| 6 | New players and listeners | Onboarding, step 3 to 4 promotion, rider readability, and audio on speakers and headphones. | Anonymised observations with consent. |

Record the build ID and artifact hash, test conditions, command or steps, and a link to the result for each gate. For network runs, keep the pinned executable hash and record which rooms passed, failed or were interrupted. For playtest and beta evidence, agree on the session and cohort definitions before collecting results.

### 3 · Playtest requests · 13 December

Started on 13 December at your request, so the rules 67 build must be requalified afterwards. All three can be built without extra people or hardware. Each ends in a cut to play, and the look and feel is approved by playing it. They change drawing and menus only, so rules, netcode and old recordings stay as they are.

- [ ] **F1 · Slim replay controls** — the replay panel takes too much of the picture. Add a button, key and pad binding that folds it into one thin strip with play or pause, the timeline, the camera choice, expand and exit. Keep every other setting in the full panel. Remember the choice between replays, in saddle, chase and Killer's view. Pass at 720p, 1080p, Huge text and pad alone. **Built 13 December, waiting for you to play it:** H, pad Y or the button folds the panel into a strip and back, and the choice is remembered. It passes the layout checks; 720p, Huge text and pad alone still need a look in play.
- [ ] **F2 · Lean and carve** — birds stand bolt upright whatever they are doing. Lean bird and rider together: forward when driving hard, back when braking, and into left and right turns, in proportion to speed and turn rate. The motion should read like carving on a BMX or snowboard (the reference is Riders Republic). Apply it to your own bird, rivals, bots and replays. The first-person view stays level and the rider's head stays upright, while the body and bird tilt beneath it. Keep feet planted, weapon aim true and the saddle joined. Reduced motion tones down your own bird's lean. Judge the feel with leaning alone first; a change to steering itself would alter the rules and the Arena FPS handling, so it needs a separate decision. **Built 13 December, waiting for you to play it:** birds and riders bank up to about 26 degrees and pitch with drive and braking, live and in replays; your view stays level while your bird’s neck and reins tilt, at under a third of that with reduced motion.
- [ ] **F3 · Bigger knock-offs** — make a kill or unseating easier to read: throw the jockey further with more tumble, and give the bird its own stagger or tumble before it gets up or runs off. Keep it deterministic so replays match, stop bodies passing through walls and floors, and hand the bird back to its real position before it can be mounted. Scale by weapon and impact speed. Check that reduced motion still works and that the fallen camera keeps the jockey in view. **Built 13 December, waiting for you to play it:** jockeys are thrown further with more tumble, and a loose bird rolls and hops before it runs off.

Suggested order: F1, F2, F3. F1 is small and makes F2 and F3 easier to review in replay.

### 4 · Reported bugs · 13 December

Neither changes the rules.

- [ ] **B1 · Menu birds move as one** — the three birds on the main menu nod in step. Give each its own timing and a mix of idle movements beyond the nod: small steps, weight shifts, head turns and ruffles. Let the riders fidget too, independently of each other and of their birds. Reduced motion calms them without putting them back in step. **Built 13 December, waiting for you to play it:** each bird on Home and the podium keeps its own timing, head turns, weight shifts and short steps, and each rider looks around on their own.
- [ ] **B2 · Your name is not used** — a name entered in Settings should replace the chosen character's name wherever that means you: Results, the scoreboard, kill feed, name tags, death recap, replays and what other players in the room see. The character keeps its looks. With no name set, show the character name as now. Clean and length-limit names as today, and test long names with Huge text, couch guests and a signed-in Signet name. **Built 13 December, waiting for you to play it:** your name replaces the character’s in Results, standings, feed, markers and death card, rooms share typed names, and replays keep them.

### 5 · Weapons and joust redesign · needs new rules

A playtest request from 13 December. These change the rules, so they ship together as a new rules version after the rules 67 candidate. Old replays keep playing under the rules they were recorded with. Each step ends in a cut to play, and bots, the sight prompts, Field guide, both control schemes and the balance probes move with it.

- [ ] **W1 · Lose everything when knocked off** — today weapons fall only when you are killed. Being knocked off your bird should also take every weapon and gadget. **Built 13 December (rules 68), waiting for you to play it.**
- [ ] **W2 · Slingshot always there** — a slingshot you can always scroll to, alongside the laser. It is weak and fires at any speed, including standing still. With no other weapon it is your default. Below laser speed it is selected; once fast enough the laser takes over. A choice made by hand should not be overridden until the speed band changes. **Built 13 December (rules 68), waiting for you to play it:** with nothing else in hand the slingshot fires whenever you are too slow for the laser, and one step of the wheel holds it at any speed. **14 December:** bots now sling when too slow for the laser, out to 14, 16 and 26 m by level.
- [ ] **W3 · Mystery boxes** — crates and gadgets show no name or icon before pickup, so every box is a surprise. You learn what it is once you have it. Picking up one you already carry adds its ammo or charges to the stack. **Built 13 December (rules 68), waiting for you to play it:** every crate looks and reads as a gold mystery crate, and a second of the same gadget stacks up to three loads.
- [ ] **W4 · Readable damage** — it was hard to tell whether the electric weapon, probably the Zap Cannon, did much. Its damage follows the charge: a quick tap barely hurts and a full charge takes all 100 health. Show the charge and every hit’s strength clearly. **Built 14 December, waiting for you to play it:** a number rises over each rider you hit, adding up over a repeating weapon and ending in DOWN, and the marker at the sight grows with the damage. It can be turned off under Comfort. Couch guests see their own.
- [ ] **W5 · Peck on right-click** — with no gadget, right-click (and its pad button) pecks: close range, low damage, set by playing (25 today). With a gadget, right-click uses the gadget. Add a drop control so a rider can throw a gadget away to get the peck back. **Built 13 December (rules 68), waiting for you to play it:** right click pecks for 15 when you hold no gadget, the Peck key throws a gadget away, and the trigger no longer pecks by itself. **14 December:** bots now follow the same peck rule. A bot holding a gadget can still peck and joust, which you cannot.
- [ ] **W6 · Charged joust** — with no gadget, hold right-click to joust. The head takes about 1 second to lower into position and a further second to reach full power. A hit at full power, 2 seconds in, kills outright. A hit between 1 and 2 seconds does only peck damage. While holding, the bird gets 20–30% more speed, steering turns very slowly and the view stops following the mouse or stick. Mark the state with a tunnel blur and something like fire at the feet. Releasing ends it. Reduced motion and reduced flashes need a calmer version. Judge the timings, speed boost and steering by play, and check that rivals can see it coming and get out of the way. **Built 13 December (rules 68), waiting for you to play it:** head down after 1 second, full power after 2, top speed 30 in place of 24, turning about a third of the old lowered beak, the view held still, a tunnel round the screen and fire at the feet. Bots now wind up sooner; their jousts need judging in play.

- [ ] **W7 · Flaming joust kill** — a full-power joust kill at top speed gets its own spectacle. The victim is launched straight up, on fire. The victim's ostrich, tail feathers alight, runs a circle around the spot below until the rider drops into the middle of it. The bird steers round walls, cover, drops and other riders, shrinking or bending the circle where space is tight. A roof or overhang stops the rider's climb. Everyone sees it, including replays and the fallen camera. It is for show: it gives no extra damage, the burning pair block nobody, and it must not delay the respawn. Today that wait is 2 seconds, so fit the flight inside it or let it play out after the rider is back. Reduced motion and reduced flashes get a calmer version. **Built 13 December (rules 68), waiting for you to play it:** a full-power joust kill throws the victim straight up in flames while the bird runs a circle with its tail alight; walls and cover shrink the circle, and the flight fits inside the respawn wait.

- [ ] **W8 · Arcing Zap Cannon** — a playtest request from 13 December that reworks the Zap around speed, like the laser.
  - **Speed sets how constant it is.** Slowly, it crackles in short pulses. Pulses lengthen as you speed up, and flat out it is one unbroken arc. Speed also widens its reach. It does not hit harder: damage per moment of contact stays the same.
  - **It finds its own target.** Where you aim comes first, provided that rival is inside the reach. Otherwise it takes the nearest, and between rivals at about the same distance, the one in front. It holds a target long enough not to flicker between two.
  - **It looks alive.** The arc leaps up and comes down on the victim. While it has them they lift half out of the saddle, arms flailing, with sparks coming off rider and bird, and their health visibly drains.
  - **The kill is the payoff.** Lightning bursts off the victim, they are flung clear and their bird is left frazzled. Have fun with it.
  - **To settle while building:** ammunition becomes seconds of charge in place of 4 shots; walls block the arc, though it may clear low cover; teammates are never targets. Judge reach and drain rate by play, so a fast Zap rider is not unanswerable. Reduced flashes and reduced motion need calmer effects, and rivals need a clear warning that they are being tracked.
  - **Built 13 December (rules 68), waiting for you to play it:** hold the trigger and the arc pulses, then holds steady at a gallop, reaching 10 m standing and 26 m flat out. It bites for 4 every tenth of a second, with 4 seconds of contact per crate. It takes whoever you aim at, else the nearest, and hops low cover. The victim lifts off the saddle in sparks. Bots use it. Still to judge in play: reach, drain rate and whether being tracked is plain enough; no separate warning was added beyond the arc and sparks.

W8 covers the Zap part of W4 and builds on F3 for the kill.

Suggested order: W1, W3, W2, then W5 and W6 together. W6 replaces the current lowered-beak joust.
W7 builds on W6 and F3.

**Rules 68 balance, 13 December: both probes pass after tuning the bots.** At first, joust kills were 4–5% (wanted 8–20%) and Laser Eyes took 61–66% of scoring hits (wanted under 60%). Bots now start a charged joust for more of the approach, look further ahead and see it through; Rookies try it three spells in five. Speed probe: joust kills 9% Club and 16% Pro, laser 55% and 57%. No weapon, steering or damage number changed. The step probe passes with twelve seeds (largest rise 0.42 deaths a minute). On three seeds one step or another failed both with and without the tuning, so CI now runs the twelve-seed version with the same limits.

**Bot sling and peck, 14 December: both probes pass, two of them narrowly.** Joust kills are 8% Club, 12% Pro and 13% Rookie (wanted 8–20% for Club and Pro); laser share is 52% Club and 57% Pro. With twelve seeds the largest step rise is 0.47 deaths a minute against a limit of 0.5.

## Published 0.9.62 · rules 66

Read the [release notes](docs/release-0.9.62.md), [controls and validation record](docs/controls-r66.md) and [Windows upgrade instructions](docs/windows-upgrade.md). The [original implementation register](docs/implementation-r61.md) maps the 13 review findings to code and tests.

- **Handling.** The [Arena FPS trial](docs/arena-controls-r62.md) was the preferred ride. It is now the only steering scheme for Breakaway and gallop courses. Existing profiles keep personal bindings. Mouse and pad adjustments live in Game options and each guest has a separate pad sheet.
- **Arena and pickups.** [The Coop XL](docs/coop-xl-r65.md) gave the playtester more room. Keep both sizes. The [first inventory trial](docs/inventory-r63.md) led to [airdrop weapons and automatic gadget replacement](docs/inventory-r64.md). Next, measure how long players need to recognise a gadget and act on it at a gallop.
- **Bot difficulty.** The playtester found the bots too strong on XL. New riders face three Rookies. All seven difficulty steps passed the original checks and the twelve-seed cross-check. Watch the second Club bot joining and laser use in the smaller Coop during human testing.
- **Delivery.** Windows users should avoid uninstallers from 0.9.61 and earlier. Setup can upgrade an official 0.9.61 installation in place. Registered older installations need the portable ZIP in a separate folder.

This plan proposes a premium desktop release on Linux and Windows. Apple Silicon remains a source-build smoke target. The thresholds below are proposed acceptance criteria unless identified as existing checks. Owners are roles. Calendar dates depend on staffing and hardware. Each checkbox requires evidence on the candidate build.

**Independent review, 14 December.** It found that right click peck, the charged joust and throwing a gadget away had never run for a human rider: the only call sat in the bots’ loop. Scrolling to the slingshot also lost that tick’s input. Both are fixed, with a test through the path a player’s input takes. Also fixed: a gadget spent the moment a charging rider crossed its crate, a LAN guest hearing pecks and Zap the host did not make, a jousted player not seeing their own flames, another rider’s loose bird joining the flaming circle, the crate prompt naming what is inside, the slim replay strip running off 4:3 windows, and leans flattening in LAN split screen. **Still open:** a typed name can match a bot’s or another player’s, with nothing to tell them apart.

**New arenas, 14 December (released in 0.9.63).** The aim is eight distinct layouts built for speed. Four of five are in. First **Clover Downs** (four banked loops round an open crossing, 248 m square) and **Mirage Serpent** (three straights joined by banked bends on a salt flat). On these arenas only, riding along a banking raises top speed towards 32 m/s and downhill runs keep their speed; a rider alone now spends 39% of a Clover lap at 30 m/s or more (none before), and 79% in a wake. The old arenas simulate exactly as before (pinned checksums). Each new arena is one generated data file plus a client file. Also new: the map shows every living rider, with a comfort setting to hide the distant ones; a peck does its designed 15 damage (it did up to 99); right click pecks in every mode. Checked: 301 core, 130 session and 743 app tests, lint, Windows cross-check, speed probe. Later the same day: **moving obstacles** (their place is a function of the tick alone, so nothing is stored or sent and prediction agrees with the host), **Quarry Run** (terraced pit, two rolling boulders, two swinging logs, a gate) and **Polder Mill** (dike circuit round a windmill whose sails sweep the causeways). An obstacle knocks a rider back and at speed unseats them, with no score for anyone. Checked on that tree: 310 core, 130 session and 743 app tests, both probes, lint, Windows cross-check. The ramp probe passes after its match-length limit was scoped: speed arenas end about a fifth sooner because scorers ride faster, so they are judged at 3.5 to 8 minutes and the older arenas keep 4 to 8. Since then large obstacles stop shots, obstacle hits get a feed line and the Serpent was rebuilt as one ribbon. Short four-seat rooms at 50 ms on each new arena stayed within 2.2 m. **Open:** Quarry bots ride slower than on the Coop XL (17.7 against 18.4 m/s) and its redline share clears its floor by a hair; bots rarely use the fast line; Cinder Cone is built but held back, because a rider alone averages only 14 m/s on it; the ramp probe has not been rerun since the Serpent changed; none of this has been played by a person, and the endurance and network runs predate it.

## Premium release readiness

These checks describe the target for a premium release. A published development build can still have open hardware and playtest checks.

- [ ] **Network prediction · R9** — pass all twelve sustained Standard rooms on one pinned candidate, with a maximum correction of **4.00 m** in every case. Require valid and settled authority snapshots, a maximum snapshot of **1,024 bytes**, and pooled p99 snapshot age **below 100 ms** on the 50 ms RTT profile. Verify the host recordings and test recovery on separate networks. The earlier [rules 66 matrix](docs/controls-r66.md#completed-0962-matrix) passed 10 of 12 rooms.
- [ ] **Arena FPS and couch play · R8** — verify strafe compensation, turn radius, shoulder comfort, breed differences and unplug recovery with two physical pads. Include an existing profile and a fresh one.
- [ ] **Windows packaging · R6** — run the [published-installer upgrade test](docs/windows-upgrade.md) in an isolated Windows account. The automated fixtures use inert replacements for the legacy executables.
- [x] **Progression · R1** — verify the 3,100 m test now yields zero frag XP instead of 77,500.
- [x] **Replays · R4** — repeat the card deletion fault test. After a card removal fails, a three-recording library trimmed to two must retain two.

The tables below preserve the acceptance plan. See the register for partial completions. The [extended validation report](docs/validation-0.9.61.md) describes the fault injections, the Windows source finding and the short network trials. Unchecked boxes still need evidence for at least one criterion.

## 1. Correctness and coverage

| Order | Lead | Work | Acceptance evidence |
| --- | --- | --- | --- |
| 1 | Gameplay engineering | [R1](docs/review-0.9.61.md#p0--r1--distance-enters-the-frag-economy) Keep the verified separation of score, score unit and reward credit. Finish the live settlement matrix. | A 3,100 m finish with no eliminations grants zero frag XP. Placement, challenges, career, replay and saved totals agree after restart. |
| 2 | Client engineering | R4 Keep the replay and card deletion fault tests with the candidate. | If only the card removal fails, count the deleted recording, keep the next eligible recording and retry the orphan card later. If the recording removal fails, keep that recording and card and continue through eligible recordings as needed to reach the cap. Protect starred recordings in both cases. |
| 3 | QA and build | R3 Re-run the existing Standard and Classic tool paths on the candidate. Record rules version, flags, seed, edition and adapter in output. | CI reports the selected rules and completes the checks for each profile. [Extended validation](.github/workflows/extended.yml) runs the full probes and network matrix on demand. |
| 4 | Design and AI | R2 Use the existing fixed-seed studies to direct Pro crate-route work and test changes with players. | Keep the aggregate speed-probe targets of below 60% laser share and 8–20% jousts for Club and Pro. Report per-arena results. Rules 67 still exceeds 60% laser share on the small Coop and Thornwatch at Pro. |
| 5 | Client engineering | R5 Retest the implemented streaming Gallery header check and migration on old and large exports. | An interrupted migration preserves the original file. Failed exports report once and the run still saves to the profile. |
| 6 | Client engineering | R7 Retest the implemented GIF finalization and buffered write checks. | A simulated full disk produces a visible failure and leaves no partial export. |
| 7 | Input engineering | R8 Exercise the existing stale-input clearing and guest seat recovery with physical pads. | Unplug during a held turn and a latched action. The next input tick is neutral and reconnect restores the correct guest. |

- [ ] Run the result matrix across Ride, Cup retry, Team Frag, Cake, Nobody Dies and Furthest Run. Finish real matches and compare Results, replay, career progress and disk state after restart. Include ties, link loss on supported modes, and repeat visits to Results. Check persistent write failure and later recovery separately from an immediate retry. Require zero duplicate awards and preserve old saves and recordings.
- [ ] Keep the three-crate boundary and the extracted settlement functions. Establish formatting and lint baselines in a separate change. Block new warnings in touched code and track remaining exceptions.
- [ ] Promote the balance job to a required release check once green. Attach before and after output to the candidate. No open progression or recording loss defects.
- [x] **R10 · UI** — automated checks cover the Field guide remount label and active Jump and Use bindings across input types and rulesets. Check the displayed label after rebinding on each desktop platform.
- [x] **R13 · HUD** — automated layout guards cover a 1 × 1 viewport and split layout bounds. Check native minimise and restore on both desktop platforms.

## 2. One polished Ride · The Coop XL

Start observation while milestone 1 is underway. Use XL for the reference playtest and include the smaller Coop in balance and network regression checks. Lock the reference experience after scoring and balance are stable.

### Art direction and scalable graphics

Review the [current engine captures](docs/visual-r67.md) alongside the [original illustrated review](docs/art-direction-0.9.61.md) before expanding the rendering budget.

- [ ] **Every preset** — review the existing Home and opening framing, gloves and reins in motion. Finish typography and signs and improve distant rider contrast against the stands. Preserve the cream, ink, orange and mint palette.
- [ ] **Optional Ultra** — polish the existing material highlights, contact shading, rider detail and atmosphere in The Coop and measure their cost. Verify the individual settings, lower presets, Custom, saved settings, accessibility overrides, separate split-screen choice and quick revert.
- [ ] **Visual acceptance** — compare identical scenes and motion on each preset. Measure GPU time and memory after lowering settings. Verify that the new passes stop, optional resources are released and every gameplay cue remains visible. Validate Ultra on a discrete GPU before recommending it.

### Play and presentation

- [ ] **Design and research** — recruit 12 first-time players, six per input family. Start with a normal clean-profile launch and include players who skip training. Observe whether they choose to rematch before suggesting it. Run the XL handling exercise separately. To observe the step 3 to 4 promotion, follow players through enough sessions or plan a staged-profile follow-up. In the larger [Rules 67 bot sample](docs/preview-r67.md#match-balance), stand-in deaths rose from 1.60 to 2.08 per minute. Record time to first deliberate hit, slow-fire attempts, cause-of-death recall and voluntary rematch. At least 5 of 6 in each group should explain the speed requirement and land a hit within two minutes of gaining control. Retest failures with fresh players.
- [ ] **Controls and camera** — compare keyboard, mouse and pad through banked corners, wall recovery, remount, focus loss and guest drop-in. Capture input and presented frames together. Target p95 input-to-visible response under 100 ms locally at 60 Hz. No stuck toggles, lost rebinds or wrong-seat input.
- [ ] **UI and accessibility** — watch whether first-time riders understand the existing slow-fire cue and Field guide without coaching. Check rematch, death replay, mute, rebind and return to play with pad alone. Test Huge text, reduced motion, reduced flashes and captions at 720p and 1080p. No blocked actions, overlapping critical labels or colour-only instructions.
- [ ] **Art and animation** — verify the R11 visibility fixtures show every intended rider before judging distance readability. Approve a reference sequence of launch, bank, slipstream, charged egg, joust, fall and remount. Inspect at game speed and frame by frame. Fix visible foot sliding, saddle gaps, camera clipping and distracting detail changes. Compare club and council riders at near and far distances.
- [ ] **Audio** — record stereo and mono mixes of the sequence with crowd, calls and music active. Verify transitions, threat direction in stereo and impact timing. Test whether at least 10 of 12 players identify the speed transition and incoming danger with audio enabled, then in muted play with accessible visual cues. Captions cover nearby shots and egg blasts. Speed and joust warnings use the HUD. Decide whether to add caption coverage for those warnings. Test device loss and recovery.

**Exit evidence** — retain the build ID, anonymised observations with consent, reference clips, measured frame times and a list of outstanding defects. Design, art, audio and QA approve the same playable build.

## 3. Apply the quality standard across the game

The [rules 67 offscreen benchmark](docs/preview-r67.md#graphics-benchmark) can select one to four rider views, a quality preset, warm-up and arena. It reports p95 and p99 frame intervals and records each hitch over 100 ms. Use the same configurations in a separate displayed run to measure presentation and input response.

**[Intel Iris Xe baseline](docs/gpu-0.9.61.md)** — all 12 short offscreen classic configurations averaged at least 59.79 FPS on Medium. Repeat Thornwatch at 1080p with 16 riders first. It recorded the highest p99 interval at 18.07 ms. The release check remains open for sustained Speed Kills play, frame presentation and p95 measurement.

**[Split-screen Speed Kills baseline](docs/split-gpu-0.9.61.md)** — two, three and four rider views met the proposed frame-time budgets in short offscreen runs. The rules 61 build combines glow requests and isolates filter samples across seat boundaries. Camera order, reduced flashes and divider tests passed. Repeat the measurements with controllers, HUD and live presentation.

| Lead | Coverage | Pass condition |
| --- | --- | --- |
| Rendering and QA | Reserve a quiet GPU with other test workloads stopped. Name the minimum and recommended machines, drivers, displays, presets and presentation capture method. Run each arena for 10 minutes after warm-up, twice, with 8 and 16 riders. Include full HUD and effects. | Use raw presented-frame timestamps for percentiles and hitch counts. Proposed recommended 1080p60 target of p95 frame interval ≤17 ms and p99 ≤25 ms. Minimum 720p30 target of p95 ≤34 ms and p99 ≤50 ms. Record every hitch over 100 ms and resolve repeatable gameplay stalls. |
| Multiplayer | R9 Run the six ten-minute Standard profiles at 8 and 16 seats, one room at a time on a pinned executable. Include clean, 50 ms RTT, 100 ms RTT, loss, jitter and bandwidth cap. Exercise automatic redial and manual rejoin across LAN, room codes and Keeps. Include real cross-network rooms, host exit, relay loss and rematch. | Apply the readiness limits above. A local seat-takeover test passed 20 cuts. For each supported live path, separate recovered, timed out and failed attempts and report recovery times. Within the 45 s hold, verify the same seat, score and fresh acknowledged input. After expiry, any fresh admission gets a new seat and starts at zero. A host closure ends the room and intentional removal stays in force. Require no state divergence, duplicate seat or repeated reward. The latest pinned 16-seat cap still had p99 age of 232.6 ms. |
| Couch play | Run two, three and four views on both platforms. Unplug and reassign pads while joining, paused and reconnecting. | Each rider keeps their own inputs and readable critical HUD. Publish measured split-screen presets meeting at least the minimum frame target. |
| Design and content | Repeat the reference sequence in Red Gorge and Thornwatch. Test Cups, all courses, weekly rollover, old saves and the daily board offline. | Every scored mode explains its unit before play and after finishing. Progress survives upgrade and restart. No blocked course or unreachable reward. |
| Community and privacy | Walk through guest play, public listing, invites, passes, blocking, sign-out and diagnostics. Exercise offline daily play, leaderboard opt-in and withdrawal, and UTC rollover. | Private rooms stay unlisted and stale entries expire. A room block lasts for that room. Separately verify persistent pass revocation after restart. Shared diagnostics omit credentials and private invite details. |

- [ ] Keep replay fixtures for each supported rules generation and compare final outcomes across Linux and Windows. Require an explicit compatibility decision before changing simulation or recording format.
- [ ] Profile CPU, GPU, memory, audio and disk activity during repeated match transitions. Run a two-hour loop on each supported platform. No crash, lost save or sustained memory growth after warm-up.
- [ ] Decide supported languages before translation. Test long strings, glyph coverage and gamepad navigation against every supported language and text size.

## 4. Release candidate and support

Decide the distributed editions, supported machines, online scope, replay generations and languages before candidate qualification. Confirm whether the per-arena Pro laser share should become a release criterion. The current aggregate speed checks and the per-arena measurements cover different questions.

- [ ] **Release engineering** — assign a release version and record the rules and replay compatibility. Build both rider editions from pinned inputs into separate staging directories. Verify asset rights and credits, test final signed Windows packages and publish their checksums. Exercise clean installation, upgrade, uninstall, rollback and deep links. Keep known-good packages and profile backups available for rollback. The APT channel carries the latest version.
- [ ] **QA** — agree on session start and end, failed launches, crashes, hangs, unknown exits and the cohorts across the target matrix before collecting 200 consented beta sessions. Require at least 199 crash-free sessions, zero known data loss, progression blockers or repeatable crashes. Report counts by platform and candidate, and retest every fix. Long-term reliability needs a larger sample.
- [ ] **Production** — publish hardware requirements, accessible controls, online expectations, known issues and a recovery guide. Assign a release owner and rehearse restoring the prior build with compatible data.
- [ ] **Support** — review crashes, failed joins, save warnings and first-match feedback after 24 hours and seven days. Pause distribution on confirmed data loss or a repeatable launch failure. Reproduce, patch and repeat the affected gates.

Defer additional modes, larger rooms and new platforms until these checks pass. Revisit scope using observed player demand and measured headroom.
