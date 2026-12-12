**Windows upgrade warning** — Never run a Pecking Order 0.9.61 or earlier uninstaller, including through Windows Settings. It can delete unrelated files in the installation folder. Close the game, back up personal files in that folder and run 0.9.62 setup over the official 0.9.61 installation under the same account. For a registered installation of 0.9.60 or earlier, use the portable ZIP in a separate folder. [Read the full Windows upgrade instructions](https://github.com/decented/pecking-order/blob/v0.9.62/docs/windows-upgrade.md).

## What to try first

- **Ride in The Coop XL.** The wider stadium has two routes onto the pit roofs and four more airdrop sites. The original Coop remains available. New riders start against three Rookies, with more time to recover after a throw.
- **Look left while running straight.** Move from W to W+D to D as you turn the camera left through 90°. On a controller, roll the left stick to the right as you look left. Your bird and reins follow your run. Hard turns cost speed progressively.
- **Tune one control scheme.** Breakaway and gallop courses use Arena FPS on new and existing profiles. Open Settings → Game options → Gameplay for mouse tuning or Controller for stick sensitivity, vertical scale, response, deadzones and rumble. Split-screen guests can press Start on their own pad to tune it.
- **Ride through landed crates.** Standard matches put extra weapons in airdrops. The starter laser is weaker against riders. Scroll either way to cycle loaded weapons. One separate gadget slot replaces or refills on pickup. Right-click to use, Space to jump or remount. Existing custom bindings take priority.
- **Try Ultra in Graphics and audio.** Adjust individual effects under Fine detail or undo the preset. Split-screen glow and filtering stay inside each player's view.

## Fixes and compatibility

- Distance scores no longer count as knock-offs for rewards. Replay cleanup and recording exports handle failed writes more safely.
- Controller loss and local pause clear held input. Returning guests can reclaim their seats. Each guest sees their own inventory shortcuts and can adjust settings independently.
- Multiplayer prediction handles banked surfaces, glancing impacts and delayed input acknowledgements. Use **rules 66** on every host and client. On a constrained connection, a mass throw in a sixteen-player room can still move your predicted position by more than four metres.
- Windows downloads are unsigned. Linux requires amd64 and glibc 2.39 or newer. Compare the download with `SHA256SUMS-0.9.62.txt` before installing.

See the [controls and play guide](https://github.com/decented/pecking-order/blob/v0.9.62/README.md#arena-fps-controls) and [test results and remaining checks](https://github.com/decented/pecking-order/blob/v0.9.62/docs/controls-r66.md).
