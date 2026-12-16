use super::*;

/// The riding HUD: speed and score, weapons, health, compass and course
/// cues, feed, banners, scoreboard and the camera notice.
pub(super) fn play_hud(p: Panel<'_>, screen: Rect, scale: f32, m: Menu<'_>) -> Option<Choice> {
    let ctx = p.ui.ctx().clone();
    HudLoad::reset(&ctx);
    let choice = if hud_fits(screen, scale) {
        riding_hud(p, screen, scale, m)
    } else {
        None
    };
    HudLoad::settle(&ctx);
    choice
}

// The largest inset used for clamping markers is 16 scaled pixels per side.
// A minimised window may briefly have only one pixel to share across all seats.
fn hud_fits(screen: Rect, scale: f32) -> bool {
    scale > 0. && screen.width().min(screen.height()) >= 32. * scale
}

#[test]
fn hud_survives_minimise_and_restore_for_each_layout() {
    for seats in 1..=4 {
        for [_, _, w, h] in split_parts(seats) {
            for (size, fits) in [(vec2(1., 1.), false), (vec2(660., 440.), true)] {
                let screen = Rect::from_min_size(Pos2::ZERO, size * vec2(w, h));
                assert_eq!(hud_fits(screen, 1.06), fits);
            }
        }
    }
}

/// How high over the Rookie's feet its training marker points: above the
/// rider's head on the bird.
const ROOKIE_MARKER_HEIGHT: f32 = 3.;

pub(super) fn weapon_pad_label(weapon: Weapon, timer: u16) -> String {
    let name = weapon.label();
    if timer == 0 {
        format!("{name} PAD")
    } else {
        format!("{name} PAD  {}s", timer.div_ceil(60))
    }
}

