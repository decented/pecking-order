# Pecking Order

Choose a 136 × 218 m arena in **Arena skirmish** or **Host LAN match**. The Coop is a converted bird-racing stadium with a half-kilometre banked oval, two pit sheds and linked high viaducts. Red Gorge runs through a dry wash beneath sandstone arches. Thornwatch has acacia groves, drive-through hangars and elevated routes to a relay tower. Click a course or use Up and Down to preview it, then press Enter from the arena list or use the named launch button. A fast bird deals more laser damage, cools more quickly and charges the Zap Cannon sooner.

## Download and play

You don't need to build anything on Linux or Windows. Download the latest release from **[Releases](https://github.com/decented/pecking-order/releases/latest)**:

| System | Download | How to install |
|---|---|---|
| Linux (Debian, Ubuntu, Mint; 64-bit) | `pecking-order_0.9.43_amd64.deb` | Open it in your software installer, or run `sudo apt install ./pecking-order_0.9.43_amd64.deb`. Then open **Pecking Order** from Games in the menu. |
| Windows 10 and 11 (64-bit) | `Pecking-Order-0.9.43-Windows-x64-Setup.exe` | Run it. It installs for your account without administrator rights, adds **Pecking Order** to the Start menu and can add a desktop shortcut. Uninstall it from Settings → Apps. |
| Windows, no install | `Pecking-Order-0.9.43-Windows-x64.zip` | Unzip it and run the `.exe`. |

On Debian, Ubuntu or Linux Mint you can add the Pecking Order apt repository instead, so new versions arrive with your normal software updates. Run this once; it also upgrades a copy installed from a downloaded `.deb`:

```sh
curl -fsSL https://decented.github.io/pecking-order/apt/pecking-order.gpg | sudo tee /usr/share/keyrings/pecking-order.gpg > /dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/pecking-order.gpg] https://decented.github.io/pecking-order/apt stable main" | sudo tee /etc/apt/sources.list.d/pecking-order.list
sudo apt update && sudo apt install pecking-order
```

Windows may warn about an unrecognised app because the game isn't code-signed: choose **More info** → **Run anyway**. Windows saves settings and recordings under `%LOCALAPPDATA%\pecking-order`.

On Apple Silicon Macs, build from source using the steps below. The macOS build has been smoke-tested on macOS 14.6.1.

## Build from source

Clone with the characters submodule and run the game with Rust 1.95 or newer:

```
git clone --recurse-submodules https://github.com/decented/pecking-order.git
cd pecking-order
cargo run --locked --release -p pecking-order
```

In an existing checkout, run `git submodule update --init` first. `tools/package.sh` builds the `.deb` and `tools/package-windows.sh` the Windows downloads.

On Apple Silicon, install the Xcode command-line tools and ImageMagick, then run `tools/package-macos.sh` to create a ZIP with a Finder-launchable app in `dist/`. The default `-local.zip` is for local testing. For a release ZIP, set `PECK_MAC_SIGN_IDENTITY` to the project's Developer ID Application identity and `PECK_MAC_NOTARY_PROFILE` to its saved `notarytool` keychain profile. The script signs the app, waits for notarisation and staples the ticket before writing the release ZIP.

## Menus and cameras

The opening, main menu, pause menu and Settings have a fullscreen button. Press **F11** or **Alt+Enter** at any time. The game remembers your choice. Esc pauses solo play. In LAN matches it opens a menu while the match clock and riders continue. During a ride press **F5**, or use **Camera** in the pause menu, to cycle through the saddle, close chase and wide chase. The first launch plays a short trackside opening. Skip it with Space or Esc. Returning players go directly to the menu and can replay the opening from Settings. In the menus, the arrow keys move between buttons and Enter chooses one. The first Down starts from the highlighted button.

## Play

