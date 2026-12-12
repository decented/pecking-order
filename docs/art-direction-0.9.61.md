# Pecking Order visual design and graphics quality

12 December 2026 · [Roadmap](../ROADMAP.md) · [Whole review](review-0.9.61.md) · [GPU results](gpu-0.9.61.md) · [Split-screen results](split-gpu-0.9.61.md)

**Make it look like an illustrated race poster brought to life.** The sharp bird crest, oversized italic title, cream paper, black ink and sun-baked track already belong together. The biggest gap is between the character of that graphic design and the staging of the 3D world. Spend the first art pass on the rider, the bird and what sits immediately behind them. Those changes should be visible even on Low.

The four images below are unedited captures from 0.9.61. The opening and Home came from the running game window. The riding shots came from the game's scripted camera capture in a local eight-rider skirmish. All used a temporary profile at 1280 × 720, 100% render scale, High detail settings and edge smoothing. These are visual references only. The earlier speed benchmarks used Medium. The [implementation register](implementation-r61.md) shows the new Home framing, foreground artwork and opt-in Ultra prototype. Hardware measurements still refer to the original build.

## 1. Give the first screen a subject

![Home with the paper menu on the left, riders in front of a ramp and the progress panel covering the rightmost rider](visuals/home.png)

**Keep** the large two-line wordmark, orange Ride row and compact track label. The menu reads in the right order. The hard diagonal of the crest and the slant of Barlow Condensed ExtraBold Italic suggest speed before the first input.

**Change the framing first.** The finish stripe leads into a broad patch of turf. One rider is almost entirely behind the weekly panel, and the ramp cuts across the group at head height. Make the selected rider and bird substantially larger in a three-quarter pose, with the head facing toward Ride. Stage the other riders farther back. Move the ramp out of the silhouette and use the start gantry or grandstand to frame the group.

Use the actual free space between the two panels to place the camera. At small widths collapse the secondary challenges behind the level summary, keeping them one action away. In the captured 660 × 440 Huge layout the next reward and a weekly objective already truncate. Show their full text on keyboard or pad focus. Keep the selected rider's face, crest and mount's eyes visible at every text size.

![Opening shot with the rider crossing the oval beside a tall rectangular obstacle](visuals/open.png)

The opening shows the wing shape and comic outlines more clearly. The tall object immediately in front of the mount competes with its face. Time the title beat to a clear stretch of rail, with open space ahead of the beak. Keep the skip action visible. For reduced motion, hold a composed shot with a quiet idle animation.

## 2. Improve what the player sees for most of the match

![Saddle view beneath the bridge showing the teal egg launcher, gloves, bird and Hen House lettering](visuals/bend.png)

The teal equipment against the rust track and the hand-painted Hen House lettering give The Coop personality. The foreground also exposes broad flat glove and sleeve facets, a very angular rein and large uninterrupted areas under the bridge.

1. **Hands and reins** — refine the thumb grip, cuff seam and wrist bend. Give the rein a continuous curve and visible attachment. Check both hands through steering, landing, looking sideways and swapping equipment. Keep the centre clear.
2. **Bird and rider** — preserve the long neck, expressive eye and fan of white feathers. Group the feathers into readable overlapping shapes. The Copper Kite, Cinder Runner and Salt Heron turntables share a similar silhouette. Differentiate them with crest shapes, saddle trim and feather markings that survive distance and colour loss. Keep the gameplay shape identical.
3. **Materials** — use broad highlights on painted enamel, a narrow edge on metal, matte glove fabric and softer feather highlights. Give the track a worn racing line, broken paint edges and dust at the margins. Focus wear where riders actually travel.
4. **Contact and depth** — ground feet, posts and rails with contact darkening. Add a restrained warm bounce from the track and cool shade under the stands. Keep quiet areas around the racing line so the moving riders stand out.

![Saddle view during a close encounter showing intersecting beams, the reticle and four corner HUD areas](visuals/action.png)

The corner HUD leaves room for a chase. In this frame the beams, name and reticle converge on one small silhouette. Keep the bright centre of the beam thin, push glow away from the sight and test a two-tone reticle against bright sand and dark structures. Use one brief speed requirement by the sight on a blocked shot. Avoid adding another permanent panel. Preserve reduced flashes and a non-colour indication of readiness.

## 3. Carry the same style through the whole game