fn riding_hud(p: Panel<'_>, screen: Rect, scale: f32, m: Menu<'_>) -> Option<Choice> {
    let panel = |p: &Panel, x, y, w, h| {
        let rect = p.rect(x, y, w, h);
        HudLoad::panel(p.ui.ctx(), rect);
        p.ui.painter()
            .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
        rect
    };
    let s = m.frame?;
    if let Some(link) = m.link_quality.filter(|_| !s.practice) {
        // A guest's link to the host, beside the equipment panel.
        let (w, h) = (screen.width() / scale, screen.height() / scale);
        roster::connection_glyph(&p, w - 290., h - 24., link);
    }
    let tally = hurt::tally(p.ui.ctx(), s, 0);
    if s.own.dead > 0 {
        let w = screen.width() / scale;
        let x = w * 0.5 - 150.;
        let y = 24.;
        let finish = finish_during_knockout(s, m.started, m.heat_ticks());
        // How the next life starts depends on the recording's rules.
        let respawn_note = (finish.is_none() && s.version >= 19 && !s.practice).then_some(
            if s.version >= peck_session::SADDLE_RESPAWN_VERSION {
                "Back in the saddle, shielded until you fire."
            } else {
                "Your ostrich will run to your new spawn."
            },
        );
        let recall = respawn_note.is_some();
        panel(&p, x, y, 300., if recall { 98. } else { 78. });
        let record = death_record(m.kills, s, &tally);
        let cause = death_cause(s, record, m.scores);
        // Kept for after the respawn, Tab and Pause: how you went down.
        let recap = (!s.practice).then(|| {
            let recap = recap_of(s, record, m.roster, &tally);
            keep_death(p.ui.ctx(), 0, s, record, &cause, recap.clone(), &tally);
            recap
        });
        p.fit_text(x + 12., y + 7., 15., (&cause, ""), ORANGE, false, 276.);
        p.accessible_label(
            p.rect(x + 12., y + 7., 276., 20.),
            egui::Id::new("eliminated by"),
            &cause,
        );
        let event = if m.heat { "Heat" } else { "Match" };
        let headline = match (m.connection_stalled, finish) {
            (true, _) => "Waiting for host updates".into(),
            (_, Some(0)) => format!("{event} complete"),
            (_, Some(ticks)) => format!("{event} ends in {:.1} s", countdown_seconds(ticks)),
            (_, None) => format!("Back on the grid in {:.1} s", countdown_seconds(s.own.dead)),
        };
        p.text(x + 12., y + 29., 29., &headline, PAPER, true);
        if !s.practice {
            let awards = peck_session::medals(m.kills, s.id);
            let feed = kill_feed(&p, w - 20., 20., s.tick, s.id, m.kills, m.roster, &awards);
            if let Some(cake) = &s.cake {
                let top = if feed.is_finite() {
                    (feed.bottom() - screen.top()) / scale + 6.
                } else {
                    20.
                };
                cake_hud::feed(&p, w - 20., top, s.tick, cake, m.roster);
            }
        }
        if let Some(note) = respawn_note {
            p.text(x + 12., y + 67., 15., note, MINT, false);
        }
        let panel_h = if recall { 98. } else { 78. };
        // How you went down, and what to try next: not once the match is
        // over, nor over the standings.
        let card = match recap.as_ref().filter(|_| finish.is_none() && !m.scoreboard) {
            Some(recap) => death_recap(
                &p,
                (x, y + panel_h + 6.),
                recap,
                0,
                m.settings.accessibility.reading_factor(),
            ),
            None => Rect::NOTHING,
        };
        // Show who got you: a marker through walls with their health and range.
        if finish.is_none()
            && !m.scoreboard
            && let Some(rival) = crate::scene::killer(s)
        {
            let rider = s.own.attacker_rider.map_or(0, usize::from);
            let label = format!(
                "{}  ·  {} HP",
                race_name(m.scores, rival.id, rider).to_uppercase(),
                rival.hp
            );
            world_marker(
                &p,
                screen,
                &m,
                (peck_session::unpack(rival.xyz), 2.4, &label),
                p.rect(x, y, 300., panel_h).union(card),
                &[],
                None,
            );
        }
        if m.scoreboard {
            cake_hud::standings(
                &p,
                w / 2. - 157.,
                if recall { 134. } else { 122. },
                16,
                m.scores,
                m.kills,
                s,
                "MATCH STANDINGS",
                true,
            );
            // Left of the board: how you went down.
            if let Some(last) = hurt::last_death(p.ui.ctx(), s, 0) {
                let reading = m.settings.accessibility.reading_factor();
                tab_last_death(&p, (w, 24.), &last, reading);
            }
        }
        return None;
    }
    // Back on the grid: the last death, for its compact card and Tab.
    let last_death = hurt::last_death(p.ui.ctx(), s, 0);
    let low_health = low_health(s);
    if low_health {
        // A steady edge, not a flash: it stays with Reduce combat flashes.
        draw_low_health_edges(p.ui.painter(), screen, scale);
    }
    let sight = s.primary_sight(m.aim);
    let primary = sight.weapon;
    let readiness = WeaponReadiness::current(primary, &s.own, peck_session::Balance::at(s.version));
    let saddle = m.first_person;
    let project = |world| {
        let clip = m.matrix * crate::scene::graphics(world).extend(1.);
        (clip.w > 0.001).then(|| {
            screen.center()
                + vec2(clip.x * screen.width(), -clip.y * screen.height()) / (2. * clip.w)
        })
    };
    let centre = if saddle && primary != Weapon::Peck {
        screen.center()
    } else {
        let point = project(sight.point).unwrap_or(screen.center());
        if saddle {
            screen.shrink(16. * scale).clamp(point)
        } else {
            point
        }
    };
    let recovery = recovery_pad(s);
    let recovery_guide =
        recovery.map(|i| RecoveryGuide::at(s, m.matrix, m.viewpoint, s.arena.map.pads()[i].1));
    let companion = m.companion;
    let nearby_pickup = if !s.practice && s.own.hp > 0 {
        let use_key = m.settings.bound_key(6);
        crate::pickups::nearby_prompt(s, use_key)
            .filter(|pickup| m.pickup_label.is_none() || pickup.pending_reclaim)
    } else {
        None
    };
    // The lane round the sight (round 20): The Coop's TURN IN, when it shows.
    let crossing = m.spring_cue == Some(crate::spring_return::SpringCue::Airborne);
    let outside = (matches!(
        s.arena.map,
        peck_session::ArenaId::Coop | peck_session::ArenaId::CoopXl
    ) && s.own.hp > 0
        && !crossing)
        .then(|| peck_session::coop_return::guided_return_deck_on(s.arena.map, &s.own))
        .flatten()
        .filter(|deck| {
            // Once the spring has fired, resume guidance to the rider's next destination.
            s.own.vel.y < 9. || deck.distance_squared(s.own.pos.with_y(0.)) > 14.
        });
    let bird_target = companion.filter(|bird| {
        (!bird.in_reach || !s.arena.map.can_mount(&s.own, bird.at))
            && (outside.is_none()
                || peck_session::coop_return::return_deck_on(s.arena.map, bird.at).is_some())
    });
    let turn_in = (!m.scoreboard
        && bird_target.is_none()
        && outside.is_none()
        && matches!(
            s.arena.map,
            peck_session::ArenaId::Coop | peck_session::ArenaId::CoopXl
        )
        && s.own.hp > 0
        && !crossing)
        .then(|| peck_session::coop_return::turn_in_point_on(s.arena.map, &s.own))
        .flatten();
    if !s.practice || m.target_practice {
        let target_label = if s.own.hp > 0 {
            mark_targets(
                &p,
                screen,
                s,
                m.matrix,
                &sight,
                m.target_markers,
                m.team_rows(),
            )
        } else {
            Rect::NOTHING
        };
        let pads = s.arena.map.pads();
        let modern_pads = s.version >= LOADOUT_VERSION && !s.practice;
        let limit_pads = modern_pads && m.settings.newcomer();
        let mut pad_indices: [usize; 9] = std::array::from_fn(|i| i);
        if limit_pads {
            pad_indices.sort_by(|&a, &b| {
                s.own
                    .pos
                    .distance_squared(pads[a].1)
                    .total_cmp(&s.own.pos.distance_squared(pads[b].1))
            });
        }
        let navigation = bird_target.is_some()
            || outside.is_some()
            || turn_in.is_some()
            || m.training.objective.is_some();
        for i in pad_indices {
            let (item, point) = pads[i];
            if !crate::pickups::pad_visible(s, item) {
                continue;
            }
            let timer = s.arena.timers[i];
            let marker = point + glam::Vec3::Y * PICKUP_MARKER_HEIGHT;
            let weapon = item.weapon();
            let power_weapon = weapon == Some(Weapon::Zap);
            // A newcomer is shown only pads they can use now, not timers.
            let waiting = timer > 0 && recovery != Some(i);
            let show_ready = power_weapon || (modern_pads && weapon.is_some());
            if (timer == 0 && !show_ready && recovery != Some(i))
                || (limit_pads
                    && (navigation || recovery.is_some() || s.own.kit.foot_ticks > 0)
                    && recovery != Some(i))
                || (waiting && m.settings.newcomer())
                || s.own.pos.distance_squared(marker)
                    > if power_weapon { 52. * 52. } else { 36. * 36. }
                || s.arena.map.occluded(s.own.eye(), marker)
            {
                continue;
            }
            let pos = m.matrix * crate::scene::graphics(marker).extend(1.);
            if !in_pickup_view(pos) {
                continue;
            }
            let xy = screen.center()
                + vec2(
                    pos.x / pos.w * screen.width(),
                    -pos.y / pos.w * screen.height(),
                ) * 0.5;
            if s.actor_blocks_view(m.viewpoint.position, marker) {
                continue;
            }
            let label = if recovery == Some(i) {
                "SEED POUCH".to_owned()
            } else if let Some(weapon) = weapon.filter(|_| modern_pads) {
                weapon_pad_label(weapon, timer)
            } else if timer == 0 {
                "ZAP READY".to_owned()
            } else {
                format!(
                    "{}  {}s",
                    item.weapon().map_or("SEED POUCH", |v| v.label()),
                    timer.div_ceil(60)
                )
            };
            let mut painter = p.ui.painter().clone();
            let ink = weapon.filter(|_| modern_pads).map_or(PAPER, |weapon| {
                let [r, g, b] = crate::equipment::weapon_color(weapon);
                Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8)
            });
            let text =
                painter.layout_no_wrap(label, FontId::proportional((12. * scale).max(10.)), ink);
            let (plate, opacity) =
                pickup_plate(xy, text.size() + vec2(12., 4.) * scale, centre, scale);
            if opacity <= 0. || plate.intersects(target_label) {
                continue;
            }
            painter.multiply_opacity(opacity);
            HudLoad::world_label(&painter, true, || {
                painter.rect_filled(plate, 2., INK);
                painter.galley(plate.center() - text.size() * 0.5, text, ink);
                plate
            });
            if limit_pads {
                break;
            }
        }
        if let Some(pickup) = nearby_pickup
            .as_ref()
            .filter(|p| p.actionable && !m.scoreboard)
            && recovery_guide.is_none_or(|guide| pickup.at != guide.point)
        {
            let marker = pickup.at + glam::Vec3::Y;
            if let Some(point) = project(marker)
                && screen.shrink(12. * scale).contains(point)
                && point.distance(centre) > 18. * scale
                && !target_label.expand(8. * scale).contains(point)
                && !s.arena.map.occluded(m.viewpoint.position, marker)
                && !s.actor_blocks_view(m.viewpoint.position, marker)
            {
                let pin = [vec2(0., -5.5), vec2(5.5, 0.), vec2(0., 5.5), vec2(-5.5, 0.)]
                    .map(|offset| point + offset * scale);
                p.ui.painter().add(egui::Shape::convex_polygon(
                    pin.to_vec(),
                    MINT,
                    Stroke::new(1.5 * scale, INK),
                ));
            }
        }
    }
    let bunting = s.bunting > 0 && s.own.kit.foot_ticks == 0 && !s.couched;
    let hint = breakaway_hud::GadgetHint::for_rider(
        p.ui.ctx(),
        s,
        m.aim,
        m.settings.gadget_binding(s.version).unwrap_or("Unbound"),
        m.settings.accessibility.reduce_motion || m.settings.accessibility.reduce_flashes,
        !m.settings.controller_active && s.version >= CRATE_WEAPONS_VERSION,
    );
    let frag = frag_showing(s, m.target_practice);
    let beak = hint.show_beak(s, !bunting && turn_in.is_none() && !frag);
    // Who holds the lane: a frag, then the joust, then TURN IN, then a pickup.
    let lane = lane_holder([
        frag.then_some(CentreCue::Frag),
        beak.then_some(CentreCue::Joust),
        turn_in.map(|_| CentreCue::TurnIn),
        Some(CentreCue::Pickup),
    ]);
    // The joust (v48): riding at a rival ahead, a reminder of the beak; with
    // the beak down, no shooting until it's up. Under a frag, beside the sight.
    let charged = s.version >= peck_session::WEAPONS_VERSION;
    if s.charging() {
        tunnel(
            p.ui.painter(),
            screen,
            m.settings.accessibility.reduce_motion,
        );
    }
    if beak {
        let full = s.charging() && charge_full(p.ui.ctx(), s);
        let painter = p.ui.painter();
        let (text, fill) = if s.couched {
            (
                painter.layout_no_wrap(
                    if full { "FULL POWER" } else { "BEAK DOWN" }.into(),
                    FontId::new(15. * scale, FontFamily::Name("Display".into())),
                    INK,
                ),
                run_hud::CROWN_GOLD,
            )
        } else {
            let action = if charged {
                crate::controls::GADGET
            } else {
                crate::controls::PECK
            };
            let hint = format!(
                "{}  ·  {}",
                m.settings.verb(action, m.settings.key(action)),
                if charged {
                    "Hold to charge"
                } else {
                    "Lower the beak"
                }
            );
            (
                painter.layout_no_wrap(
                    hint,
                    FontId::proportional(13. * scale),
                    PAPER.gamma_multiply(0.85),
                ),
                INK.gamma_multiply(0.7),
            )
        };
        let size = text.size() + vec2(14., 5.) * scale;
        let plate = if lane == Some(CentreCue::Joust) {
            Rect::from_center_size(centre + vec2(0., 44. * scale), size)
        } else {
            side_slot(screen, centre, size, joust_side(s, m.viewpoint.yaw), scale)
        };
        HudLoad::card(p.ui.ctx(), plate);
        painter.rect_filled(plate, 3., fill);
        let ink = if s.couched { INK } else { PAPER };
        painter.galley(plate.center() - text.size() * 0.5, text, ink);
    }
    // Bunting (v49): carrying a kit. A pickup's prompt waits for the lane.
    if bunting && lane == Some(CentreCue::Pickup) {
        let painter = p.ui.painter();
        let text = painter.layout_no_wrap(
            format!("{}  ·  String bunting", m.settings.key(6)),
            FontId::proportional(13. * scale),
            PAPER,
        );
        let plate = Rect::from_center_size(
            centre + vec2(0., 70. * scale),
            text.size() + vec2(12., 4.) * scale,
        );
        painter.rect_filled(plate, 3., INK.gamma_multiply(0.7));
        painter.galley(plate.center() - text.size() * 0.5, text, PAPER);
    }
    // Breakaway (v52): laser level, gadget, EMP, hot egg and crates. The
    // gadget's prompt is a pickup's: it waits for the lane, and the
    // bunting's prompt, sharing its place, goes first.
    let prompt = lane == Some(CentreCue::Pickup) && !bunting;
    breakaway_hud::breakaway_hud(&p, screen, scale, centre, &project, s, &m, hint, prompt);
    // Bunting (v49): every line within 45 m is marked, so a rider at
    // full speed has a fair second's warning.
    for line in s
        .arena
        .objects
        .iter()
        .filter(|o| o.kind == peck_session::ObjectKind::Bunting)
    {
        let at = peck_session::unpack(line.xyz) + glam::Vec3::Y * (peck_session::ROPE_HEIGHT + 0.9);
        let distance = (at - s.own.pos).with_y(0.).length();
        if distance > 45. {
            continue;
        }
        if let Some(point) = project(at)
            && screen.shrink(12. * scale).contains(point)
            && !s.arena.map.occluded(m.viewpoint.position, at)
        {
            let painter = p.ui.painter();
            let text = painter.layout_no_wrap(
                format!("BUNTING  {distance:.0} m"),
                FontId::new(14. * scale, FontFamily::Name("Display".into())),
                INK,
            );
            let plate = Rect::from_center_size(point, text.size() + vec2(12., 4.) * scale);
            painter.rect_filled(plate, 3., run_hud::CROWN_GOLD);
            painter.galley(plate.center() - text.size() * 0.5, text, INK);
            let tip = plate.center_bottom() + vec2(0., 7. * scale);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    plate.center_bottom() - vec2(6. * scale, 0.),
                    plate.center_bottom() + vec2(6. * scale, 0.),
                    tip,
                ],
                run_hud::CROWN_GOLD,
                Stroke::NONE,
            ));
        }
    }
    // A rival's honk or whistle (v45): a word above them while it lasts.
    for rival in s.others.iter().filter(|o| o.motion.honking()) {
        let at =
            peck_session::unpack(rival.xyz) + glam::Vec3::Y * if rival.mounted { 3.1 } else { 2.3 };
        if let Some(point) = project(at)
            && screen.shrink(12. * scale).contains(point)
            && !s.arena.map.occluded(m.viewpoint.position, at)
        {
            let word = if rival.mounted { "HONK!" } else { "WHEEP!" };
            let painter = p.ui.painter();
            let text = painter.layout_no_wrap(
                word.into(),
                FontId::new(17. * scale, FontFamily::Name("Display".into())),
                PAPER,
            );
            let plate = Rect::from_center_size(point, text.size() + vec2(10., 4.) * scale);
            painter.rect_filled(plate, 3., ORANGE);
            painter.galley(plate.center() - text.size() * 0.5, text, INK);
        }
    }
    let w = screen.width() / scale;
    let h = screen.height() / scale;
    // Furthest run: each rival's place and run, and the crown.
    if let Some(view) = s.furthest.as_ref().filter(|_| !m.heat) {
        run_hud::overheads(&p, screen, s, view, m.scores, project, m.viewpoint.position);
        run_hud::crown_marker(&p, screen, s, view, m.matrix, m.scores);
    }
    // King of the Cake: the cake or its carrier, marked through walls.
    let cake = s.cake.as_ref().filter(|_| !s.practice && !m.heat);
    if let Some(cake) = cake {
        cake_hud::marker(&p, screen, s, cake, m.matrix, m.team_rows());
    }
    let heat_cup = m.settings.pick();
    let heat_def = crate::cup::def(heat_cup);
    let heat_stage = m.heat.then(|| m.settings.cup_at(heat_cup).stage() % 3);
    let awards = if s.practice {
        Vec::new()
    } else {
        peck_session::medals(m.kills, s.id)
    };
    let mut upper_panel = Rect::NOTHING;
    if m.target_practice {
        panel(&p, 20., 17., 328., 89.);
        p.text(32., 23., 14., "FIRING RANGE   /   THE COOP", MINT, false);
        p.text(
            31.,
            41.,
            26.,
            &format!(
                "{} / {} TARGETS",
                s.own.score,
                peck_session::PRACTICE_TARGETS
            ),
            PAPER,
            true,
        );
        p.text(
            32.,
            78.,
            15.,
            &format!(
                "Aim at a target and fire with {}.",
                m.settings.key(crate::controls::PRIMARY_FIRE)
            ),
            PAPER,
            false,
        );
    } else if let Some(g) = &s.gallery {
        // After the finish the results card says it all.
        if g.finished.is_none() {
            gallery_hud::status(&p, g, s, &m);
        }
    } else if s.practice {
        panel(&p, 20., 17., 275., 66.);
        p.text(32., 23., 14., "TRAINING   /   THE COOP", MINT, false);
        p.text(
            31.,
            40.,
            27.,
            &format!(
                "{:02}   {}",
                s.trial.gate + 1,
                GATES[s.trial.gate as usize].2
            ),
            PAPER,
            true,
        );
    } else {
        let seconds = match_seconds(s.tick, m.started, m.heat_ticks());
        let show_invite = seconds.is_none() && m.lan_role != Some(LanRole::Guest);
        let cake = s.cake.as_ref().filter(|_| !m.heat);
        let status_height = if m.heat {
            128.
        } else if cake.is_some() && seconds.is_some() {
            116.
        } else if show_invite {
            107.
        } else {
            84.
        };
        let teams = team_target(m.scores).filter(|_| !m.heat);
        panel(
            &p,
            20.,
            17.,
            if teams.is_some() || cake.is_some() {
                282.
            } else {
                244.
            },
            status_height,
        );
        let closing = seconds.is_some_and(|n| n <= 10);
        let title: std::borrow::Cow<'_, str> = match (closing, heat_stage) {
            (true, _) => "FINAL SECONDS".into(),
            (false, Some(heat)) => format!("Heat {}  ·  {}", heat + 1, s.arena.map.title()).into(),
            _ => s.arena.map.title().into(),
        };
        p.text(
            32.,
            23.,
            14.,
            &title,
            if closing { ORANGE } else { MINT },
            false,
        );
        if let (Some(seconds), Some(cake)) = (seconds, cake) {
            cake_hud::status(&p, s, cake, m.scores, seconds, closing);
        } else if let (Some(seconds), Some(target)) = (seconds, teams) {
            let (mint, copper) = team_totals(m.scores.iter().copied());
            team_score_line(&p, 31., 40., 25., mint, copper);
            let point = mint.max(copper) >= i32::from(target) - 3;
            let line = format!(
                "{}:{:02}   ·   First to {target}   ·   You {}",
                seconds / 60,
                seconds % 60,
                s.own.score
            );
            p.text(
                32.,
                75.,
                15.,
                &line,
                if point || closing { ORANGE } else { PAPER },
                point,
            );
            p.accessible_label(
                p.rect(31., 39., 250., 54.),
                egui::Id::new("team score"),
                &format!(
                    "Mint {mint}, Copper {copper}. First to {target}. {} seconds left. You have {}.",
                    seconds,
                    frag_count(s.own.score)
                ),
            );
        } else if let Some(seconds) = seconds {
            let score = if m.heat {
                format!("{} FRAGS", s.own.score)
            } else {
                format!(
                    "{} / {} {}",
                    s.own.score,
                    wording::target(s.version, m.scores.len()),
                    // The clock sits beside this line: keep it short.
                    if wording::furthest() {
                        "m"
                    } else if wording::knock_offs() {
                        "KOs"
                    } else {
                        "frags"
                    }
                )
            };
            p.text(31., 39., 27., &score, PAPER, true);
            p.text(
                172.,
                39.,
                27.,
                &format!("{}:{:02}", seconds / 60, seconds % 60),
                if closing { ORANGE } else { PAPER },
                true,
            );
            let target = wording::target(s.version, m.scores.len());
            let (line, point) = match (&s.furthest, m.heat) {
                (Some(view), false) => run_hud::status_line(m.scores, s.id, view),
                _ => race_position(m.scores, s.id, s.own.score, target),
            };
            p.text(
                32.,
                75.,
                15.,
                &line,
                if point { ORANGE } else { PAPER },
                point,
            );
        } else {
            p.text(31., 39., 27., "Warm-up", PAPER, true);
            p.text(32., 75., 15., "Waiting for a second rider", PAPER, false);
            if show_invite {
                p.text(32., 97., 14., "Esc  ·  Invite a rider", MINT, false);
            }
        }
        if m.heat {
            let total = m.settings.cup_at(heat_cup).live_total(s.own.score);
            p.text(
                32.,
                100.,
                16.,
                &format!("CUP {total}  ·  {}", heat_def.target(total)),
                MINT,
                true,
            );
            let track = p.rect(32., 126., 220., 5.);
            let painter = p.ui.painter();
            painter.rect_filled(track, 1., Color32::from_gray(84));
            let gold = f32::from(heat_def.bars[2]);
            let width = track.width() * f32::from(total).min(gold) / gold;
            painter.rect_filled(
                Rect::from_min_size(track.min, vec2(width, track.height())),
                1.,
                MINT,
            );
            for score in [heat_def.bars[0], heat_def.bars[1]] {
                let marker = track.left() + track.width() * f32::from(score) / gold;
                painter.line_segment(
                    [
                        pos2(marker, track.top() - 2. * scale),
                        pos2(marker, track.bottom() + 2. * scale),
                    ],
                    Stroke::new(1.5 * scale, PAPER),
                );
            }
        }
        // Your own name tag: a newcomer's first matches leave it off.
        if !m.settings.newcomer() {
            let portrait_y = 20. + status_height;
            let own = peck_session::Appearance::unpack(s.own.livery);
            let u = (own.rider % 8) as f32 / 8.;
            let v = (own.rider / 8) as f32 / 4.;
            panel(&p, 20., portrait_y, 163., 32.);
            p.ui.painter().image(
                m.portraits,
                p.rect(22., portrait_y + 2., 28., 28.),
                Rect::from_min_max(pos2(u, v), pos2(u + 0.125, v + 0.25)),
                Color32::WHITE,
            );
            p.fit_text(
                58.,
                portrait_y + 3.,
                19.,
                (&race_name(m.scores, s.id, own.rider), ""),
                PAPER,
                true,
                120.,
            );
        }
        if m.debug.is_none() && !peck_session::gallery::is_course(s.arena.map) {
            upper_panel = circuit_map(&p, w, s, &m, recovery_guide, companion);
            HudLoad::panel(p.ui.ctx(), upper_panel);
        }
        let top = if upper_panel.is_finite() {
            (upper_panel.bottom() - screen.top()) / scale + 8.
        } else {
            53.
        };
        let feed = kill_feed(&p, w - 20., top, s.tick, s.id, m.kills, m.roster, &awards);
        if feed.is_positive() {
            HudLoad::panel(p.ui.ctx(), feed);
        }
        upper_panel = upper_panel.union(feed);
        if let Some(cake) = cake {
            let below = if upper_panel.is_finite() {
                (upper_panel.bottom() - screen.top()) / scale + 6.
            } else {
                20.
            };
            let cake_feed = cake_hud::feed(&p, w - 20., below, s.tick, cake, m.roster);
            upper_panel = upper_panel.union(cake_feed);
            cake_hud::banner(&p, w, s, cake, m.scores);
        }
        // Furthest run: the pecking order under the feed.
        if let Some(view) = s.furthest.as_ref().filter(|_| !m.heat && !m.scoreboard) {
            let below = if upper_panel.is_finite() {
                (upper_panel.bottom() - screen.top()) / scale + 6.
            } else {
                20.
            };
            let bottom = run_hud::ladder_board(&p, w - 220., below, m.scores, s.id, view);
            upper_panel = upper_panel.union(p.rect(w - 220., below, 200., bottom - below));
        }
    }
    let mut card = Rect::NOTHING;
    if let Some(objective) = m.training.objective {
        card = training::objective(&p, m.settings, &objective, 172.);
        HudLoad::card(p.ui.ctx(), card);
        if let Some((step, age)) = objective.cleared {
            training::cleared(&p, w, step, age, m.settings.accessibility.reduce_motion);
        }
    }
    if !m.scoreboard && !m.captions.is_empty() {
        let y = if upper_panel.is_finite() {
            (upper_panel.bottom() - screen.top()) / scale + 11.
        } else if m.debug.is_some() {
            53.
        } else {
            20.
        };
        let x = w - 251.;
        let mut lines: Vec<(&str, &str, u8)> = Vec::with_capacity(m.captions.len());
        for cue in m.captions {
            let relative = cue.source - m.viewpoint.position;
            let direction = if relative.with_y(0.).length_squared() < 4. {
                "close"
            } else {
                compass_word(relative.x.atan2(relative.z) - f32::from(m.viewpoint.yaw) / 10430.378)
            };
            if let Some((_, _, count)) = lines
                .iter_mut()
                .find(|(label, at, _)| *label == cue.label && *at == direction)
            {
                *count += 1;
            } else {
                lines.push((cue.label, direction, 1));
            }
        }
        let captions = panel(&p, x, y, 231., 35. + lines.len() as f32 * 22.);
        upper_panel = upper_panel.union(captions);
        p.text(x + 11., y + 7., 14., "COMBAT SOUNDS", MINT, true);
        for (row, (label, direction, count)) in lines.into_iter().enumerate() {
            let text = if count > 1 {
                format!("{label}  ·  {direction}  ×{count}")
            } else {
                format!("{label}  ·  {direction}")
            };
            p.text(
                x + 11.,
                y + 27. + row as f32 * 22.,
                15.,
                &text,
                PAPER,
                false,
            );
        }
    }
    // Back on the grid: how you went down stays for 6 s under the map and
    // feed, out of the centre lane, until you fire.
    let mut recap_card = false;
    if let Some(last) = last_death.as_ref().filter(|_| !m.scoreboard && !s.practice)
        && let Some(opacity) = last.card_opacity(s.tick)
    {
        let reading = m.settings.accessibility.reading_factor();
        // Wider at a larger text size, never into the centre lane.
        let width = (300. * reading).min(w * 0.5 - 120.);
        let y = if upper_panel.is_finite() {
            (upper_panel.bottom() - screen.top()) / scale + 8.
        } else {
            20.
        };
        let at = (w - 20. - width, y, width);
        let card = after_death_card(&p, at, last, opacity, 0, reading);
        upper_panel = upper_panel.union(card);
        recap_card = true;
    }
    // From v45 under Nobody dies: a rival's loose bird is in honking range.
    let shoo = (s.twists.nobody_dies()
        && s.version >= peck_session::MISCHIEF_VERSION
        && s.own.kit.foot_ticks == 0
        && s.arena.objects.iter().any(|o| {
            o.kind == peck_session::ObjectKind::Bird
                && o.id != s.arena.own_bird
                && peck_session::unpack(o.xyz).distance(s.own.pos) < peck_session::HONK_RANGE
        }))
    .then(|| format!("Loose bird nearby · {} to honk it away", m.settings.key(9)));
    let back_off = wall_wedge_notice(m.wall_wedged, m.settings.key(1));
    // Thrown by a moving obstacle: name it.
    let swept = (knocked_off(s) && s.own.hit_by == peck_session::Weapon::Hazard)
        .then(|| format!("{} · Run back to your bird", obstacle_verdict(s)));
    let rider_notice = if m.connection_stalled {
        Some(("Waiting for host updates", ORANGE))
    } else if let Some(back_off) = &back_off {
        Some((back_off.as_str(), ORANGE))
    } else if let Some(swept) = &swept {
        Some((swept.as_str(), ORANGE))
    } else if knocked_off(s) && s.twists.nobody_dies() {
        Some(("Thrown · Run back to your bird", ORANGE))
    } else if knocked_off(s) {
        Some(("Knocked off · Remount for full health", ORANGE))
    } else if s.spawn_shield().is_some() && s.own.spawn_tick == 0 {
        // The v43 opening shield at green.
        Some(("Opening shield · Held until you fire", MINT))
    } else if s.spawn_shield().is_some() {
        Some(("Back in the saddle · Shielded until you fire", MINT))
    } else if let Some(shoo) = &shoo {
        Some((shoo.as_str(), MINT))
    } else {
        m.spring_cue.map(|cue| match cue {
            crate::spring_return::SpringCue::Airborne => ("Spring launch · Over the bank", ORANGE),
            crate::spring_return::SpringCue::Landed => ("Back in the arena", MINT),
        })
    };
    let briefing = heat_stage
        .filter(|_| s.tick < 360 && m.debug.is_none())
        .map(|_| arena_briefing(s.arena.map));
    let grid_go = !s.practice && s.tick <= 42 && (m.lan_role.is_none() || m.started == Some(1));
    let top_notice = rider_notice
        .map(|(text, tint)| {
            (
                text,
                tint,
                FontId::new(19. * scale, FontFamily::Name("Display".into())),
            )
        })
        .or_else(|| {
            grid_go.then(|| {
                (
                    "GO!",
                    MINT,
                    FontId::new(38. * scale, FontFamily::Name("Display".into())),
                )
            })
        })
        .or_else(|| briefing.map(|text| (text, PAPER, FontId::proportional(16. * scale))));
    if let Some((text, tint, font)) = top_notice.filter(|_| !m.scoreboard) {
        let painter = p.ui.painter();
        let label = painter.layout_no_wrap(text.to_owned(), font, tint);
        let bounds = Rect::from_center_size(p.xy(w * 0.5, 34.), label.size());
        let plate = bounds.expand2(vec2(10., 5.) * scale);
        // A card the notice chip steps below.
        HudLoad::card(p.ui.ctx(), plate);
        let painter = p.ui.painter();
        painter.rect_filled(plate, 3., INK);
        painter.galley(bounds.min, label, tint);
    }
    let mut markers = [None; 2];
    if !m.scoreboard {
        if let Some(bird) = bird_target {
            markers[0] = Some(
                outside
                    .and_then(|_| {
                        peck_session::coop_return::chase_waypoint_on(s.arena.map, &s.own, bird.at)
                    })
                    .map_or((bird.at, 2.5, "YOUR OSTRICH"), |turn| {
                        (turn, 0.5, "AROUND THE SPRING")
                    }),
            );
        } else if let Some(deck) = outside.filter(|_| !companion.is_some_and(|b| b.in_reach)) {
            if let Some(turn) =
                peck_session::coop_return::approach_waypoint_on(s.arena.map, s.own.pos, deck)
            {
                markers[0] = Some((turn, 0.55, "AROUND THE BANK"));
            } else {
                let cue = if peck_session::coop_return::ease_onto_deck(&s.own, m.aim, deck) {
                    "EASE OFF & TURN"
                } else {
                    "SPRING TO ARENA"
                };
                markers[0] = Some((deck, 0.4, cue));
            }
        } else if let Some(turn) = turn_in {
            // Warn while the rider can still hold the bank, not after the lip.
            markers[0] = Some((turn, 0.6, "TURN IN"));
            // The banner under the sight only while it holds the lane: under
            // a frag or the joust, the marker alone says it.
            if lane == Some(CentreCue::TurnIn) {
                let to_turn = turn - s.own.pos;
                let left = m.aim.x * to_turn.z - m.aim.z * to_turn.x > 0.;
                let text = if left { "<  TURN IN" } else { "TURN IN  >" };
                let painter = p.ui.painter();
                let font = FontId::new(26. * scale, FontFamily::Name("Display".into()));
                let label = painter.layout_no_wrap(text.to_owned(), font, ORANGE);
                let bounds = Rect::from_center_size(centre + vec2(0., 64. * scale), label.size());
                let plate = bounds.expand2(vec2(10., 4.) * scale);
                HudLoad::card(p.ui.ctx(), plate);
                painter.rect_filled(plate, 3., INK);
                painter.galley(bounds.min, label, ORANGE);
            }
        }
        if markers[0].is_none()
            && !crossing
            && let Some(guide) = recovery_guide.filter(|guide| guide.edge_pointer())
        {
            markers[1] = Some((guide.point, PICKUP_MARKER_HEIGHT, "SEED POUCH"));
        }
    }
    if let Some(objective) = m.training.objective
        && let Some(at) = objective.marker
        && !m.scoreboard
        && markers[1].is_none()
    {
        let label = objective.marker_label();
        if label == "ROOKIE" {
            // The Rookie needs no plate while it is on screen and in the
            // sight's cone: the rider is already looking at it.
            let head = at + glam::Vec3::Y * ROOKIE_MARKER_HEIGHT;
            let sighted = project(head).is_some_and(|point| {
                screen.contains(point)
                    && point.distance(screen.center()) < screen.width().min(screen.height()) * 0.28
            });
            if !sighted {
                markers[1] = Some((at, ROOKIE_MARKER_HEIGHT, label));
            }
        } else {
            markers[1] = Some((at, PICKUP_MARKER_HEIGHT, label));
        }
    }
    if s.practice && !m.target_practice && s.gallery.is_none() {
        let elapsed = if s.trial.start == 0 {
            0
        } else {
            s.tick - s.trial.start
        };
        let (x, z, _) = GATES[s.trial.gate as usize];
        let gate = glam::Vec3::new(x, 0., z);
        let waypoint = practice_waypoint(s);
        let (at, guide) = waypoint.unwrap_or((gate, "GATE"));
        if !m.scoreboard && outside.is_none() {
            let target = crate::scene::course_surface(s.arena.map, at);
            markers[1] = Some((target, if waypoint.is_some() { 1.1 } else { 3.1 }, guide));
        }
        let b = if m.settings.best_lap > 0 {
            format!("   BEST {:.2}", m.settings.best_lap as f32 / 60.)
        } else {
            String::new()
        };
        panel(&p, 20., 87., 333., 57.);
        let s_keys = &m.settings;
        let help = match s.trial.gate {
            _ if outside.is_some() => "Step onto the marked spring to rejoin the track.".into(),
            0 if s_keys.controller_active => {
                format!(
                    "{} to run. Tap {} before the ring.",
                    s_keys.key(0),
                    s_keys.key(4)
                )
            }
            0 => format!(
                "Run with {}. Tap {} before the ring.",
                s_keys.key(0),
                s_keys.key(4)
            ),
            1 if s_keys.controller_active => {
                "Jump, then push both sticks left or both right.".into()
            }
            1 => format!(
                "Jump, hold {} or {} and turn that way.",
                s_keys.key(2),
                s_keys.key(3)
            ),
            2 if waypoint.is_some() => "Follow the amber markers up the west ramp.".into(),
            2 => "Strafe into the striped bank as you descend.".into(),
            3 => "Strafe and turn as you jump toward the ring.".into(),
            4 if waypoint.is_some() => "Take the bridge ramp up to the ring.".into(),
            4 => format!("Press {} again in the air over the bridge.", s_keys.key(4)),
            5 => egg_gate_hint(s, s_keys),
            _ if s.own.crouched && s.own.slide == 0 => {
                format!("Release {} and press it again at the gate.", s_keys.key(5))
            }
            _ => format!(
                "Build speed. Press {} as you enter the gate.",
                s_keys.key(5)
            ),
        };
        let near_gate = !below_flap_gate(s)
            && s.own.pos.with_y(0.).distance_squared(gate) < peck_session::GATE_RADIUS_SQUARED;
        let prior = s.trial.gate.checked_sub(1).map(usize::from);
        let split = prior.and_then(|i| s.trial.splits.map(|times| (i, times[i])));
        if near_gate && s.trial.start > 0 {
            let message = [
                "Hop through while airborne",
                "Turn toward your held strafe in the air",
                "Keep strafe held against the steep face",
                "Strafe and turn as you take off",
                "Flap above the bridge",
                "Blast off inside the gate",
                "Slide through while moving",
            ][usize::from(s.trial.gate)];
            upper_panel = panel(&p, 20., 151., 333., 29.);
            p.text(31., 154., 16., message, ORANGE, true);
        } else if m.missed_gate {
            upper_panel = panel(&p, 20., 151., 333., 29.);
            p.text(
                31.,
                154.,
                16.,
                "Gate missed  ·  Circle back to the ring",
                ORANGE,
                true,
            );
        } else if let Some((i, at)) = split
            && elapsed.saturating_sub(at) < 150
        {
            let diff = m.settings.best_splits.map_or(String::new(), |best| {
                format!("   {:+.2} s vs best", (at as f32 - best[i] as f32) / 60.)
            });
            upper_panel = panel(&p, 20., 151., 333., 29.);
            p.text(
                31.,
                154.,
                16.,
                &format!("Gate {} clear   {:.2} s{diff}", i + 1, at as f32 / 60.),
                MINT,
                true,
            );
        }
        p.text(31., 117., 14., &help, MINT, false);
        p.text(
            31.,
            92.,
            15.,
            &format!(
                "{:.2} s{b}   ·   {} to retry",
                elapsed as f32 / 60.,
                m.settings.key(9)
            ),
            PAPER,
            false,
        );
    }
    let kit = s.own.kit;
    let armed = s.in_hand();
    speed_gauge(
        &p,
        h,
        s,
        primary,
        m.cruise,
        !m.settings.accessibility.hide_ground_name,
    );
    let carried = (1..=kit.slots.len()).contains(&usize::from(kit.selected));
    let zap = peck_session::ZapGauge::of(s.version, armed, kit.charge).filter(|_| carried);
    let weapon = if let Some(gauge) = zap {
        // v71: how hot it is, and how long a hold from cold it has left.
        match gauge.hold_seconds() {
            Some(hold) => format!(
                "{}   /   HEAT {:.0}%  ·  {hold} s",
                armed.name(),
                gauge.heat() * 100.
            ),
            None => format!("{}   /   WRECK  ·  LAST BURST", armed.name()),
        }
    } else if carried && armed == Weapon::Zap && s.version >= peck_session::WEAPONS_VERSION {
        let ammo = kit.slots[(kit.selected - 1) as usize].ammo;
        format!("{}   /   {:.1} s", armed.name(), f32::from(ammo) / 10.)
    } else if carried {
        let ammo = kit.slots[(kit.selected - 1) as usize].ammo;
        format!(
            "{}   /   {ammo} {}",
            armed.name(),
            if ammo == 1 { "round" } else { "rounds" }
        )
    } else if kit.foot_ticks > 0 && s.twists.nobody_dies() {
        "UNARMED   /   RUN BACK".into()
    } else if armed == Weapon::Sling && primary != Weapon::Peck {
        "SLINGSHOT   /   15 DMG".into()
    } else if primary == Weapon::Peck {
        "PECK   /   CLOSE RANGE".into()
    } else {
        "LASER EYES".into()
    };
    let mut slots = Rect::NOTHING;
    let mut remount = Rect::NOTHING;
    // A newcomer never sees more than seven panels: while the death recap's
    // card is up after a respawn, the weapon slots step aside. They are the
    // least needed then: the respawn left them empty but for the primary,
    // and the equipment panel still names the weapon in hand and its ammo.
    let slots_aside = recap_card && m.settings.newcomer();
    if !s.practice && s.own.hp > 0 {
        if !slots_aside {
            slots = loadout_strip(
                &p,
                w - 20.,
                h - 144.,
                kit,
                primary,
                SlotHints::new(s.version, |action| m.settings.bound_key(action)),
                false,
            );
            slots = breakaway_hud::held_gadget_row(&p, s, slots, hint);
            HudLoad::panel(p.ui.ctx(), slots);
        }
        if kit.foot_ticks > 0 && s.version >= 19 {
            let close = companion.is_some_and(|bird| bird.in_reach);
            let recovering = kit.recovering_on_foot();
            let title = companion.map_or_else(
                || "Find your ostrich".to_owned(),
                |bird| {
                    if bird.in_reach {
                        if recovering {
                            "Getting your footing".to_owned()
                        } else {
                            "Your ostrich  ·  Within reach".to_owned()
                        }
                    } else {
                        let delta = bird.at - s.own.pos;
                        let angle = delta.x.atan2(delta.z) - m.aim.x.atan2(m.aim.z);
                        if let Some(level) = bird.height_relation(delta)
                            && !bird.spooked
                        {
                            let horizontal = delta.with_y(0.).length();
                            let height = delta.y.abs();
                            return if horizontal < 1. {
                                format!("Your ostrich  ·  {height:.0} m {level}")
                            } else {
                                format!(
                                    "{horizontal:.0} m {}  ·  {height:.0} m {level}",
                                    compass_word(angle)
                                )
                            };
                        }
                        let state = if bird.coming {
                            "Coming"
                        } else if bird.spooked {
                            "Spooked"
                        } else if bird.returning {
                            "Returning"
                        } else if delta.length_squared() < 6. * 6.
                            && s.arena.map.occluded(s.own.eye(), bird.at + glam::Vec3::Y)
                        {
                            "Behind cover"
                        } else {
                            "Your ostrich"
                        };
                        format!(
                            "{state}  ·  {:.0} m {}",
                            delta.length(),
                            compass_word(angle)
                        )
                    }
                },
            );
            // From v45 under Nobody dies, a line for the whistle and dive.
            let mischief = s.twists.nobody_dies() && s.version >= peck_session::MISCHIEF_VERSION;
            let lift = if mischief { 22. } else { 0. };
            remount = panel(&p, 20., h - 178. - lift, 265., 82. + lift);
            p.text(30., h - 174. - lift, 19., &title, PAPER, true);
            let prompt = remount_prompt(m.settings, close, recovering);
            p.text(
                30.,
                h - 149. - lift,
                19.,
                &prompt,
                if close && !recovering { MINT } else { PAPER },
                true,
            );
            let cap = peck_session::RUN_BACK_CAP_TICKS;
            let (status, tint) = if s.twists.nobody_dies() {
                let left = cap.saturating_sub(kit.foot_ticks) / peck_session::HZ as u16;
                if kit.foot_ticks >= cap {
                    ("Can't be hit  ·  Your bird is coming".to_owned(), MINT)
                } else {
                    (
                        format!("Can't be hit  ·  Bird comes to you in {}", left + 1),
                        MINT,
                    )
                }
            } else if recovering {
                ("On foot  ·  Briefly protected".to_owned(), MINT)
            } else {
                ("On foot  ·  One hit left".to_owned(), ORANGE)
            };
            p.text(30., h - 124. - lift, 15., &status, tint, false);
            if mischief {
                let hint = format!(
                    "{}  ·  Whistle      {}  ·  Dive",
                    m.settings.key(9),
                    m.settings.key(5)
                );
                p.text(30., h - 124., 15., &hint, PAPER, false);
            }
        } else if kit.foot_ticks > 0 && s.own.hp > 0 {
            let nearest = s
                .arena
                .objects
                .iter()
                .filter(|o| o.kind == peck_session::ObjectKind::Bird)
                .map(|o| peck_session::unpack(o.xyz))
                .filter(|pos| !s.arena.map.occluded(s.own.eye(), *pos + glam::Vec3::Y))
                .min_by(|a, b| {
                    a.distance_squared(s.own.pos)
                        .total_cmp(&b.distance_squared(s.own.pos))
                });
            let close = nearest.is_some_and(|at| s.arena.map.can_mount(&s.own, at));
            let title = if close {
                format!("Hold {} to mount", m.settings.key(6))
            } else if let Some(at) = nearest {
                let delta = at - s.own.pos;
                let angle = delta.x.atan2(delta.z) - f32::from(s.own.yaw) / 10430.378;
                format!(
                    "Loose bird  ·  {:.0} m {}",
                    delta.length(),
                    compass_word(angle)
                )
            } else {
                "On foot".into()
            };
            remount = panel(&p, 20., h - 154., 248., 58.);
            p.text(30., h - 150., 19., &title, PAPER, true);
            if close && kit.mounting > 0 {
                let track = p.rect(30., h - 119., 220., 5.);
                p.ui.painter().rect_filled(track, 2., INK);
                p.ui.painter().rect_filled(
                    Rect::from_min_size(
                        track.min,
                        vec2(
                            track.width() * f32::from(kit.mounting) / 30.,
                            track.height(),
                        ),
                    ),
                    2.,
                    MINT,
                );
            } else {
                let left = (480u16.saturating_sub(kit.foot_ticks)).div_ceil(60);
                let line = if left > 0 {
                    format!("Replacement in {left} s")
                } else {
                    "Replacement approaching".into()
                };
                p.text(30., h - 124., 15., &line, MINT, false);
            }
        }
        let painter = p.ui.painter();
        let anchor = p.xy(w * 0.5, h - 74.);
        let two_lines = match (nearby_pickup.as_ref(), m.pickup_label) {
            (Some(pickup), Some(result)) if pickup.pending_reclaim => Some((
                result.to_owned(),
                format!("{}  ·  {}", pickup.name, pickup.instruction),
                PAPER,
            )),
            (Some(pickup), _) if pickup.actionable => {
                let title = format!(
                    "{}  ·  {}",
                    pickup.name,
                    pickup_location(s.own.pos, pickup.at, m.viewpoint.yaw)
                );
                Some((title, pickup.instruction.clone(), MINT))
            }
            _ => None,
        };
        if let Some((title, detail, tint)) = two_lines {
            let name = painter.layout_no_wrap(
                title,
                FontId::new(18. * scale, FontFamily::Name("Display".into())),
                tint,
            );
            let instruction =
                painter.layout_no_wrap(detail, FontId::proportional(15. * scale), PAPER);
            let size = vec2(
                name.size().x.max(instruction.size().x),
                name.size().y + instruction.size().y,
            ) + vec2(18., 9.) * scale;
            let rect = Rect::from_center_size(anchor, size);
            painter.rect_filled(rect, 3., INK);
            let y = rect.top() + 4. * scale;
            let next_y = y + name.size().y;
            painter.galley(pos2(anchor.x - name.size().x * 0.5, y), name, tint);
            painter.galley(
                pos2(anchor.x - instruction.size().x * 0.5, next_y),
                instruction,
                PAPER,
            );
        } else if let Some(text) = m.pickup_label.map(str::to_owned).or_else(|| {
            nearby_pickup.map(|pickup| format!("{}  ·  {}", pickup.name, pickup.instruction))
        }) {
            let galley = painter.layout_no_wrap(text, FontId::proportional(15. * scale), PAPER);
            let rect = Rect::from_center_size(anchor, galley.size());
            painter.rect_filled(rect.expand2(vec2(9., 4.) * scale), 3., INK);
            painter.galley(rect.min, galley, PAPER);
        }
    }
    let equipment = panel(&p, w - 254., h - 115., 234., 95.);
    let left = w - 241.;
    p.text(left, h - 111., 14., &weapon, PAPER, true);
    let thrown = s.twists.nobody_dies() && s.own.kit.foot_ticks > 0;
    let (label, level, color) = if thrown {
        // The meter fills toward the bird coming to you.
        let cap = peck_session::RUN_BACK_CAP_TICKS;
        (
            "BIRD RECALL".to_owned(),
            f32::from(s.own.kit.foot_ticks.min(cap)) / f32::from(cap),
            MINT,
        )
    } else if readiness == WeaponReadiness::Ready && breakaway_hud::below_trot(s) {
        (
            "RUN TO FIRE".into(),
            s.own.speed() / peck_session::PULSE_SPEED,
            ORANGE,
        )
    } else {
        weapon_meter(primary, &s.own, readiness)
    };
    let meter = |x, y, width, height, fraction: f32, tint| {
        let r = p.rect(x, y, width, height);
        p.ui.painter().rect_filled(r, 1., Color32::from_gray(73));
        if fraction > 0. {
            p.ui.painter().rect_filled(
                Rect::from_min_size(r.min, vec2(r.width() * fraction.clamp(0., 1.), r.height())),
                1.,
                tint,
            );
        }
    };
    p.text(left, h - 88., 13., &label, color, false);
    meter(w - 130., h - 82., 95., 5., level, color);
    let health_in_danger = s.own.hp <= LOW_HEALTH;
    let vitality = if health_in_danger { ORANGE } else { MINT };
    p.text(
        left,
        h - 64.,
        24.,
        &if thrown {
            "THROWN".to_owned()
        } else if wording::knock_offs() {
            format!("{} GRIP", s.own.hp)
        } else {
            format!("{} HP", s.own.hp)
        },
        if health_in_danger { ORANGE } else { PAPER },
        true,
    );
    if low_health {
        p.text(w - 145., h - 70., 14., "LOW HEALTH", ORANGE, true);
    }
    meter(
        w - 145.,
        h - 51.,
        110.,
        9.,
        f32::from(s.own.hp) / 100.,
        vitality,
    );
    if let Some(shield) = s.spawn_shield() {
        // Spawn protection: a ring round the health readout and a bar
        // that drains over the two seconds.
        p.ui.painter().rect_stroke(
            p.rect(w - 248., h - 73., 222., 40.),
            4.,
            Stroke::new(2. * scale, MINT),
            egui::StrokeKind::Inside,
        );
        p.text(w - 145., h - 70., 14., "SHIELD", MINT, true);
        meter(w - 145., h - 40., 110., 3., shield, MINT);
    }
    breakaway_hud::heading_strip(p.ui.painter(), screen, scale, s, m.aim, slots);
    // Below the sight, every panel drawn so far (the heading strip too):
    // a marker behind the rider sits low, and a plate on a panel is blanked.
    let lower: Vec<Rect> = [slots, remount, equipment]
        .into_iter()
        .chain(
            notify::hud_panels(p.ui.ctx())
                .into_iter()
                .filter(|panel| panel.top() > screen.center().y),
        )
        .collect();
    if !m.scoreboard && !m.settings.accessibility.hide_bird_compass {
        let name = |id: u64| {
            m.scores
                .iter()
                .find(|e| e.id == id)
                .map(|e| rider_name(m.scores, id, e.rider))
                .or_else(|| roster::name(id))
                .unwrap_or_else(|| format!("Rider {id}"))
        };
        let pointers = bird_compass::pointers(s, companion.map(|bird| bird.at), name);
        bird_compass::draw(
            p.ui.painter(),
            screen.center(),
            scale,
            m.viewpoint.position,
            m.viewpoint.yaw,
            &pointers,
        );
    }
    for marker in markers.into_iter().flatten() {
        // Markers steer round the panels and the training card.
        HudLoad::world_label(p.ui.painter(), true, || {
            world_marker(
                &p,
                screen,
                &m,
                marker,
                upper_panel.union(card),
                &lower,
                Some(centre),
            )
        });
    }
    let hit_centre = if s.confirmed_peck {
        project(s.own.beam)
            .filter(|p| screen.shrink(13. * scale).contains(*p))
            .unwrap_or(centre)
    } else {
        centre
    };
    if primary == Weapon::Peck {
        let tint = if readiness == WeaponReadiness::Ready {
            MINT
        } else {
            PAPER
        };
        if saddle {
            draw_peck_assist(p.ui.painter(), screen.center(), centre, scale, tint);
        }
        draw_reticle(
            p.ui.painter(),
            centre,
            scale,
            m.settings.accessibility.reticle,
            tint,
            true,
        );
    } else {
        let ink = readiness.tint();
        let style = m.settings.accessibility.reticle;
        draw_reticle(p.ui.painter(), centre, scale, style, ink, false);
        if readiness != WeaponReadiness::Ready {
            // Alongside the sight, away from the target label and the frag banner.
            let distance = if style == ReticleStyle::Bold {
                23.
            } else {
                17.
            };
            let center = centre + vec2((distance * scale).max(14.), 0.);
            let track = Rect::from_center_size(center, vec2((3.6 * scale).max(2.), 20. * scale));
            let painter = p.ui.painter();
            painter.rect_filled(track.expand(scale.max(0.65)), 2., INK);
            painter.rect_filled(track, 1., Color32::from_gray(104));
            let fill = track.height() * readiness.progress();
            if fill > 0. {
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(track.left(), track.bottom() - fill),
                        track.right_bottom(),
                    ),
                    1.,
                    ink,
                );
            }
        }
    }
    let hits = hurt::ledger(p.ui.ctx(), &s.own, s.tick, 0);
    hurt::draw(
        p.ui.painter(),
        &hits,
        s.tick,
        m.viewpoint.yaw,
        screen,
        screen.center(),
        scale,
        m.settings.accessibility.reduce_flashes,
    );
    // The joust: a rival lined up on you, or with the beak down, gets a gold
    // arc on its side and its distance; a lowered beak also gets brackets.
    for threat in crate::rider_cues::joust_threats(s).iter().take(2) {
        joust_warning(
            p.ui.painter(),
            screen,
            scale,
            threat,
            m.viewpoint.yaw,
            &project,
            s.tick,
            m.settings.accessibility.reduce_flashes,
        );
    }
    let dealt = hit_marks::tally(p.ui.ctx(), s, 0);
    hit_marks::draw(
        p.ui.painter(),
        &dealt,
        s.tick,
        &project,
        screen,
        scale,
        m.settings.accessibility.reduce_motion,
    );
    if s.own.confirmed_hit > 0 && s.tick.saturating_sub(s.own.confirmed_hit) < 13 {
        let t = s.tick.saturating_sub(s.own.confirmed_hit) as f32 / 13.;
        // A heavier hit makes a bigger, thicker X.
        let weight = hit_marks::marker_weight(dealt.landed(s.own.confirmed_hit));
        for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
            let line = [
                hit_centre + d * (6. + 3. * t) * scale,
                hit_centre + d * (6. + 6. * weight + 3. * t) * scale,
            ];
            p.ui.painter().line_segment(
                line,
                Stroke::new(3.8 * weight * scale, INK.gamma_multiply(1. - t)),
            );
            p.ui.painter().line_segment(
                line,
                Stroke::new(2. * weight * scale, PAPER.gamma_multiply(1. - t)),
            );
        }
    }
    frag_moment(
        &p,
        screen,
        s,
        (m.kills, m.roster),
        (centre, hit_centre),
        FragStyle {
            target_practice: m.target_practice,
            calm: m.settings.accessibility.reduce_flashes || m.settings.accessibility.reduce_motion,
            guest: false,
        },
    );
    if let Some(info) = &m.debug {
        let height = if info.contains('\n') { 41. } else { 26. };
        panel(&p, w - 444., 18., 424., height);
        p.text(w - 435., 23., 12., &info, PAPER, false);
    }
    if m.scoreboard {
        let bottom = cake_hud::standings(
            &p,
            w / 2. - 157.,
            95.,
            (((h - 199.) / 22.) as usize).max(2),
            m.scores,
            m.kills,
            s,
            "MATCH STANDINGS",
            true,
        );
        // Last death left of the board, under the match panel and your
        // name tag, until the next.
        if let Some(last) = last_death.as_ref().filter(|_| !s.practice) {
            let reading = m.settings.accessibility.reading_factor();
            tab_last_death(&p, (w, 190.), last, reading);
        }
        if m.lan_role == Some(LanRole::Host) && !m.removable.is_empty() {
            // The pointer rides the bird here: the rows' Remove and Block
            // wait on the Pause page.
            let line = "Esc  •  Pause to remove a rider";
            room_news_plate(&p, w / 2., bottom + 16., line);
        }
    } else if m.empty_wheel && s.own.hp > 0 && kit.slots.iter().all(|slot| slot.ammo == 0) {
        let notice = match s
            .breakaway
            .filter(|b| kit.foot_ticks == 0 && b.gadget() != peck_session::Gadget::None)
        {
            _ if crate::pickups::weapon_crate_rules(s) => {
                "No other weapons  ·  Look for a parachute crate".into()
            }
            _ if s.version >= LOADOUT_VERSION && !s.practice => {
                "No other weapons  ·  Look for a weapon pad".into()
            }
            Some(b) => format!(
                "No other weapons  ·  {} for {}",
                m.settings.key(6),
                b.gadget().name()
            ),
            None if s.twists.breakaway() && !s.practice => {
                "No other weapons  ·  Look for an egg pad".into()
            }
            None => "No other weapons collected".into(),
        };
        room_news_plate(&p, w / 2., h - 39., &notice);
    } else if let Some((label, opacity)) =
        camera_notice(m.settings.ride_camera, m.first_person, m.camera_notice_left)
    {
        let painter = p.ui.painter();
        let text = painter.layout_no_wrap(
            label.to_owned(),
            FontId::proportional(16. * scale),
            PAPER.gamma_multiply(opacity),
        );
        let bounds = Rect::from_center_size(p.xy(w * 0.5, h - 39.), text.size());
        painter.rect_filled(
            bounds.expand2(vec2(10., 4.) * scale),
            3.,
            INK.gamma_multiply(opacity),
        );
        painter.galley(bounds.min, text, PAPER.gamma_multiply(opacity));
    }
    // Hosting: who dropped, who is back. Above the camera notice.
    if let Some(news) = m.room_news.filter(|_| m.lan_role == Some(LanRole::Host)) {
        room_news_plate(&p, w * 0.5, h - 72., news);
    }
    // The Gallery's results go over everything else, the sight included.
    if let Some(g) = s.gallery.as_ref().filter(|g| g.finished.is_some()) {
        gallery_hud::results(&p, screen, scale, g, &m);
    }
    return None;
}

