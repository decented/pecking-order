# Pro crate routes · rules 67

Question: can a change to where crates land bring Pro Laser Eyes share under 60% on the small Coop and Thornwatch?

Share is Laser Eyes scoring hits over all scoring hits, eight Pro bots, free-for-all. "Wide" is `PROBE=routes-wide` with twelve seeds. "Speed" is `PROBE=speed` with three other seeds. Both use `cargo run --release -p peck-session --example design`.

| Variant | Coop wide | Coop speed | Thornwatch wide | Thornwatch speed |
| --- | --- | --- | --- | --- |
| Current | 61.5% | 60.6% | 63.4% | 62.4% |
| A: Thornwatch without the (25, 16) spot | unchanged | unchanged | 59.7% | 60.3% |
| B: pads only, no grid-start spots | 59.3% | 62.7% | 66.7% | 68.8% |

Joust share stayed within 8–20% across all arenas together. The aggregate Laser Eyes share is 58.3% at Pro and 54.9% at Club on the wide seeds now, and 57.4% and 54.6% with A.

Riders already collect 94–98% of crates, so moving where they land has little room to work. The speed seeds move by several points between variants that should barely differ (Club Thornwatch goes from 54.5% to 61.5% with A), so none of these differences is established. B is worse on Thornwatch on both seed sets, and its speed run misses the match-length target (8.5 minutes for Rookies, wanted 4–8).

**Recommendation:** make no change to the preview. `r67-thornwatch-site.patch` holds variant A for a playtest. It changes the rules, so applying it needs a new rules version to keep older recordings replaying.