**Salt Flats Cup** is a single-player series against local bots. Three 90-second heats take you through The Coop, Red Gorge and Thornwatch with five rookie bots, five club bots and seven club bots. Frags carry across heats and earn bronze at 3, silver at 8 and gold at 15. Bronze unlocks the **Red Rock Classic**: three 105-second heats against club and pro fields, with medals at 4, 10 and 18. Bronze there unlocks the **Thornwatch Crown**: three 120-second heats against 9–11 pro bots, with medals at 5, 12 and 22. Each medal tier you earn in a Cup unlocks a named colourway under **Rewards** in the Rider garage. If you fall behind the bronze pace, the results card offers **Retry heat**. It replays the last heat from your earlier total. The game saves each completed heat and your best result in every Cup. Leave mid-heat to retry it next time. The **Field guide**, available from the main menu and Cup programme, shows your current bindings for riding, firing, pecking, swapping weapons and remounting. It leads into the movement course and a firing range with three stationary targets and three weapons to try. The range reports your attack count and saves your fastest clear. Cup heats and solo skirmishes start with a three-second grid countdown. At green every rider has a two-second opening shield, which ends early if they fire. Riders start heading around the arena rather than at its centre, and in Team Frag each team starts on its own half. You can look around while the arena and match clock wait for green. The speed gauge shows how motion affects the equipped weapon, including laser damage, projectile launch speed and Zap charge time.

Living riders bump and slide past each other. With Laser Eyes selected, primary fire pecks a rival directly ahead within beak reach. Two inward-facing marks show the contact point. The bird turns its neck into the peck and draws back after the hit. The marks turn mint when the peck is ready, even while Laser Eyes are cooling. Pressing **Peck** (Q by default) follows the same close target, including when you carry a launcher. When you take a hit, a red arc around the reticle points to where it came from, one arc per attacker, with a brief red edge flash (left out under Reduced combat flashes). On elimination the camera follows your fallen jockey until you respawn. The arena chooses a new start using cover from opponents and the distance your ostrich has to run back.

In The Coop, a **TURN IN** cue appears about two seconds before your line would carry you over the oval's outer lip. It points back toward the racing line. The outer service lane has eight marked spring decks. Follow **TRACK RETURN** and ride or walk onto the chevrons to launch back over the bank. Pressing jump on a spring also launches you, even at a gallop.

**Basic training** is offered before your first Cup heat or skirmish, and is always available from the main menu and the Field guide. In about four minutes against one rookie bot, you land a laser hit at speed, peck, pick up and fire a weapon, remount after an unseat and score a frag. Every completed match earns rider XP for frags, medals and placing. Rider levels unlock titles in the garage's **Progress** tab, and three weekly challenges add bonus XP.

**Movement course** teaches seven techniques and saves your personal best. Follow the gate markers and cross each lit gate while performing its technique. The finish shows which sectors gained or lost time against your previous best lap. After you save a new personal best, mint chevrons trace its pace on the next lap. Hide the marker in the Gameplay options. Use the pause menu to retry the course or restart the firing range. In a solo skirmish the pause menu also has **Restart match**, which starts a new grid on the same arena with the same rules. Restarting, or leaving a skirmish, heat or LAN match from the pause menu, takes a second press within three seconds. For a LAN host, the second prompt says that leaving ends the match for the guests. The garage keeps completed races, wins, frags and your best course time. At the egg gate the course supplies a launcher. Aim down and fire to blast off. **Arena skirmish** supports one player against 1–15 bots. Start with seven for an eight-rider free-for-all. The first to 25 frags wins; smaller fields play to fewer: 7 for a duel, 10 for three riders, 13 for four, then about 3 more per rider. After ten minutes, the highest score wins. Choose **King of the Cake** to race for the cake instead of frags: the carrier scores a point every second, rides slower and can only use the laser or peck, and drops the cake when unseated. A loose cake returns to its next spawn after five seconds. The target is 45 points for up to four riders and drops by 5 for every two more, to 25 for twelve or more. Choose **Team Frag** in the skirmish setup to split the field into Mint and Copper. Teammates can't hurt each other. The first team to the target wins; the target grows with the number of riders, so eight riders play to 24. A kill feed under the minimap names every frag, and the frag banner names your victim. When you're unseated, a marker shows your killer's position, health and distance, and the camera turns to them before you respawn. Standings show frags and deaths, and the final standings add your best streak, unseats and nemesis. Medals such as First Blood, Double Frag, Revenge, Speed Demon and Long Shot appear in the feed and on the results screen. Open **Rider garage** to browse or search all 31 council members. Under **My ostrich**, select a breed and mix plumage and tack colours with the picker or a six-digit hex code. **Race kit** has separate headwear, eyewear and neckwear slots. Fit accessories in the bird close-up. **Saved looks** keeps three complete rider and bird outfits. Drag the mount to turn it, cycle **Pose** to see it jog or sprint, then choose **Save and return**. The same appearance travels into practice, skirmishes, LAN matches and replays. All cosmetics share the same gameplay hitbox.