/// The speed gauge at the bottom left of a view `h` panel units tall: the
/// speed band, the damage a hit of `primary` lands now, the speed and its
/// rail, CRUISE when Run forward is latched, and the slipstream chip above.
/// Shared by the main player's HUD and a couch guest's.
pub(super) fn speed_gauge(
    p: &Panel<'_>,
    h: f32,
    s: &Snapshot,
    primary: Weapon,
    cruise: bool,
    ground: bool,
) {
    let rect = p.rect(20., h - 88., 176., 68.);
    HudLoad::panel(p.ui.ctx(), rect);
    p.ui.painter()
        .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
    let armed = s.in_hand();
    // The gauge names the speed band rivals read from your bird's eyes.
    let band = peck_session::SpeedBand::of(s.own.speed());
    let (movement, shade) = if s.own.belly_sliding() {
        ("SLIDING", MINT)
    } else if s.own.crouched && s.own.grounded {
        ("CROUCHED", MINT)
    } else if s.own.kit.foot_ticks > 0 || band == peck_session::SpeedBand::Walk {
        ("WALK", MINT)
    } else {
        (band.name(), band_shade(band))
    };
    p.text(32., h - 82., 13., movement, shade, true);
    let power = if let Some(damage) = gauge_damage(s, primary) {
        damage
    } else if primary == Weapon::Peck {
        "PECK".into()
    } else if let Some(seed) = seed_gauge(s).filter(|_| armed == Weapon::Seed) {
        seed
    } else if let Some(speed) = armed.projectile_speed() {
        let direction = peck_session::Input {
            yaw: s.own.yaw,
            pitch: s.own.pitch,
            ..Default::default()
        }
        .direction();
        let launch = (s.own.vel + direction * speed).length();
        format!("SHOT  {launch:.0} m/s")
    } else if armed == peck_session::Weapon::Zap {
        format!(
            "CHARGE  {:.1} s",
            f32::from(peck_session::Balance::at(s.version).charge_ticks(s.own.laser_power())) / 60.
        )
    } else if s.own.kit.foot_ticks > 0 {
        "ON FOOT".into()
    } else if s.breakaway.is_some() {
        // Breakaway below a trot: nothing fires.
        "RUN TO FIRE".into()
    } else {
        format!("LASER  {} DMG", s.own.laser_damage())
    };
    // One number: the damage a hit lands now, in the colour of your band
    // under speed kills, where it grows with speed.
    let power_shade = if speed_hits(s) && band != peck_session::SpeedBand::Walk {
        band_shade(band)
    } else {
        ORANGE
    };
    p.text(94., h - 82., 13., &power, power_shade, true);
    p.text(
        31.,
        h - 69.,
        36.,
        &format!("{:.1}", s.own.speed()),
        PAPER,
        true,
    );
    p.text(112., h - 52., 13., "m/s", PAPER, false);
    // The ground underfoot, when it drives differently (v69): mud, ice...
    let surface = peck_session::Surface::under(s.arena.map, s.own.pos, s.version);
    if ground && s.own.grounded && surface != peck_session::Surface::Firm {
        let shade = match surface {
            peck_session::Surface::Slick => Color32::from_rgb(150, 215, 250),
            peck_session::Surface::Mud | peck_session::Surface::Soft => ORANGE,
            _ => MINT,
        };
        p.text(
            134.,
            h - 69.,
            13.,
            &surface.name().to_uppercase(),
            shade,
            true,
        );
    }
    // Run forward latched (a toggle or Cruise, Accessibility).
    if cruise && s.own.kit.foot_ticks == 0 {
        let tag = p.rect(140., h - 54., 48., 16.);
        p.ui.painter().rect_filled(tag, 2., MINT);
        p.text_mid(145., h - 46., 12., "CRUISE", INK, true);
    }
    // The slipstream (v58): riding a rival's wake lifts your top speed.
    if crate::rider_cues::drafting(s) {
        let pulse = 0.8 + 0.2 * (s.tick as f32 * 0.3).sin();
        let chip = p.rect(20., h - 114., 120., 22.);
        p.ui.painter()
            .rect_filled(chip, 3., MINT.gamma_multiply(pulse));
        p.text(30., h - 111., 15., "SLIPSTREAM", INK, true);
    }
    if s.own.kit.foot_ticks == 0 {
        let rail = p.rect(31., h - 32., 127., 5.);
        p.ui.painter().rect_filled(rail, 1., Color32::from_gray(77));
        let speed = s.own.speed();
        use peck_session::SpeedBand;
        for (low, high, shade) in [
            (0., SpeedBand::TROT, PAPER),
            (
                SpeedBand::TROT,
                SpeedBand::GALLOP,
                band_shade(SpeedBand::Trot),
            ),
            (
                SpeedBand::GALLOP,
                SpeedBand::REDLINE,
                band_shade(SpeedBand::Gallop),
            ),
            (
                SpeedBand::REDLINE,
                peck_session::MAX_RIDE_SPEED,
                band_shade(SpeedBand::Redline),
            ),
        ] {
            if speed > low {
                let start = rail.left() + rail.width() * low / peck_session::MAX_RIDE_SPEED;
                let end =
                    rail.left() + rail.width() * speed.min(high) / peck_session::MAX_RIDE_SPEED;
                p.ui.painter().rect_filled(
                    Rect::from_min_max(pos2(start, rail.top()), pos2(end, rail.bottom())),
                    0.,
                    shade,
                );
            }
        }
    }
}

