# Rules 63 inventory playtest

> **Playtest archive.** Rules 64 moved weapon pickups into airdrops and changed gadget controls. See [current controls](../README.md#arena-fps-controls) and the [rules 66 results](controls-r66.md).

In the first Arena FPS match the rider collected a Lasso Worm. Four scroll commands followed while only the starter was available. Three later crates came within reach while the gadget slot was occupied.

## What to try in Ride

1. Ride over an Egg, Seed or Zap pad. Each new pickup equips automatically. Collecting the same type again refills its ammo up to capacity.
2. Keep all three alongside the starter. Scroll in either direction or use X to cycle. Empty slots are skipped. Use 1 for the starter and 2, 3 or 4 for pickups in collection order. The starter changes to Slingshot on foot.
3. Ride into a landed parachute crate while mounted. Your gadget appears separately with its remaining uses. Scroll again to check that the gadget stays put.
4. With a gadget held, ride past a second crate. Tap F within reach to replace the gadget. The old one is discarded. Away from crates F activates the gadget. Holding F on approach does not swap it.
5. Check the prompts at gallop speed and again with a guest in split screen. The controller can cycle weapons and has an optional binding for the third pickup.

Use matching rules 63 peers online. This preview changes the availability of pickups and may change bot performance and match duration. The rules 62 network and Windows installation checks remain open.

## Verification

The release workspace suite passed 989 tests with 75 skipped. Tests cover collecting all three pickups on each arena, refilling, cycling both ways, direct keyboard selection alongside movement flags, crate landing and swaps, controller settings migration, snapshot size and historical replay hashes. The packaged Club host verified all 11,703 ticks of the original playtest match.

Two additional software-rendered capture tests covered the first minute of the HUD and four off-screen crate bearings. The controls and HUD layout checks passed at the tested solo and split-screen sizes. These checks do not measure hardware performance or how easy it is to time a swap during a fast pass.
