# Pecking Order

Choose a 136 × 218 m arena in **Arena skirmish** or **Host LAN match**. The Coop is a converted bird-racing stadium with a half-kilometre banked oval, two pit sheds and linked high viaducts. Red Gorge runs through a dry wash beneath sandstone arches. Thornwatch has acacia groves, drive-through hangars and elevated routes to a relay tower. Preview each course before starting. A fast bird deals more laser damage, cools more quickly and charges the Zap Cannon sooner.

Install the amd64 Debian package with `sudo apt install ./dist/pecking-order_0.9.2_amd64.deb` on a compatible Linux system and open **Pecking Order** from Games. On 64-bit Windows, run the standalone `Pecking-Order-0.9.2-Windows-x64.exe`. It saves settings and recordings under `%LOCALAPPDATA%\pecking-order`. For a source build, run `cargo run --locked --release -p pecking-order`. The opening, main menu, pause menu and Settings have a fullscreen button. Press **F11** or **Alt+Enter** at any time. The game remembers your choice. During a ride press **F5**, or use **Camera** in the pause menu, to cycle through the saddle, close chase and wide chase. The first launch plays a short trackside opening. Skip it with Space or Esc. Returning players go directly to the menu and can replay the opening from Settings.

## Play

**Salt Flats Cup** is a single-player series against local bots. Three 90-second heats take you through The Coop, Red Gorge and Thornwatch with five rookie bots, five club bots and seven club bots. Frags carry across heats and earn bronze at 3, silver at 8 and gold at 15. The game saves each completed heat and your best completed Cup. Leave mid-heat to retry it next time. The Cup programme also opens the movement course and rider garage. The speed gauge shows how motion affects the equipped weapon, including laser damage, projectile launch speed and Zap charge time.

**Movement course** teaches seven techniques and tracks the fastest lap of the session. Cross each lit gate while performing its technique. The garage keeps completed races, wins, frags and your best course time. At the egg gate the course supplies a launcher. Aim down and fire to blast off. **Arena skirmish** supports one player against 1–15 bots. Start with seven for an eight-rider free-for-all. The first to 25 frags wins. After ten minutes, the highest score wins. Open **Rider garage** to browse or search all 31 council members. Under **My ostrich**, select a breed and mix plumage and tack colours with the picker or a six-digit hex code. **Race kit** has separate headwear, eyewear and neckwear slots. Fit accessories in the bird close-up. **Saved looks** keeps three complete rider and bird outfits. Drag the mount to turn it, cycle **Pose** to see it jog or sprint, then choose **Save and return**. The same appearance travels into practice, skirmishes, LAN matches and replays. All cosmetics share the same gameplay hitbox.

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
| Swap a pickup or mount a loose bird | Hold F nearby |
| Retry course / assisted training blast | R / E |
| See standings or network figures | Hold Tab / press F3 |
| Cycle saddle, close chase and wide chase during a ride | F5 |
| Pause, return or leave playback | Esc |

Two open pads carry Egg Launchers. Two sheltered pits carry Seed Shotguns. The Zap Cannon spawns on the high east rim, rock span or relay platform, depending on the arena. Seed pouches restore 25 health. A hard direct egg hit or Peck can throw a surviving jockey from the saddle. On foot, use the slingshot or a carried pickup, steal a bird, or survive until a fresh mount reaches you.

The Settings menu saves camera angle, sensitivity, bot count and sound. Open **Graphics and audio** for presets, independent frame cap, fixed or dynamic 3D scale, shadows, texture and scenery detail, effects, bot difficulty, music, ambience and race calls. **Controls** lets you rebind movement, equipment, the standings and practice actions. Ultra low reduces 3D resolution and effects further. Choose a 720p or 1080p window, invert vertical aim or adjust the camera shake. The HUD renders at the window resolution.

## Host, join and replay

A graphical LAN host supports 16 human seats. The host selects **Host LAN match** and other players use **Join LAN match**. Choose a discovered room by its displayed arena, room code and available seats. For a direct join, the host presses Esc and chooses **Copy room invite**. Paste it in the **Room invite** field and choose **Join with invite**. Dedicated hosting uses `peck-host --arena coop`, `--arena red-gorge` or `--arena thornwatch`. Joining players receive the host’s arena. Its experimental `--seats N` switch accepts up to 128 for load testing. Pass `--join ADDRESS:PORT TOKEN` to the graphical executable to join directly. Other launch switches are `--host`, `--practice` and `--skirmish`.

Use **Watch last race** to view a locally recorded race. Press Space to pause or resume, Left Arrow to rewind five seconds and Right Arrow to follow the next rider. The replay controls switch between full and half speed and between the saddle and chase cameras. The finish stays on screen with a **Watch again** control. Dedicated and local hosts keep verifiable tick records in `$XDG_DATA_HOME/pecking-order/records`, normally under `~/.local/share`. Set `PECK_DATA_DIR` to choose another directory. Run `peck-host replay MATCH.peck` to verify every state hash. The packaged 0.8.0 host reads version 7 recordings. Release 0.9.2 uses version 14 for recordings and LAN sessions. Its viewer also plays development recordings from versions 8 through 13. Run matching builds on every machine. Replay version 6 recordings with the 0.6 or 0.7 package. Earlier recordings replay with the host from their original package.

## Build and verify

The three Rust crates separate deterministic game rules, the Fray authority and transport, and the desktop client. The client uses wgpu and Stampede’s pinned character renderer. Mint build prerequisites include a C toolchain, pkg-config and ALSA development headers. Debian packaging uses dpkg-deb, strip and desktop-file-validate.

| Command | Result |
| --- | --- |
| `cargo test --locked --workspace` | Movement, lag compensation, combat, replay, capacity and fixed-tick tests |
| `cargo run --locked --release -p peck-session --example tournament` | Complete 4- and 8-rider tournaments with kills, shots and pickups by weapon |
| `pecking-order --asset-check reports/flight/art` | GLB validation, turntables, animation contact sheets and crest |
| `pecking-order --benchmark 600` | Two ten-minute runs of the offscreen 720p world renderer with eight active bots and GPU timestamps |
| `SOAK_REPORT_DIR=reports/flight/network tools/soak.sh` | Six shaped link profiles with 8 and 16 real Fray clients |
| `tools/package.sh release` | Local Linux amd64 desktop package and headless host/client tools |
| `tools/package-windows.sh` | Standalone Windows x64 executable using the Rust Windows GNU target, MinGW, CairoSVG and Pillow |

## Art and audio sources

The venue meshes, collision data, ostrich rigs, track equipment, crest and original audio ship in the game. Mounts share saddle and eye anchors and use a common gameplay hitbox. Barlow Condensed is distributed under the [SIL Open Font License](assets/fonts/OFL.txt). Race calls use Flite speech synthesis.

The packaged game features 31 members of the 600 Billion Bitcoin council, used with permission. The game credits accompany the release. A clean source build uses an original club jockey and numbered grid badges. The council roster, models and portraits are supplied separately for official builds. Both editions share the same Rust gameplay and networking code.