/// Whether the charge is at full power: a second after the head went down.
pub(super) fn charge_full(ctx: &egui::Context, s: &Snapshot) -> bool {
    let id = egui::Id::new(("charging since", s.id));
    let since = ctx.data_mut(|data| {
        let since = data.get_temp::<(u32, u32)>(id);
        // A gap or a rewind starts the count afresh.
        let start = since
            .filter(|&(_, seen)| s.tick >= seen && s.tick - seen <= 12)
            .map_or(s.tick, |(start, _)| start);
        data.insert_temp(id, (start, s.tick));
        start
    });
    s.tick - since >= u32::from(peck_session::CHARGE_FULL_TICKS - peck_session::CHARGE_DOWN_TICKS)
}

/// The tunnel a charging rider sees: the edges of the view close in. Softer
/// with reduced motion.
pub(super) fn tunnel(painter: &egui::Painter, screen: Rect, calm: bool) {
    let edge = Color32::from_rgba_unmultiplied(12, 6, 4, if calm { 110 } else { 185 });
    let inner = screen.shrink2(screen.size() * if calm { 0.14 } else { 0.24 });
    let corners = |r: Rect| {
        [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
        ]
    };
    let mut mesh = egui::Mesh::default();
    for (outer, inside) in corners(screen).into_iter().zip(corners(inner)) {
        mesh.colored_vertex(outer, edge);
        mesh.colored_vertex(inside, Color32::TRANSPARENT);
    }
    for i in 0..4_u32 {
        let (a, b) = (i * 2, (i + 1) % 4 * 2);
        mesh.add_triangle(a, b, a + 1);
        mesh.add_triangle(b, b + 1, a + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The joust (v48): riding fast enough at a mounted rival close ahead with
/// the beak still up, so the HUD reminds the rider to lower it.
pub(super) fn lower_the_beak(s: &Snapshot) -> bool {
    // From v58 the joust is on under kills too, where it kills at a gallop.
    let joust_rules = s.twists.joust_at(s.version) && !s.practice;
    let joust_from = if s.twists.joust_kills(s.version) {
        peck_session::JOUST_KILL_SPEED
    } else {
        peck_session::SpeedBand::TROT + 2.
    };
    if !joust_rules || s.couched || s.own.kit.foot_ticks != 0 || s.own.speed() < joust_from {
        return false;
    }
    let (x, z) = (f32::from(s.own.yaw) / 10430.378).sin_cos();
    let nose = glam::Vec3::new(x, 0., z);
    s.others.iter().any(|o| {
        let gap = (o.position() - s.own.pos).with_y(0.);
        o.mounted
            && o.hp > 0
            && !o.motion.shielded()
            && !s.allies.contains(&o.id)
            && gap.length() < 25.
            && nose.dot(gap.normalize_or_zero()) > 0.85
            && !s.arena.map.occluded(
                s.own.eye(),
                o.position() + glam::Vec3::Y * o.motion.eye_height(o.mounted),
            )
    })
}

/// Pinned head-on against a wall: under run to fire a stopped rider can't
/// shoot, so say how to get out. Holding back (`back_key`) reverses the bird.
pub(super) fn wall_wedge_notice(wedged: bool, back_key: &str) -> Option<String> {
    wedged.then(|| format!("{back_key} · Back off the wall"))
}

/// The feed's record of the death frame `s` shows: the latest naming the
/// rider, from about when they went down.
pub(super) fn death_record<'k>(
    kills: &'k [KillRecord],
    s: &Snapshot,
    tally: &hurt::Tally,
) -> Option<&'k KillRecord> {
    let down = tally.down_at.unwrap_or(s.tick);
    kills
        .iter()
        .rev()
        // An obstacle's record names no rival: the card words that itself.
        .find(|r| r.victim == s.id && r.tick <= s.tick && r.tick + 30 >= down && !r.by_obstacle())
}

/// What the arena did to the rider of frame `s`, in the words of the
/// obstacle that was nearest when it struck: "Flattened by a boulder".
pub(super) fn obstacle_verdict(s: &Snapshot) -> &'static str {
    s.arena
        .map
        .movers()
        .iter()
        .map(|m| (m.pose(s.own.hurt_tick, 0.).pos.distance(s.own.pos), m.kind))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or("Struck by the arena", |(_, kind)| kind.verdict())
}