Hold forward to build toward a 24 m/s gallop. Chain air strafes, surfs and blasts for more speed, up to 42 m/s. The arena ink follows cover edges and ramp lips. Adjust **Ink outlines** in Settings.

| Action | Default control |
| --- | --- |
| Run, strafe and aim | W, A, S, D and mouse |
| Shoot or charge the equipped weapon | Left mouse |
| Hop or auto-hop | Tap or hold Space |
| Flap once in the air | Release and press Space again |
| Belly slide | Left Ctrl or C |
| Peck | Q |
| Select starter, first pickup or second pickup | 1, 2 or 3 |
| Cycle weapons | X |
| Jump onto your ostrich | Press Space beside it, or use F |
| Swap a pickup | Hold F on approach |
| Retry course / assisted training blast | R / E |
| See standings or diagnostics | Hold Tab / press F3 |
| Cycle saddle, close chase and wide chase during a ride | F5 |
| Pause, return or leave playback | Esc |

Hold **Standings** (Tab by default) to see the minimap key. Filled pickup symbols are ready and hollow symbols are refilling. Two open pads carry Egg Launchers. Two sheltered pits carry Seed Shotguns. The Zap Cannon spawns on the high east rim, rock span or relay platform, depending on the arena. Seed pouches restore 25 health. Running out of mounted health throws you clear of your ostrich. A high-speed peck or any direct egg hit also unseats you. On foot you have one hit left and can use your slingshot or a carried weapon. Your ostrich survives. Shooting it sends it running for a short distance. Jump beside it to regain the saddle and full health. When the jockey dies, you respawn in the saddle at full health with a two-second shield. The shield ends as soon as you fire or peck, and shots pass straight through a shielded rider.

The Settings menu saves camera angle, sensitivity, bot count and sound. Open **Graphics and audio** for the recommended GPU preset, the frame cap, arena brightness, fixed or dynamic 3D scale, shadows, texture and scenery detail, and edge smoothing. The Audio tab has a master volume and separate controls for music, effects, ambience and race calls. Use **Reconnect audio output** after changing your default sound device. The Gameplay tab holds camera options, bot difficulty and controller stick calibration. **Controls** lets you assign a key or mouse button to movement, fire, equipment, the standings and practice actions. A gamepad can steer, aim and operate the rider’s equipment. Ease the left stick for tighter low-speed movement. Use the D-pad, confirm and back buttons in menus. The Controls screen lets you reassign riding buttons and adjust stick aim sensitivity. Holding the look stick at full tilt speeds up the turn. The pad rumbles when you take a hit, get thrown off or go down, and more lightly when you fire, land a hit or score. Set its strength, or turn it off, with the **Rumble** slider beside the stick calibration. **Aim assist** (on by default, gamepad only) slows the stick over a visible rival and helps follow one as it crosses. The HUD follows whichever controls you last used. **Accessibility** offers three aiming reticles with a live preview, reduced camera motion, reduced combat flashes, directional combat captions and a larger match HUD. Ultra low reduces 3D resolution and effects further. Choose a 720p or 1080p window, invert vertical aim or adjust the camera shake. The HUD renders at the window resolution.

Select a binding to remap it. Use **Clear binding** to unbind that action, or press Delete while its row has focus. **Cancel** or Esc exits a remap. The current source build exposes menu controls, Field Guide instructions, garage slots, LAN lobby status and results to desktop screen readers.

### Experimental: Nobody dies

The skirmish and LAN host setup pages have a **Nobody dies** switch. It is off by default, it is still being tuned, and the rules may change between builds. With it on:

- Nobody is killed. Emptying a rider's grip throws them off their bird, and that knock-off is the point. Everyone plays to 11/4 of the usual frag target, so eight riders play to 68.
- The faster you were riding, the further you are thrown and the longer the run back. A trot drops you a few metres from your bird; a gallop throws you across the track.
- While you are on foot you can't be hit and you can't attack. Run back and jump on. Remounting restores full grip and gives a two-second shield.
- After seven seconds on foot your bird sprints back to you, and it reaches you within another second and a half whatever is in the way.
- **Honk** with the Retry course key (R). In the saddle it scares every rival's loose bird within 16 metres into bolting away. On foot it is a whistle, and your bird trots toward you. Shots, eggs and a close gallop past a loose bird scare it too. Each scare of the same bird is shorter than the last, and none of it scores.
- On foot, press slide once to **dive** at your bird.
- The **Any saddle** switch, beside Nobody dies, lets a rider on foot jump on any loose bird. You ride it in its owner's colours, and the owner gets the bird you left behind, so nobody is left without one.
- Click **Nobody dies** again to switch it to **Furthest run** (free-for-all only). The score becomes the metres you ride in the saddle at a trot or faster. Your **run** is the metres since you last mounted, and every rider's run shows over their head. Knocking a rider off adds half their run to your score, or all of it if they wear the **crown**. The victim keeps what they scored. The leader wears the crown, which everyone can see through walls, and the pecking order ladder sits under the kill feed. Eight riders play to 3,100 metres, three or four to 2,400 and a duel to 3,000. The **final furlong** starts when the leader is seven-eighths of the way there or a minute is left on the clock. From then on, everything counts double. The results card shows your longest run, your longest flight and your time in the saddle. A third click turns the experimental rules off.
- Under Nobody dies, a faster rider hits harder with every weapon, and the effect grows evenly across the whole speed range: about four-fifths strength at a walk and two-fifths extra flat out. Laser Eyes already grew with speed and are unchanged.
- **The joust.** Hold Peck (Q) for a quarter of a second to lower your bird's beak. While it is down you can't shoot or peck, your bird swings its line more slowly (the view still turns freely), its neck reaches out like a lance, and everyone can see it. Ride at a mounted rival at a trot or faster, and a pass that brings them within the beak's reach in front of you throws them. It works from the side and from behind, so a lowered beak is no shield. If both beaks are down head-on, the faster rider wins; within 1.5 m/s of each other, both are thrown. The beak comes up after a pass, and a tap of Peck still pecks. A joust scores like any knock-off, pays the victim's whole run under Furthest run, and has its own sound, roar and gold JOUST tag in the feed. Bots joust when they have the speed and a clear run.
- **Bunting**, the fourth switch on the skirmish and LAN host pages, turns on Nobody dies too. Any pad hands a mounted rider a Bunting Kit. Press Use (F) in the saddle, and a line of bunting goes up between two striped posts 9 m ahead, 10 m wide, with the rope at a mounted rider's chest. A rider who meets the rope is swept off the bird, and whoever set the line scores the knock-off. It catches its own setter too. A belly slide goes under, the top of a hop or a flap goes over, and you can ride round the posts. The fairness rules: anyone within 30 m when a line goes up can't be caught by it; every line within 45 m is marked on screen with its distance, and you hear it go up and flutter as you close on it; each rider has one line up at a time, gone after 30 seconds or one catch; a laser, a peck or an egg blast from anyone but its setter cuts it down; and no line goes up within 15 m of a rider on foot or shielded. Bots set lines across the run-in to a pad or for a rider chasing them, and slide under lines they see: Pros nearly always, Rookies rarely.
- **Breakaway**, on the same switch as Bunting (click it once for Breakaway, twice for Bunting), turns on Nobody dies too and makes speed pay:
  - **Steering.** The mouse only looks and aims. Forward runs, the side keys (or the stick) steer the bird and back brakes. A turn never costs speed, but it widens as you go faster: half a turn a second at a walk, a quarter at a gallop, less at the redline. Let go of forward and the bird coasts.
  - **Laser Eyes run on speed.** Below a trot (10 m/s) they blink: a few strong shots that heat fast. At a trot they pulse as usual. At a gallop (20 m/s) they hold a beam that never overheats. Running cools them, standing still barely does, and the ring round the sight names the tier.
  - **The EMP.** Three or more riders within 15 m of each other, all slower than 12 m/s, for three seconds, bring a siren and a flashing ring 18 m wide. Two seconds later it blows: everyone inside is flung outward with their bird, further the nearer the middle, and loses their weapons, their gadget, their speed and their laser charge. Nobody scores it. Ride out of the ring in time and you are spared.
  - **Airdrops.** The weapon pads are switched off. From eight seconds in, and every 25 seconds after, two crates parachute in at the points furthest from the riders, marked with a beacon and their distance on screen. Ride into one in the saddle to take its gadget, and press Use (F) to fire it:
    - **Lasso Worm** (3 throws): aim at a rider within 30 m and throw. Throw it riding at 16 m/s or more and they are plucked off, and the knock-off is yours; slower, it only drags them toward you, kills most of their speed and takes a little grip.
    - **Lightning Rod** (1): calls the EMP on yourself. The siren and its ring follow you, so ride into a crowd: it blows two seconds later, every rider it throws scores for you, and you keep your seat.
    - **Grappling Hook** (4): hold Use to hook onto the wall ahead within 36 m and swing round a corner at full speed.
    - **Hot Potato Egg** (1): plant it on a rider beside you. It hatches after five seconds and throws whoever holds it. Ride within about 4 m of a rival to pass it on, which starts the five seconds again.
  - Bots steer the same way, flee the siren, fetch crates and use every gadget.
