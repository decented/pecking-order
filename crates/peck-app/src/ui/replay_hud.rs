use super::*;

/// The replay viewer's HUD: transport panel, timeline, rider line, camera,
/// photo and clip controls, and the followed rider's feed and frag banner.
pub(super) fn replay_hud(
    mut p: Panel<'_>,
    screen: Rect,
    scale: f32,
    m: Menu<'_>,
) -> Option<Choice> {
    let panel = |p: &Panel, x, y, w, h| {
        let rect = p.rect(x, y, w, h);
        p.ui.painter()
            .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
        rect
    };
    use crate::viewer::Transport;
    let replay = m.replay?;
    let state = replay.state;
    let timestamp = |tick: u32, precise: bool| {
        let base = format!("{}:{:02}", tick / 3600, tick / 60 % 60);
        if !precise {
            base
        } else {
            format!("{base}.{:03}", (tick % 60) * 1000 / 60)
        }
    };
    let y = screen.height() / scale - 250.;
    let extra = if replay.interrupted { 25. } else { 0. };
    if !m.settings.replay_slim {
        panel(&p, 20., y - 74. - extra, 493., 301. + extra);
    }
    if replay.interrupted && !m.settings.replay_slim {
        p.text(
            32.,
            y - 93.,
            16.,
            "Recording interrupted · Showing saved portion",
            ORANGE,
            false,
        );
    }
    let slim = m.settings.replay_slim;
    let mut displayed_tick = replay.tick;
    let mut dragging = replay.scrubbing;
    let mut timeline_action = None;
    let mut rail = |p: &mut Panel<'_>, bounds: Rect| {
        let Some(duration) = replay.duration.filter(|end| *end > 0) else {
            return;
        };
        let span = bounds.shrink2(vec2(5. * scale, 0.));
        let rail = ReplayTimeline {
            bounds,
            span,
            duration,
            scale,
            fights: &replay.fights,
        };
        let id = egui::Id::new("replay-timeline");
        let mut press = p.ui.data(|data| data.get_temp::<FightPress>(id));
        let input = p
            .ui
            .input(|input| rail.input(&input.events, replay.tick, replay.scrubbing, &mut press));
        p.ui.data_mut(|data| {
            if let Some(press) = press {
                data.insert_temp(id, press);
            } else {
                data.remove::<FightPress>(id);
            }
        });
        if let Some(input) = input {
            timeline_action = Some(match input {
                TimelineInput::Scrub { tick, held } => {
                    displayed_tick = tick;
                    dragging = held;
                    Choice::ReplayScrub { tick, held }
                }
                TimelineInput::Fight(tick) => {
                    displayed_tick = tick;
                    dragging = false;
                    Choice::ReplayFight(tick)
                }
            });
        }
        let timeline = p.ui.interact(bounds, id, egui::Sense::hover());
        if let Some(pos) = timeline.hover_pos() {
            let tick = timeline_tick(pos, span, duration);
            let hint = if let Some((at, result)) = rail.fight_at(pos) {
                let event = match (result.frags, result.knocked_out) {
                    (0, _) => "Knockout".into(),
                    (1, false) => format!("{} scored", capitalised(wording::point(1))),
                    (count, true) => format!("Knockout and {}", frag_count(i16::from(count))),
                    (count, false) => format!("{count} frags scored"),
                };
                format!(
                    "{event}   ·   Click to watch from {}",
                    timestamp(at.saturating_sub(crate::viewer::LEAD_IN), false)
                )
            } else {
                format!("Seek to {}", timestamp(tick, true))
            };
            timeline
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint);
        }
        if dragging {
            p.ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        let track = Rect::from_center_size(span.center(), vec2(span.width(), 4. * scale));
        let head = egui::lerp(track.x_range(), displayed_tick as f32 / duration as f32);
        p.ui.painter()
            .rect_filled(track, 2., Color32::from_gray(104));
        p.ui.painter().rect_filled(
            Rect::from_min_max(track.min, pos2(head, track.bottom())),
            2.,
            MINT,
        );
        for (at, result) in &replay.fights {
            let x = rail.mark_x(*at);
            for (visible, sign, color) in [
                (result.frags > 0, -1., MINT),
                (result.knocked_out, 1., ORANGE),
            ] {
                if visible {
                    p.ui.painter().line_segment(
                        [
                            pos2(x, track.center().y + sign * 3. * scale),
                            pos2(x, track.center().y + sign * 9. * scale),
                        ],
                        Stroke::new(2. * scale, color),
                    );
                }
            }
        }
        p.ui.painter()
            .circle_filled(pos2(head, track.center().y), 5. * scale, PAPER);
    };
    let mut control;
    if slim {
        control = slim_strip(
            &mut p,
            screen,
            scale,
            m.status,
            m.from_cup,
            m.replay_from_library,
            m.frame,
            &replay,
            &mut rail,
        );
    } else {
        let bounds = p.rect(32., y - 3., 457., 26.);
        rail(&mut p, bounds);
        let precise = dragging || state != Transport::Playing;
        let elapsed = timestamp(displayed_tick, precise);
        let time = replay.duration.map_or_else(
            || elapsed.clone(),
            |d| format!("{elapsed} / {}", timestamp(d, precise)),
        );
        let status = if replay.seeking || displayed_tick != replay.tick {
            "Seeking"
        } else if dragging {
            "Scrubbing"
        } else {
            match state {
                Transport::Playing => "Replay",
                Transport::Paused => "Paused",
                Transport::Finished => "Finish",
            }
        };
        p.text(
            32.,
            y - 66.,
            20.,
            &format!("{status}   {time}"),
            PAPER,
            true,
        );
        control = None;
        for (x, forward, label) in [(289., false, "‹ Frame"), (394., true, "Frame ›")] {
            let available = if forward {
                replay.duration.is_none_or(|end| replay.tick < end)
            } else {
                replay.tick > 0
            };
            if !available {
                p.text(x + 9., y - 64., 19., label, Color32::from_gray(165), true);
            } else if chip(&mut p, [x, y - 68., 95., 28.], label, false) {
                control = Some(Choice::ReplayFrame(forward));
            }
        }
        let follow = m.frame.zip(replay.rider_number).map_or_else(
            || "Waiting for riders".to_owned(),
            |(s, number)| {
                let character = peck_session::Appearance::unpack(s.own.livery).rider;
                let name = roster::name(s.id).map_or_else(
                    || character_label(s.id, character, number.shared_character),
                    Into::into,
                );
                if replay.following_killer {
                    format!("Killer's view   ·   {name}")
                } else {
                    format!("Rider {}/{}   ·   {name}", number.index, number.count)
                }
            },
        );
        p.text(32., y - 32., 18., &follow, PAPER, true);
        if let Some(s) = m.frame {
            let condition = if s.own.dead > 0 {
                let respawn = s.tick.saturating_add(u32::from(s.own.dead));
                if s.outcome.is_some() {
                    "Eliminated".into()
                } else if let Some(finish) = replay.next_match_finish.filter(|&end| end <= respawn)
                {
                    let ticks = finish.saturating_sub(s.tick) as u8;
                    format!("Match ends in {:.1} s", countdown_seconds(ticks))
                } else if respawn <= replay.verified_through {
                    format!("Respawn in {:.1} s", countdown_seconds(s.own.dead))
                } else {
                    "Knocked out".into()
                }
            } else if m.companion.is_some_and(|bird| bird.spooked) {
                "Ostrich spooked".into()
            } else if m.companion.is_some_and(|bird| bird.returning) {
                "Ostrich returning".into()
            } else if s.own.kit.foot_ticks > 0 {
                "On foot".into()
            } else if s.spawn_shield().is_some() {
                "Back in the saddle".into()
            } else {
                "Mounted".into()
            };
            p.ui.painter().text(
                p.xy(489., y - 32.),
                Align2::RIGHT_TOP,
                condition,
                FontId::new(18. * scale, FontFamily::Name("Display".into())),
                if s.own.dead > 0 { ORANGE } else { MINT },
            );
        }
        let toggle = match state {
            Transport::Playing => "Pause",
            Transport::Paused => "Play",
            Transport::Finished => "Watch again",
        };
        if chip(&mut p, [32., y + 32., 125., 32.], toggle, false) {
            control = Some(Choice::ReplayToggle);
        }
        if replay.rider_number.is_some_and(|number| number.count > 1)
            && chip(&mut p, [165., y + 32., 139., 32.], "Next rider", false)
        {
            control = Some(Choice::ReplayNext);
        }
        let (exit, back) = if m.from_cup {
            ("Return to Cup", Choice::CupCard)
        } else if m.replay_from_library {
            ("Replays", Choice::ReplayLibrary)
        } else {
            ("Main menu", Choice::Home)
        };
        if chip(&mut p, [315., y + 32., 174., 32.], exit, false) {
            control = Some(back);
        }
        if chip(&mut p, [32., y + 72., 125., 30.], "Back 5 s", false) {
            control = Some(Choice::ReplayRewind);
        }
        if chip(
            &mut p,
            [165., y + 72., 139., 30.],
            if replay.half_speed {
                "Speed   ½×"
            } else {
                "Speed   1×"
            },
            replay.half_speed,
        ) {
            control = Some(Choice::ReplaySpeed);
        }
        if m.frame.is_none_or(|s| s.own.dead > 0) {
            let camera = if m.frame.is_some() {
                "Fallen camera"
            } else {
                "Arena camera"
            };
            p.text(324., y + 76., 19., camera, PAPER, true);
        } else if chip(
            &mut p,
            [315., y + 72., 174., 30.],
            if replay.chase {
                "Camera   Chase"
            } else if m.frame.is_some_and(|s| s.own.kit.foot_ticks > 0) {
                "Camera   First person"
            } else {
                "Camera   Saddle"
            },
            replay.chase,
        ) {
            control = Some(Choice::ReplayCamera);
        }
        for (x, width, forward, label) in [
            (32., 137., false, "Previous fight"),
            (176., 139., true, "Next fight"),
        ] {
            if let Some(tick) = replay.adjacent_fight(forward) {
                if chip(&mut p, [x, y + 112., width, 30.], label, false) {
                    control = Some(Choice::ReplayFight(tick));
                }
            } else {
                p.text(x + 9., y + 117., 18., label, Color32::from_gray(165), true);
            }
        }
        for (x, direction, color, label) in
            [(327., -1., MINT, "Frag"), (390., 1., ORANGE, "Knockout")]
        {
            let center = y + 127.;
            p.ui.painter().line_segment(
                [p.xy(x - 3., center), p.xy(x + 9., center)],
                Stroke::new(scale, Color32::from_gray(140)),
            );
            p.ui.painter().line_segment(
                [
                    p.xy(x + 3., center + 2. * direction),
                    p.xy(x + 3., center + 7. * direction),
                ],
                Stroke::new(2. * scale, color),
            );
            p.text(x + 14., y + 118., 15., label, PAPER, false);
        }
        if m.frame.is_some() && chip(&mut p, [32., y + 152., 157., 30.], "Photo mode   P", false) {
            control = Some(Choice::ReplayPhoto);
        }
        // Killer's view: a knockout's lead-in seen from the eliminator's saddle.
        if chip(
            &mut p,
            [362., y + 152., 127., 30.],
            "Killer's view",
            replay.killer_view,
        ) {
            control = Some(Choice::ReplayKillerView);
        }
        // Photo and clip outcomes, and replay errors.
        if !m.status.is_empty() {
            let top = y - 104. - extra;
            p.text(32., top, 16., m.status, PAPER, false);
            p.announce(
                p.rect(32., top, 460., 22.),
                egui::Id::new("replay status"),
                m.status,
            );
        }
        if let Some(done) = replay.exporting {
            let label = format!("Saving clip   {:.0}%", done * 100.);
            p.text(206., y + 157., 18., &label, MINT, true);
        } else if m.frame.is_some()
            && chip(&mut p, [197., y + 152., 157., 30.], "Save clip   C", false)
        {
            control = Some(Choice::ReplayClip);
        }
        if chip(
            &mut p,
            [32., y + 186., 457., 30.],
            "Slim controls   H",
            false,
        ) {
            control = Some(Choice::ReplayPanel);
        }
    }
    // Team Frag recordings carry the same score line as the live HUD.
    let rows = if m.scores.is_empty() {
        m.roster
    } else {
        m.scores
    };
    if team_target(rows).is_some() {
        let (mint, copper) = team_totals(rows.iter().copied());
        panel(&p, 20., 17., 282., 54.);
        team_score_line(&p, 31., 26., 25., mint, copper);
        p.accessible_label(
            p.rect(31., 25., 250., 38.),
            egui::Id::new("replay team score"),
            &format!("Mint {mint}, Copper {copper}"),
        );
    }
    // The feed and frag banner from the followed rider's point of view.
    if let Some(s) = m.frame.filter(|s| !s.practice) {
        let awards = peck_session::medals(m.kills, s.id);
        let w = screen.width() / scale;
        let feed = kill_feed(&p, w - 20., 20., s.tick, s.id, m.kills, m.roster, &awards);
        if let Some(cake) = &s.cake {
            let top = if feed.is_finite() {
                (feed.bottom() - screen.top()) / scale + 6.
            } else {
                20.
            };
            cake_hud::feed(&p, w - 20., top, s.tick, cake, m.roster);
        }
        let frag_tick = s.last_frag.tick;
        if frag_tick > 0
            && let Some(age) = s.tick.checked_sub(frag_tick)
            && age < 75
        {
            let (label, medals) = frag_banner_text(
                m.kills,
                &awards,
                s.id,
                frag_tick,
                s.last_frag.points,
                m.roster,
            );
            banner_box(
                &p,
                screen.center() + vec2(0., 35. * scale),
                label,
                Color32::from_rgb(255, 211, 134),
                &medals,
                false,
            );
        }
    }
    return timeline_action.or(control);
}