/// The "eliminated by" header's line: who, and the weapon in the recap
/// card's words ([`hurt::death_weapon`]).
pub(super) fn death_cause(
    s: &Snapshot,
    record: Option<&KillRecord>,
    scores: &[ScoreEntry],
) -> String {
    let weapon = hurt::death_weapon(record, s.own.hit_by);
    if record.is_none() && s.own.hit_by == peck_session::Weapon::Hazard {
        return obstacle_verdict(s).to_owned();
    }
    match s
        .own
        .attacker_rider
        .map(usize::from)
        .filter(|&r| r < crate::garage::COUNCIL.len())
    {
        Some(rider) => match s.eliminated_by {
            Some(id) => format!("{}  ·  {weapon}", race_name(scores, id, rider)),
            None => format!("Rival {}  ·  {weapon}", crate::garage::COUNCIL[rider].name),
        },
        None => format!("Eliminated by {weapon}"),
    }
}

/// The death recap's lines for frame `s`, down: the killer, their weapon,
/// speed and range; your speed; the damage of the last 3 s by who dealt it;
/// and one tip.
pub(super) fn recap_of(
    s: &Snapshot,
    record: Option<&KillRecord>,
    roster: &[ScoreEntry],
    tally: &hurt::Tally,
) -> hurt::Recap {
    let council = &crate::garage::COUNCIL;
    let killer_character = record
        .map(|r| r.killer_rider)
        .or(s.own.attacker_rider)
        .map(usize::from)
        .filter(|&c| c < council.len());
    let killer_id = record.map(|r| r.killer).or(s.eliminated_by);
    let killer = match (killer_id, killer_character) {
        (Some(id), Some(c)) => race_name(roster, id, c).into_owned(),
        (None, Some(c)) => council[c].name.to_string(),
        _ => "The arena".to_owned(),
    };
    // Each row by the rider who dealt it: two riders may share a character.
    let name = |source: &hurt::Source| match (
        source
            .attacker
            .map(usize::from)
            .filter(|&c| c < council.len()),
        source.attacker_id,
    ) {
        (Some(_), Some(id)) if Some(id) == killer_id => killer.clone(),
        (Some(c), Some(id)) => race_name(roster, id, c).into_owned(),
        (Some(c), None) if Some(c) == killer_character => killer.clone(),
        (Some(c), None) => council[c].name.to_string(),
        (None, _) => "Splash or fall".to_owned(),
    };
    let sources = tally.sources();
    hurt::recap(
        &killer,
        record,
        s.own.hit_by,
        tally.speed,
        s.breakaway.is_some(),
        &sources,
        name,
    )
}