| Surface | Visual decision | How to check it |
| --- | --- | --- |
| Menus and typography | Reserve the heavy italic face for titles, actions and key numbers. Use upright text for instructions and lists. Keep cream for setup and ink for live overlays. Use orange for the main action, mint for readiness or earned progress. Pair colour with a shape, icon or label. | Review Home, Courses, Graphics, Pause and Results as one sequence. Check that current selection and keyboard focus remain distinct. |
| Information density | The two-column HUD guide is difficult to scan. Group it around player questions such as why firing stopped and how to remount. On Results put placement, cause of death and Rematch ahead of XP breakdowns and friend requests. | Follow the flow with Huge text and a pad at 660 × 440, 720p and quarter-screen. Critical actions must remain reachable and labels readable. |
| The Coop | Build on the cream and teal signage, red oval and checkered stripe. The grandstand capture shows a dense grid of small coloured blocks behind the opponent. Group the crowd into sections with flags, spacing and quieter colours near sightlines. | Track a rider past the stands at a gallop on Low and Ultra. The eye should follow the rider first. |
| Red Gorge | Use larger strata shapes, cooler bridge shade, warm sunlit ledges and a recognisable rock arch. Break repeated vertical cliff seams with shaped edges and sparse debris. | Test a turn from shade into sunlight. Keep the next ramp visible throughout. |
| Thornwatch | Emphasise the windmill, acacias and elevated crossings. Cluster dry grass along the edges and separate distant hills with cooler haze. | Compare all three venues without HUD labels. Check long-range recognition with foliage turned down. |
| Courses | The Gallery has small distant targets against pale lanes. Give the next target a high-contrast border and a unique shape. Carry the same directional graphic through Gorge Run and The Narrows. | At 15, 30 and 50 m confirm the intended subject is visible before scoring readability. Keep the existing occluded shots as separate tests. |

## 4. Let players choose the cost

**Keep Ultra low, Low, Medium and High. Add Ultra as an opt-in preset.** Preserve saved custom settings and the existing recommended defaults until new hardware measurements support a change. The current settings already expose texture, scenery, shadows and lights, particles, edge smoothing, ink outlines and fixed or dynamic resolution.

The renderer already has baked sun shadows, nearby animated mount shadows, stylised lighting, distance haze and bloom. In `crates/peck-app/src/scene.rs`, Medium and High share the top ground-paint and crowd tier. In `course.wgsl` many surfaces share a diffuse light response. A new top tier should visibly improve the materials and lighting in the shots above.

| Proposed control | Lower-cost path | High / Ultra option |
| --- | --- | --- |
| Surface detail | Current painted surfaces with baked wear | Filtered normal and roughness detail on selected close surfaces, with stable highlights at speed |
| Character detail | Improved silhouettes, existing distance models | Refined gloves, stitching, layered wing shapes and smoother distance transitions |
| Contact shadows | Baked shade and simple ground contacts | Higher-quality moving contacts and optional ambient occlusion, with an Off setting |
| Scenery and crowd | Grouped background shapes and sparse decoration | More varied stand animation, foreground vegetation and distant landmarks |
| Atmosphere | Current distance fade | Per-arena depth haze and optional local dust with a strict particle budget |
| Bloom and impact effects | Off or restrained glow, essential cues retained | Adjustable bloom and richer impact trails. Reduced flashes always takes priority. |
| Image quality | Existing scale and edge smoothing | Native scale and an optional higher-quality anti-aliasing path after motion testing |

Changing any individual value should show **Custom**. Provide a comparison preview using the same camera and lighting, plus **Use recommended** and **Revert**. Keep accessibility and outline preferences independent. Returning to Medium must release optional resources and stop their render passes. Lowering particles or scenery must never remove a warning, shortcut marker, opponent or gameplay obstacle.

For split-screen, offer a separate saved preset and show which one is active. Retain the solo choice on return. Share static lighting across views and budget camera-dependent work per viewport. Resolve R12 before raising bloom quality. Test glow isolation at the edges of the quadrants.

## 5. Approval sequence

- [ ] **Art direction** — match these four camera beats in The Coop before and after the first art pass. Review at full resolution and in motion. Verify the rider silhouette, rein contact, foreground highlights, UI hierarchy and legibility on Low as well as High.
- [ ] **Graphics settings** — switch Ultra → Medium → Low → Custom during play, restart and verify persistence. Check memory recovery and unavailable features. Keep the HUD at output resolution.
- [ ] **Performance** — repeat the [single-view](gpu-0.9.61.md) and [split-screen](split-gpu-0.9.61.md) checks on the same hardware. Compare each new effect separately. Follow with sustained, presented Speed Kills matches on integrated and discrete GPUs. Use the [roadmap budgets](../ROADMAP.md) and publish actual render scale, p95, p99 and memory alongside the images.
- [ ] **Expansion** — approve Red Gorge and Thornwatch only after the same tests. Check rival visibility, route cues and reduced effects in each arena.

### R13 · P2 · Guard tiny viewports during HUD layout

The first isolated X11 run without a window manager produced a 1 × 1 game surface. During a scripted skirmish `ui::play_hud::riding_hud` panicked with inverted clamp bounds of 8.48 and −7.48. The window normally requests a 660 × 440 minimum. The subsequent 1280 × 720 run with a window manager completed. This is an edge case observed in the test environment.

Skip HUD layout when a surface is too small or constrain inset rectangles before clamping. Test a 1 × 1 surface, minimising and restoring, and a small split viewport. Verify that a restored scene draws without a crash.