/// The replay controls folded into one strip along the bottom: play or pause,
/// back, the timeline and clock, the camera, the full panel and the way out.
#[allow(clippy::too_many_arguments)]
fn slim_strip(
    p: &mut Panel<'_>,
    screen: Rect,
    scale: f32,
    status: &str,
    from_cup: bool,
    from_library: bool,
    frame: Option<&Snapshot>,
    replay: &crate::viewer::Controls,
    rail: &mut impl FnMut(&mut Panel<'_>, Rect),
) -> Option<Choice> {
    use crate::viewer::Transport;
    let y = screen.height() / scale - 60.;
    // A 4:3 or 5:4 window is narrower than the strip: the timeline gives way.
    let short = (948. - screen.width() / scale).max(0.);
    let back_plate = p.rect(20., y, 928. - short, 40.);
    p.ui.painter().rect_filled(
        back_plate,
        2.,
        Color32::from_rgba_unmultiplied(20, 30, 35, 224),
    );
    let mut control = None;
    let toggle = match replay.state {
        Transport::Playing => "Pause",
        Transport::Paused => "Play",
        Transport::Finished => "Again",
    };
    if chip(p, [26., y + 5., 84., 30.], toggle, false) {
        control = Some(Choice::ReplayToggle);
    }
    if chip(p, [116., y + 5., 90., 30.], "Back 5 s", false) {
        control = Some(Choice::ReplayRewind);
    }
    rail(p, p.rect(214., y + 7., 232. - short, 26.));
    let clock = |tick: u32| format!("{}:{:02}", tick / 3600, tick / 60 % 60);
    let time = replay.duration.map_or_else(
        || clock(replay.tick),
        |end| format!("{} / {}", clock(replay.tick), clock(end)),
    );
    p.text(454. - short, y + 11., 15., &time, PAPER, true);
    if frame.is_none_or(|s| s.own.dead > 0) {
        let camera = if frame.is_some() {
            "Fallen camera"
        } else {
            "Arena camera"
        };
        p.text(578. - short, y + 11., 16., camera, PAPER, true);
    } else {
        let camera = if replay.chase {
            "Chase view"
        } else if frame.is_some_and(|s| s.own.kit.foot_ticks > 0) {
            "Foot view"
        } else {
            "Saddle view"
        };
        if chip(p, [574. - short, y + 5., 130., 30.], camera, replay.chase) {
            control = Some(Choice::ReplayCamera);
        }
    }
    if chip(p, [710. - short, y + 5., 100., 30.], "Expand   H", false) {
        control = Some(Choice::ReplayPanel);
    }
    let (exit, back) = if from_cup {
        ("Cup", Choice::CupCard)
    } else if from_library {
        ("Replays", Choice::ReplayLibrary)
    } else {
        ("Menu", Choice::Home)
    };
    if chip(p, [816. - short, y + 5., 126., 30.], exit, false) {
        control = Some(back);
    }
    let note = replay.exporting.map_or_else(
        || status.to_owned(),
        |done| format!("Saving clip   {:.0}%", done * 100.),
    );
    if !note.is_empty() {
        p.text(32., y - 24., 16., &note, PAPER, false);
    }
    control
}