/// Keep frame `s`'s death (the rider is down) as local player `player`'s
/// last death, for the card after the respawn, Tab and Pause.
pub(super) fn keep_death(
    ctx: &egui::Context,
    player: usize,
    s: &Snapshot,
    record: Option<&KillRecord>,
    cause: &str,
    recap: hurt::Recap,
    tally: &hurt::Tally,
) {
    let tick = record.map(|r| r.tick).or(tally.down_at).unwrap_or(s.tick);
    hurt::remember_death(
        ctx,
        player,
        hurt::LastDeath {
            id: s.id,
            tick,
            cause: cause.to_owned(),
            recap,
            respawn: None,
            fired: false,
        },
    );
}

/// A recap's first line cut to `width` panel units by shortening the
/// killer's name, so that a long one does not cost their speed and range.
fn name_first(p: &Panel<'_>, how: &str, size: f32, width: f32) -> String {
    let (name, rest) = how.split_at(how.find("  ·  ").unwrap_or(how.len()));
    let font = fonts::proportional(size * p.scale);
    let wide = |line: &str| {
        p.ui.painter()
            .layout_no_wrap(line.to_owned(), font.clone(), PAPER)
            .size()
            .x
    };
    let mut line = how.to_owned();
    let mut kept = name.chars().count();
    while !rest.is_empty() && kept > 3 && wide(&line) > width * p.scale {
        kept -= 1;
        let short: String = name.chars().take(kept).collect();
        line = format!("{}…{rest}", short.trim_end());
    }
    line
}