- Practice, the movement course and the Cups always use the classic rules.

### Speed you can see

In every mode, a bird's speed shows in its eyes. They glow amber at a **trot** (10 m/s), bright gold at a **gallop** (20 m/s, a long straight holding forward) and flickering white at the **redline** (30 m/s, which takes hops, surfs and air strafes). A redline rider's Laser Eyes burn white, and their bird gives a rising whine that you hear from your own bird or from a rival within 35 metres. The speed gauge names your band in the same colour. Far away, the glow keeps a least size, so the three bands still read apart at 40 metres.

## Host, join and replay

A graphical LAN host supports 16 seats. The host selects **Host LAN match**, picks Free-for-all or Team Frag and can fill up to 14 seats with Rookie, Club or Pro bots; other players use **Join LAN match**. Choose a discovered room by its displayed arena, room code and available seats. For a direct join, the host chooses **Copy room invite** from the lobby or the pause menu. Paste it in the **Room invite** field and choose **Join with invite**. Check who has arrived in the lobby roster. The lobby names each rider's garage character and shows the room's mode and bots. Once a second rider or a bot is in the room, the host can choose **Start match**. Everyone on the grid enters the arena together after a three-second countdown. After the results, the host's **Back to the room** returns everyone to the same lobby for another match. Dedicated hosting uses `peck-host --arena coop`, `--arena red-gorge` or `--arena thornwatch`. Its experimental `--seats N` switch accepts up to 128 for load testing. Pass `--join ADDRESS:PORT TOKEN` to the graphical executable to join directly. Other launch switches are `--host`, `--practice` and `--skirmish`.

### Split-screen

Up to four people can share one screen in a LAN match, and each screen can join the same room as other machines. Two players on each of two laptops make a four-rider match. Host or join a LAN match as usual. In the lobby, press **Y** on a controller to add a player to this screen. Player 1 can keep the keyboard and mouse while the controller becomes player 2's. To play on one computer only, host a LAN match and add the players there. Two players split the window top and bottom, and three or four take quarters. Each extra player has their own view, HUD and rumble, with controller aim, aim assist and the stick and button settings from **Controls**. Press **B** on a guest's controller in the lobby to remove that player. Bots fill seats as usual, so leave at least one open seat per person. Player 1's pause menu does not stop the others. Sound follows player 1.

Press **Ctrl+C** in the current source build’s dedicated host to save the recording and close the room.

