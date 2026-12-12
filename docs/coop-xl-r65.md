# The Coop XL playtest · rules 65

> **Playtest archive.** The rider preferred the extra space and found the bots too strong. Rules 66 keeps both arena sizes and gives newcomers a gentler start. See [current controls](../README.md#arena-fps-controls) and the [rules 66 results](controls-r66.md).

Start with **Arena skirmish → The Coop XL** or launch `pecking-order --ride-xl`. The Linux playtest's `./ride.sh` starts XL using a separate rules 65 profile. If the training prompt appears, choose Skip for a direct match. To compare, return to Arena skirmish and select **The Coop** with the same bot count, skill and rules. Ride remembers the selected arena. The playtest script explicitly selects XL each time it starts without arguments.

## What to try

- Start with seven bots. See whether you have time to spot a drop and choose your route before the next encounter.
- Look for the cream chevrons from midfield. Each ramp leads to a pit roof. Try crossing the roof at speed, then take the lane below it on the next pass.
- Follow the banking. Four additional crate sites sit on the outer straights. The nine-second interval between waves and the bird's speed are unchanged.
- Ride over a landed crate while mounted. Scroll to change weapons. Right-click uses the current gadget. A different gadget replaces it on pickup. Space jumps or remounts when beside your bird.

The original stadium measures 136 × 218 m. XL measures 170 × 273 m, giving 56.5% more ground within the perimeter. The extra length adds about 2.3 seconds to an end-to-end run at 24 m/s in a straight line. The wider turns and extra space also change the lines through the banks.

XL is available in local and hosted matches, including split-screen. Use rules 65 on all peers. The headless host accepts `--arena coop-xl`. The existing Cup schedule and training courses stay on their original layouts.

## Paired bot tests

The table shows the share of living rider samples with another rider less than 30 m away. Distance includes vertical separation and ignores cover. Each pair ran Standard to completion with the same seed and rider count. The three seeds were 19, 77 and 142. Samples were taken twice a second and pooled by arena and field size.

| Riders | The Coop | The Coop XL |
| ---: | ---: | ---: |
| 4 | 44.8% | 31.5% |
| 8 | 64.9% | 50.3% |
| 16 | 83.8% | 71.2% |

All 18 matches finished. On XL, riders spent 9–11% of samples outside the original perimeter and moved faster than 4 m/s in 98% of samples. These checks measure spacing and movement. Human play still needs to establish whether gadget use feels easier and whether smaller fields feel too quiet.

Run `cargo run --locked --release -p peck-core --example coop_spacing` to reproduce the sample counts.

## Build checks

- Both pit approaches passed a mounted ride from the grass to the roof. A first pass caught the north approach beneath a service walkway. It now runs beside the walkway.
- The four additional crate sites passed ground and overhead clearance checks.
- Software Vulkan rendered the stadium from above and from the saddle. The Linux Club package also ran a local two-player match with a simulated guest. The resulting 480-tick recording replayed successfully, along with previous rules 62 and 63 playtests.
- XL ran offscreen with eight bots, first with high shadows and antialiasing, then at 50% render scale. Hardware frame rate and two human players with controllers still need testing.