/// The death recap card under the "eliminated by" panel, its top left at
/// `(x, y)`: the killer, their weapon, speed and range; your speed; the
/// damage of the last 3 s by who dealt it; and one tip. `player` is the
/// local player (0 the main one) it is for. Returns its rect.
pub(super) fn death_recap(
    p: &Panel<'_>,
    (x, y): (f32, f32),
    recap: &hurt::Recap,
    player: usize,
    reading: f32,
) -> Rect {
    const W: f32 = 300.;
    // Larger match HUD sets this reading card at the menu text size: wider
    // about the panel's centre, and its lines further apart.
    let k = reading;
    let outer = fonts::factor();
    fonts::set(k);
    let wide = W * k;
    let x = x - (wide - W) * 0.5;
    let rows = recap.sources.len() as f32;
    let h = 8. + 40. * k + if rows > 0. { 17. * k * (1. + rows) } else { 0. } + 4. + 18. * k + 8.;
    let rect = p.rect(x, y, wide, h);
    HudLoad::panel(p.ui.ctx(), rect);
    p.ui.painter()
        .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
    let inner = wide - 24.;
    let mut at = y + 8.;
    p.fit_text(
        x + 12.,
        at,
        15.,
        (&name_first(p, &recap.how, 15., inner), ""),
        ORANGE,
        false,
        inner,
    );
    at += 20. * k;
    p.fit_text(x + 12., at, 15., (&recap.you, ""), PAPER, false, inner);
    at += 20. * k;
    if !recap.sources.is_empty() {
        p.text(x + 12., at, 13., "Damage in the last 3 s", MINT, false);
        at += 17. * k;
        for row in &recap.sources {
            p.fit_text(x + 12., at, 14., (row, ""), PAPER, false, inner);
            at += 17. * k;
        }
    }
    at += 4.;
    p.fit_text(x + 12., at, 14., (recap.tip, ""), MINT, false, inner);
    fonts::set(outer);
    let mut said = format!("{}. {}.", recap.how, recap.you);
    for row in &recap.sources {
        said.push_str(&format!(" {row}."));
    }
    said.push(' ');
    said.push_str(recap.tip);
    p.accessible_label(rect, egui::Id::new(("death recap", player)), &said);
    rect
}

/// "Last death" beside the Tab standings, in a view `w` panel units wide:
/// its top at `top` in the left column, clear of the board (centred, 314
/// wide) and the centre lane. At the menu text size under Larger match HUD,
/// as the riding HUD's reading cards are.
fn tab_last_death(
    p: &Panel<'_>,
    (w, top): (f32, f32),
    last: &hurt::LastDeath,
    reading: f32,
) -> Rect {
    let outer = fonts::factor();
    fonts::set(reading);
    let width = (314. * reading.max(1.)).min(w * 0.5 - 157. - 40.);
    let id = egui::Id::new("tab last death");
    let rect = last_death_panel(p, (20., top, width), last, id);
    fonts::set(outer);
    rect
}

/// The compact recap's height at reading factor `k`, in panel units.
fn after_death_height(k: f32) -> f32 {
    8. + 19. * k + 18. * k + 6.
}

/// The compact recap after a respawn, `w` wide with its top left at
/// `(x, y)`: how you went down and the tip, at `opacity`. Returns its rect.
pub(super) fn after_death_card(
    p: &Panel<'_>,
    (x, y, w): (f32, f32, f32),
    last: &hurt::LastDeath,
    opacity: f32,
    player: usize,
    reading: f32,
) -> Rect {
    let k = reading;
    let outer = fonts::factor();
    fonts::set(k);
    let rect = p.rect(x, y, w, after_death_height(k));
    HudLoad::panel(p.ui.ctx(), rect);
    p.ui.painter().rect_filled(
        rect,
        2.,
        Color32::from_rgba_unmultiplied(20, 30, 35, 224).gamma_multiply(opacity),
    );
    let inner = w - 24.;
    let (how, tip) = (&last.recap.how, last.recap.tip);
    let ink = |c: Color32| c.gamma_multiply(opacity);
    p.fit_text(
        x + 12.,
        y + 7.,
        14.,
        (&name_first(p, how, 14., inner), ""),
        ink(ORANGE),
        false,
        inner,
    );
    let at = y + 7. + 19. * k;
    p.fit_text(x + 12., at, 13., (tip, ""), ink(MINT), false, inner);
    fonts::set(outer);
    let id = egui::Id::new(("last death card", player));
    p.accessible_label(rect, id, &last.spoken());
    rect
}

/// [`last_death_panel`]'s lines: how you went down, your speed, the tip.
fn last_death_lines(last: &hurt::LastDeath) -> [(&str, Color32); 3] {
    [
        (&last.recap.how, ORANGE),
        (&last.recap.you, PAPER),
        (last.recap.tip, MINT),
    ]
}

/// [`last_death_panel`]'s lines laid out `w` panel units wide, each
/// wrapping onto more rows rather than cut.
fn last_death_galleys(
    p: &Panel<'_>,
    last: &hurt::LastDeath,
    w: f32,
) -> Vec<std::sync::Arc<egui::Galley>> {
    let font = fonts::proportional(14. * p.scale);
    last_death_lines(last)
        .into_iter()
        .map(|(line, color)| {
            p.ui.painter()
                .layout(line.to_owned(), font.clone(), color, (w - 24.) * p.scale)
        })
        .collect()
}

/// [`last_death_panel`]'s height `w` wide at the current text size, in
/// panel units.
pub(super) fn last_death_panel_height(p: &Panel<'_>, last: &hurt::LastDeath, w: f32) -> f32 {
    let rows: f32 = last_death_galleys(p, last, w)
        .iter()
        .map(|g| g.size().y / p.scale + 1.)
        .sum();
    7. + p.line_below((13., true), (14., false)) + rows + 6.
}

/// "Last death" on the Tab standings and Pause: the recap card's lines, `w`
/// wide with its top left at `(x, y)`. Returns its rect.
pub(super) fn last_death_panel(
    p: &Panel<'_>,
    (x, y, w): (f32, f32, f32),
    last: &hurt::LastDeath,
    id: egui::Id,
) -> Rect {
    let rect = p.rect(x, y, w, last_death_panel_height(p, last, w));
    HudLoad::panel(p.ui.ctx(), rect);
    p.ui.painter()
        .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
    let mut at = y + 7.;
    p.text_in((x + 12., at, w - 24.), 13., "LAST DEATH", MINT, true);
    at += p.line_below((13., true), (14., false));
    for galley in last_death_galleys(p, last, w) {
        let h = galley.size().y / p.scale;
        p.ui.painter().galley(p.xy(x + 12., at), galley, PAPER);
        at += h + 1.;
    }
    p.accessible_label(rect, id, &last.spoken());
    rect
}

#[cfg(test)]
mod wall_wedge_tests {
    #[test]
    fn a_wedged_rider_is_told_which_key_backs_off() {
        assert_eq!(
            super::wall_wedge_notice(true, "S").as_deref(),
            Some("S · Back off the wall")
        );
        assert_eq!(super::wall_wedge_notice(false, "S"), None);
    }
}

/// The gauge's one damage number for `weapon`: what a hit lands now, from
/// the rules' own [`peck_session::shot_damage`] (speed-scaled under speed
/// kills). Under Breakaway, Laser Eyes read per second, since a gallop's
/// beam lands many small hits where a trot lands fewer big ones. `None`
/// when nothing fires now or the weapon is not one direct hit.
/// A Bag of Seed (rules v70) in hand: the blasts left in the beak and the
/// mouthfuls still in the bag, or the refill still to wait.
pub(super) fn seed_gauge(s: &Snapshot) -> Option<String> {
    let mouth = peck_session::SeedMouth::held(&s.own, s.tick, s.version)?;
    Some(if mouth.refill > 0 {
        format!(
            "REFILL  {:.1} s",
            f32::from(mouth.refill) / peck_session::HZ as f32
        )
    } else {
        format!("BEAK {}  BAG {}", mouth.blasts, mouth.mouthfuls)
    })
}

pub(super) fn gauge_damage(s: &Snapshot, weapon: Weapon) -> Option<String> {
    use peck_session::LaserTier;
    if s.own.kit.foot_ticks > 0 {
        return None;
    }
    let tier = match s.breakaway {
        None => LaserTier::Classic,
        Some(b) => match LaserTier::at(s.own.speed()) {
            _ if b.beam => LaserTier::Beam,
            LaserTier::Blink if s.version >= peck_session::ARMED_VERSION => LaserTier::Cold,
            tier => tier,
        },
    };
    // Too slow for the laser there is nothing to quote for it.
    if weapon == Weapon::Laser && tier == LaserTier::Cold {
        return None;
    }
    let (damage, refire) =
        peck_session::shot_damage(s.version, &s.own, weapon, tier, speed_hits(s))?;
    match (weapon, tier) {
        (Weapon::Laser, LaserTier::Classic) => Some(format!("LASER  {damage} DMG")),
        (Weapon::Laser, _) => Some(format!(
            "LASER  {:.0} DMG/s",
            f32::from(damage) * peck_session::HZ as f32 / f32::from(refire)
        )),
        (Weapon::Peck, _) => Some(format!("PECK  {damage} DMG")),
        _ => None,
    }
}

#[cfg(test)]
mod gauge_tests {
    use super::*;
    use peck_session::{ArenaId, Game, Rules, Twists};

    /// The gauge's number is the rules' damage at ten sampled speeds, laser
    /// and peck, and it never prints a separate multiplier.
    #[test]
    fn the_gauge_reads_the_damage_a_hit_lands() {
        let mut s = Game::new(
            Rules {
                map: ArenaId::Coop,
                bots: 1,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            4,
        )
        .snapshot(1001)
        .unwrap();
        assert!(s.breakaway.is_some() && speed_hits(&s));
        for speed in [4., 9.9, 10., 13.5, 16., 19.9, 20., 24., 30., 34.] {
            s.own.vel = glam::Vec3::Z * speed;
            if let Some(b) = s.breakaway.as_mut() {
                b.beam = speed >= peck_session::BEAM_SPEED;
            }
            let laser = gauge_damage(&s, Weapon::Laser);
            let peck = gauge_damage(&s, Weapon::Peck);
            if speed < peck_session::SpeedBand::TROT {
                assert_eq!((laser, peck), (None, None), "{speed} m/s: run to fire");
                continue;
            }
            // One steady beam (v69): a faint bite at a trot, 7 at the redline.
            let raw = (1. + 8. * peck_session::beam_strength(speed)).round() as i16;
            let (beam, refire) = ((raw * 4 + 2) / 5, peck_session::BEAM_REFIRE);
            let per_second = f32::from(beam) * 60. / f32::from(refire);
            assert_eq!(laser.unwrap(), format!("LASER  {per_second:.0} DMG/s"));
            let pecked =
                (f32::from(peck_session::PECK_DAMAGE) * peck_session::hit_scale(speed)).round();
            assert_eq!(peck.unwrap(), format!("PECK  {pecked} DMG"));
        }
    }

    /// A Bag of Seed (v70) shows the beak, the bag and the refill.
    #[test]
    fn the_gauge_counts_the_beak_the_bag_and_the_refill() {
        let mut s = Game::new(
            Rules {
                bots: 1,
                ..Rules::default()
            },
            4,
        )
        .snapshot(1001)
        .unwrap();
        s.tick = 1000;
        s.own.kit.slots[0] = peck_session::Slot {
            weapon: Weapon::Seed,
            ammo: 12,
        };
        s.own.kit.selected = 1;
        assert_eq!(seed_gauge(&s).as_deref(), Some("BEAK 4  BAG 2"));
        s.own.kit.slots[0].ammo = 10;
        s.own.kit.last_weapon = Weapon::Seed;
        s.own.shot = 990;
        assert_eq!(seed_gauge(&s).as_deref(), Some("BEAK 2  BAG 2"));
        // The fourth blast just now: head back for the next mouthful.
        s.own.kit.slots[0].ammo = 8;
        s.own.shot = 1000 - 18;
        assert_eq!(seed_gauge(&s).as_deref(), Some("REFILL  1.2 s"));
        s.own.shot = 1000 - 90;
        assert_eq!(seed_gauge(&s).as_deref(), Some("BEAK 4  BAG 1"));
        // Older rules have no mouthfuls to count.
        s.version = peck_session::BRAWL_VERSION - 1;
        assert_eq!(seed_gauge(&s), None);
    }
}

/// A lowered beak coming at you: a gold arc round the sight on the side it
/// comes from, with the rider's distance, and gold brackets on the rider
/// when they are on screen. Steady under Reduce combat flashes, else it
/// pulses.
#[allow(clippy::too_many_arguments)]
/// Where round the crosshair a joust warning's arc sits, radians clockwise
/// from straight up, for a view looking along `camera_yaw`: on the side of
/// the screen the rider is on.
pub(crate) fn joust_arc_angle(threat: &crate::rider_cues::JoustThreat, camera_yaw: i16) -> f32 {
    let bearing = (threat.from.x.atan2(threat.from.z) * 10430.378) as i32 as i16;
    f32::from(bearing.wrapping_sub(camera_yaw)) * std::f32::consts::PI / 32768.
}

pub(super) fn joust_warning(
    painter: &egui::Painter,
    screen: Rect,
    scale: f32,
    threat: &crate::rider_cues::JoustThreat,
    camera_yaw: i16,
    project: &dyn Fn(glam::Vec3) -> Option<Pos2>,
    tick: u32,
    calm: bool,
) {
    let gold = run_hud::CROWN_GOLD;
    // Lined up with the beak still up: a thinner, steady arc. Beak down: full
    // gold, pulsing unless combat flashes are reduced.
    let glow = if !threat.down {
        0.7
    } else if calm {
        1.
    } else {
        0.75 + 0.25 * (tick as f32 * 0.5).sin()
    };
    let centre = screen.center();
    let angle = joust_arc_angle(threat, camera_yaw);
    let radius = 128. * scale;
    let half = 32_f32.to_radians();
    let points: Vec<Pos2> = (0..=12)
        .map(|k| {
            let a = angle - half + 2. * half * k as f32 / 12.;
            centre + vec2(a.sin(), -a.cos()) * radius
        })
        .collect();
    let weight = if threat.down { 8. } else { 4.5 };
    for (width, colour) in [(weight + 5., INK), (weight, gold.gamma_multiply(glow))] {
        painter.add(egui::Shape::line(
            points.clone(),
            Stroke::new(width * scale, colour),
        ));
    }
    let out = vec2(angle.sin(), -angle.cos());
    let across = vec2(-out.y, out.x);
    let base = centre + out * (radius + 5. * scale);
    painter.add(egui::Shape::convex_polygon(
        vec![
            base + across * 11. * scale,
            base + out * 14. * scale,
            base - across * 11. * scale,
        ],
        gold,
        Stroke::new(2. * scale, INK),
    ));
    // The plate names the joust once the beak is down; a rival only lined
    // up gets the quiet arc alone.
    if threat.down {
        let text = painter.layout_no_wrap(
            format!("JOUST  {:.0} m", threat.distance),
            FontId::new(15. * scale, FontFamily::Name("Display".into())),
            INK,
        );
        let plate = Rect::from_center_size(
            centre + out * (radius + 34. * scale),
            text.size() + vec2(14., 5.) * scale,
        );
        let plate =
            plate.translate(screen.shrink(8. * scale).clamp(plate.center()) - plate.center());
        painter.rect_filled(plate, 3., gold.gamma_multiply(glow));
        painter.galley(plate.center() - text.size() * 0.5, text, INK);
    }
    // Gold brackets on a rider with the beak down, corner by corner.
    if threat.down
        && let (Some(foot), Some(head)) =
            (project(threat.at), project(threat.at + glam::Vec3::Y * 2.7))
        && screen.contains(foot)
    {
        let tall = (foot.y - head.y).abs().max(18. * scale);
        let frame = Rect::from_center_size(
            pos2(foot.x, (foot.y + head.y) * 0.5),
            vec2(tall * 0.9, tall * 1.1),
        );
        let arm = (frame.width() * 0.28).max(6. * scale);
        let stroke = Stroke::new(3. * scale, gold.gamma_multiply(glow));
        for (corner, dx, dy) in [
            (frame.left_top(), 1., 1.),
            (frame.right_top(), -1., 1.),
            (frame.left_bottom(), 1., -1.),
            (frame.right_bottom(), -1., -1.),
        ] {
            painter.line_segment([corner, corner + vec2(arm * dx, 0.)], stroke);
            painter.line_segment([corner, corner + vec2(0., arm * dy)], stroke);
        }
    }
}

/// The cues that want the lane round the sight, highest first (round 20).
/// Only the holder draws there. A lower cue yields: the joust's plate moves
/// to the side slot, TURN IN leaves its banner to its world marker, and a
/// pickup's prompt waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CentreCue {
    /// The frag word and its banner, over the sight.
    Frag,
    /// BEAK DOWN, or the reminder to lower it.
    Joust,
    /// The Coop's TURN IN banner.
    TurnIn,
    /// A gadget's or a kit's prompt.
    Pickup,
}