Open **Replays** to choose a locally recorded race. The newest recordings appear first, with their arena, mode, duration and any incomplete-file notice. Filter by mode or arena and use **Refresh list** after adding recordings. Enter the path to a shared `.peck` file and choose **Open file**, or launch `pecking-order --replay RECORDING.peck`. On Windows and X11, you can also drop the file onto **Replays**. Press Space to pause or resume, Left Arrow to rewind five seconds and Right Arrow to follow the next rider. Drag the replay timeline to preview a moment. Release to continue from that point. A paused replay stays paused. The frame buttons, comma and period pause playback and move one simulation tick backward or forward. Click a timeline marker or use **Previous fight**, **Next fight**, or the bracket keys to jump to a verified frag or knockout for the followed rider and pause on that frame. Page Up and Page Down move five seconds, and Home and End go to the beginning and finish. The replay controls switch between full and half speed and between the saddle and chase cameras. Press **P** or choose **Photo mode** to pause and free the camera: the arrow keys orbit the followed rider, plus and minus zoom, Enter saves the view without the HUD as a PNG in the `photos` folder beside `records`, and Esc leaves. Press **C** or choose **Save clip** to save the 4.5 seconds around the paused frame as a looping 480-pixel GIF in the `clips` folder; the viewer comes back to the frame afterwards. The finish stays on screen with a **Watch again** control. Dedicated and local hosts keep verifiable tick records in `$XDG_DATA_HOME/pecking-order/records`, normally under `~/.local/share`. Set `PECK_DATA_DIR` to choose another directory. Run `peck-host replay MATCH.peck` to verify every state hash. The packaged 0.8.0 host reads version 7 recordings. Release 0.9.35 uses version 27 for recordings and LAN sessions. Its viewer also plays recordings from versions 8 through 26. Release 0.9.36 uses version 34 and can replay versions 8 through 34. Release 0.9.37 uses version 35 and can replay versions 8 through 35. Release 0.9.38 uses version 40 and can replay versions 8 through 40. Release 0.9.39 uses version 43 and can replay versions 8 through 40 and 43. Release 0.9.40 also uses version 43, so its recordings and LAN sessions match 0.9.39. Release 0.9.41 uses version 51 and can replay versions 8 through 40 and 43 through 51; matches between machines need 0.9.41 on both. Release 0.9.42 keeps version 51, so it plays with 0.9.41; a machine needs 0.9.42 to add split-screen players. Release 0.9.43 uses version 52, for the Breakaway switch, and can replay versions 8 through 40 and 43 through 52; matches between machines need 0.9.43 on all of them. Version 44 and later recordings carry the experimental switches they were played with. Development builds between 0.9.38 and 0.9.39 wrote versions 41 and 42 under the version 40 header, so those recordings may stop verifying near their finish. Run matching builds on every machine. Replay version 6 recordings with the 0.6 or 0.7 package. Earlier recordings replay with the host from their original package.

## Build and verify

The three Rust crates separate deterministic game rules, the Fray authority and transport, and the desktop client. The client uses wgpu and Stampede’s pinned character renderer. Mint build prerequisites include a C toolchain, pkg-config, ALSA development headers and `libudev-dev`. Debian packaging uses dpkg-deb, strip and desktop-file-validate.

| Command | Result |
| --- | --- |
| `cargo test --locked --workspace` | Movement, lag compensation, combat, replay, capacity and fixed-tick tests |
| `cargo run --locked --release -p peck-session --example tournament` | Complete 4- and 8-rider tournaments with kills, shots and pickups by weapon |
| `pecking-order --asset-check reports/flight/art` | GLB validation, turntables, animation contact sheets and crest |
| `pecking-order --benchmark 600` | Two ten-minute runs of the offscreen 720p world renderer with eight active bots and GPU timestamps. Select a venue with `--arena coop\|red-gorge\|thornwatch`. Use `--1080p` for larger output, `--scale 85` to render the world at 85% size, `--recommended` for the adapter’s default preset, `--high-shadows` for directional rider shadows, `--antialias` for edge smoothing, or `--bots 16` for a full field |
| `SOAK_REPORT_DIR=reports/flight/network tools/soak.sh` | Six shaped link profiles with 8 and 16 real Fray clients |
| `tools/package.sh release` | Local Linux amd64 desktop package and headless host/client tools |
| `tools/package-windows.sh` | Standalone Windows x64 executable using the Rust Windows GNU target, MinGW, CairoSVG and Pillow |

## Art and audio sources

The venue meshes, collision data, ostrich rigs, track equipment, crest and original audio ship in the game. Mounts share saddle and eye anchors and use a common gameplay hitbox. Barlow Condensed is distributed under the [SIL Open Font License](assets/fonts/OFL.txt). Race calls use Flite speech synthesis.

The game features the 31 characters of the [600 Billion Bitcoin council](https://join.600.wtf/), used with the council's agreement. Their riders, portraits and roster live in the [600b-characters](https://github.com/decented/600b-characters) repository, which this one includes as the `characters` submodule. Each rider is built from the character's own 3D avatar. The build picks up the submodule automatically, and `PECK_RIDER_PACK=/path/to/pack` selects another pack. Without either, the game uses an original club jockey and numbered grid badges. Both editions share the same Rust gameplay and networking code. The Rider garage credits the council in builds that include its characters.

## License

The game's source code and original art and audio are released under the [MIT License](LICENSE). Barlow Condensed remains under the [SIL Open Font License](assets/fonts/OFL.txt). The 600B council characters in the `characters` submodule are not covered by this repository's license. They are under the [600B Character Licence](https://github.com/decented/600b-characters/blob/main/LICENSE), which requires credit and does not allow selling the characters on their own.
