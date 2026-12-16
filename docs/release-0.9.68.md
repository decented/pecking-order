Pecking Order 0.9.68 makes remounting smooth online. These are rules 73, so everyone in a room needs 0.9.68.

- **Remounts no longer jump.** Your game now foresees your own remount the way the host decides it: where your bird is, how fast it runs, when it is called back or set down. On a laggy or capped link, the worst remount correction in testing fell from over 8 m to about 1 m.
- **Catching a sprinting bird no longer launches you at full speed.** A jockey who catches their returning bird now leaves at up to 20 m/s, not its 42 m/s. Before, the same catch one moment later left you standing still, so a lucky tap was a free launch. Now the timing of the catch matters far less.
- **The version is on screen.** The main menu shows the version in its bottom-right corner, and Settings shows it under the heading. `pecking-order --version` still prints it too.

Testing: a network soak on a separate machine ran 47 rooms (8 and 16 riders on clean, 50 ms, 100 ms, lossy, jittery and capped links, and 16 riders capped on seven speed arenas) over two to three match seeds. 46 passed. The one failure is a known collision snag on the Coop's west banking (an invisible lip at the crest of the deck), which this build does not change. Its fix is built and will follow once its balance is settled.