/// Which of the cues that want it holds the lane round the sight.
pub(super) fn lane_holder(
    wanting: impl IntoIterator<Item = Option<CentreCue>>,
) -> Option<CentreCue> {
    wanting.into_iter().flatten().min()
}

/// Whether [`frag_moment`] draws this frame: a frag's 75 ticks, an
/// unseat's 54.
pub(super) fn frag_showing(s: &Snapshot, target_practice: bool) -> bool {
    let frag = s.last_frag.tick >= s.last_unseat;
    let tick = s.last_frag.tick.max(s.last_unseat);
    let duration = if frag { 75 } else { 54 };
    !(s.practice && !target_practice)
        && tick != 0
        && s.tick.checked_sub(tick).is_some_and(|age| age < duration)
}

/// Beside the sight, clear of its keep-out, level with it: where a cue
/// that yields the lane goes, a plate `size` big on `side` (-1 left, 1
/// right), or the other side when that one runs off `screen`.
pub(super) fn side_slot(
    screen: Rect,
    centre: Pos2,
    size: egui::Vec2,
    side: f32,
    scale: f32,
) -> Rect {
    let reach = (RETICLE_KEEP_OUT + 8.) * scale + size.x * 0.5;
    let at = |side: f32| Rect::from_center_size(centre + vec2(side * reach, 6. * scale), size);
    let rect = at(side);
    if screen.shrink(4. * scale).contains_rect(rect) {
        rect
    } else {
        at(-side)
    }
}

/// The side of the sight away from the first joust threat's arc, so the
/// side slot's plate never sits on the arc's JOUST plate: right by default.
pub(super) fn joust_side(s: &Snapshot, camera_yaw: i16) -> f32 {
    crate::rider_cues::joust_threats(s)
        .first()
        .map_or(1., |threat| {
            if joust_arc_angle(threat, camera_yaw).sin() > 0.1 {
                -1.
            } else {
                1.
            }
        })
}

/// The gold of a frag: its hit marker, its word and its banner.
pub(super) const FRAG_GOLD: Color32 = Color32::from_rgb(255, 211, 134);

/// How [`frag_moment`] draws for one view.
#[derive(Clone, Copy)]
pub(super) struct FragStyle {
    /// The range's targets: a plain TARGET DOWN, no word.
    pub target_practice: bool,
    /// Reduce combat flashes or Reduce motion: the word fades but never pops.
    pub calm: bool,
    /// A couch guest's part: the word a size down, the victim's line above
    /// it (the plates under the guest's sight stay clear), no medals, and
    /// nothing spoken.
    pub guest: bool,
}

/// The base size, in points before scaling, of the word over a frag.
pub(super) const FRAG_WORD: f32 = 40.;
/// The same for a couch guest's part.
pub(super) const GUEST_FRAG_WORD: f32 = 30.;

/// The moments after this rider scores or throws someone, round the sight:
/// every frag gets a large X on the hit and a display-font word that pops
/// in and fades, FRAG (or GALLOP KILL, REDLINE KILL at speed: one word,
/// never both), with the victim and weapon on a banner by it. An unseat
/// keeps its small mint UNSEATED banner, so a throw and a kill differ at a
/// glance. Presentation only.
pub(super) fn frag_moment(
    p: &Panel<'_>,
    screen: Rect,
    s: &Snapshot,
    (kills, roster): (&[KillRecord], &[ScoreEntry]),
    (centre, hit_centre): (Pos2, Pos2),
    style: FragStyle,
) {
    let scale = p.scale;
    let frag_tick = s.last_frag.tick;
    let frag = frag_tick >= s.last_unseat;
    let tick = frag_tick.max(s.last_unseat);
    if !frag_showing(s, style.target_practice) {
        return;
    }
    let age = s.tick - tick;
    let painter = p.ui.painter();
    if frag && age < 30 {
        // A large X on the hit, held for half a second.
        let at = if s.own.confirmed_hit <= frag_tick {
            hit_centre
        } else {
            centre
        };
        let fade = (1. - (age as f32 - 20.).max(0.) / 10.).clamp(0., 1.);
        let (inner, outer) = if style.guest { (9., 17.) } else { (12., 22.) };
        for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
            let line = [at + d * inner * scale, at + d * outer * scale];
            painter.line_segment(
                line,
                Stroke::new(5. * scale, INK.gamma_multiply(0.8 * fade)),
            );
            painter.line_segment(
                line,
                Stroke::new(3. * scale, FRAG_GOLD.gamma_multiply(fade)),
            );
        }
    }
    // Everything stacks upward from just above the X: the plates under the
    // sight (the laser's ring word, BEAK DOWN, the guest's cues) stay clear.
    let base_y = screen.center().y - 26. * scale;
    let px = |size: f32, floor: f32| (size * scale).max(floor);
    let chip = |text: String, ink: Color32, bottom: f32, fill: Color32| {
        let galley = painter.layout_no_wrap(text, fonts::proportional(px(14., 11.5)), ink);
        let size = vec2(galley.size().x + px(22., 16.), px(22., 18.)).max(vec2(87., 22.) * scale);
        let rect = Rect::from_min_size(
            pos2(screen.center().x - size.x * 0.5, bottom - size.y),
            size,
        );
        let rect = rect.translate(screen.shrink(4. * scale).clamp(rect.center()) - rect.center());
        painter.rect_filled(rect, 2., fill);
        painter.galley(rect.center() - galley.size() * 0.5, galley, ink);
        rect
    };
    if !frag || style.target_practice {
        // UNSEATED (and the range's TARGET DOWN) keep the small chip.
        let (label, ink) = if frag {
            ("TARGET DOWN", FRAG_GOLD)
        } else {
            ("UNSEATED", MINT)
        };
        let rect = chip(label.to_owned(), ink, base_y, INK);
        HudLoad::card(p.ui.ctx(), rect);
        if !style.guest && frag {
            p.announce(rect, egui::Id::new("frag banner"), label);
        }
        return;
    }
    let awards = peck_session::medals(kills, s.id);
    let (label, medals) =
        frag_banner_text(kills, &awards, s.id, frag_tick, s.last_frag.points, roster);
    let medals = if style.guest { Vec::new() } else { medals };
    // The banner's first part is the scoring word; it moves up into the
    // big word, unless a speed word takes its place.
    let (head, rest) = label.split_once("  ·  ").unwrap_or((label.as_str(), ""));
    let speed = frag_speed(kills, s.id, frag_tick).and_then(speed_word);
    let (word, shade) = match speed {
        Some(word) => (
            format!("{word} KILL"),
            band_shade(if word == "REDLINE" {
                peck_session::SpeedBand::Redline
            } else {
                peck_session::SpeedBand::Gallop
            }),
        ),
        None => (head.to_owned(), FRAG_GOLD),
    };
    let line = if speed.is_some() && head != banner_word() {
        // FRAG ×2 at a gallop: the count stays on the banner.
        format!("{head}  ·  {rest}")
    } else {
        rest.to_owned()
    };
    let pop = if style.calm {
        1.
    } else {
        1. + 0.35 * (1. - age as f32 / 10.).max(0.)
    };
    let fade = (1. - (age as f32 - 50.).max(0.) / 25.).clamp(0., 1.);
    // Bottom up: the medal strip, the victim's banner, then the word.
    let mut top = base_y;
    let mut bounds = Rect::NOTHING;
    if !medals.is_empty() {
        let galley = painter.layout_no_wrap(
            medals.join("  ·  "),
            fonts::new(px(13., 11.), FontFamily::Name("Display".into())),
            INK,
        );
        let size = galley.size() + vec2(px(14., 10.), px(5., 4.));
        let strip = Rect::from_min_size(pos2(screen.center().x - size.x * 0.5, top - size.y), size);
        painter.rect_filled(strip, 2., MINT.gamma_multiply(fade));
        painter.galley(strip.center() - galley.size() * 0.5, galley, INK);
        bounds = bounds.union(strip);
        top = strip.top() - px(4., 3.);
    }
    if !line.is_empty() {
        let rect = chip(
            line.clone(),
            FRAG_GOLD.gamma_multiply(fade),
            top,
            INK.gamma_multiply(fade),
        );
        bounds = bounds.union(rect);
        top = rect.top() - 4. * scale;
    }
    let base = if style.guest {
        GUEST_FRAG_WORD
    } else {
        FRAG_WORD
    };
    let font = FontId::new(base * pop * scale, FontFamily::Name("Display".into()));
    let at = pos2(screen.center().x, top);
    painter.text(
        at + vec2(2., 2.) * scale,
        Align2::CENTER_BOTTOM,
        &word,
        font.clone(),
        INK.gamma_multiply(0.8 * fade),
    );
    let drawn = painter.text(
        at,
        Align2::CENTER_BOTTOM,
        &word,
        font,
        shade.gamma_multiply(fade),
    );
    // The banner holds the lane: a world marker landing on it gives way.
    HudLoad::card(p.ui.ctx(), bounds.union(drawn));
    if style.guest {
        return;
    }
    let spoken = std::iter::once(word)
        .chain((!line.is_empty()).then(|| line.replace('·', ",")))
        .chain(medals)
        .collect::<Vec<_>>()
        .join(". ");
    p.announce(bounds.union(drawn), egui::Id::new("frag banner"), &spoken);
}
