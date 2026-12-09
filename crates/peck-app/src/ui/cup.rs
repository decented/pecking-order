use super::*;

pub(super) fn cup_card(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    let id = m.settings.pick();
    let def = crate::cup::def(id);
    let unlocked = m.settings.cup_unlocked(id);
    let earned = m.settings.rewards_earned();
    let unseen = m.settings.rewards_unseen();
    p.ui.painter()
        .rect_filled(p.rect(0., 0., 415., screen.height() / p.scale), 0., PAPER);
    // The programme's fixed head (the Cup tabs, its title lines and the
    // three heat cards) holds Largest text at most: at Huge its two-line
    // tabs and cards stand taller than their fixed rows.
    let page_text = fonts::factor();
    fonts::set(page_text.min(TextSize::Largest.factor()));
    for (i, short) in ["Salt Flats", "Red Rock", "Crown"].into_iter().enumerate() {
        let cup = m.settings.cup_at(i);
        let open = m.settings.cup_unlocked(i);
        let bounds = [28. + i as f32 * 122., base + 6., 113., 42.];
        let name = crate::cup::def(i).name;
        let chip_id = egui::Id::new(("cup tab", i));
        // The chip's name over its tag, the pair centred in it.
        let response = chip_response(p, bounds, chip_id, "", id == i);
        let ink = if id == i { PAPER } else { INK };
        let held = cup.tier_count(crate::cup::def(i));
        let tag = if !open {
            "LOCKED".to_owned()
        } else if held > 0 {
            crate::cup::TIERS[held - 1].to_uppercase()
        } else {
            "OPEN".to_owned()
        };
        let name_ink = p
            .line_galley(0., 19., short, ink, true, Some(f32::INFINITY))
            .mesh_bounds;
        let tag_ink = p
            .line_galley(0., 11., &tag, ink, true, Some(f32::INFINITY))
            .mesh_bounds;
        let under = p.line_below((19., true), (11., true));
        let pair = under + (tag_ink.bottom() - name_ink.top()) / p.scale;
        let top = bounds[1] + (bounds[3] - pair) * 0.5 - name_ink.top() / p.scale;
        p.text_in(
            (bounds[0] + 9., top, bounds[2] - 14.),
            19.,
            short,
            ink,
            true,
        );
        p.text(
            bounds[0] + 9.,
            top + under,
            11.,
            &tag,
            if !open {
                ORANGE
            } else if id == i {
                MINT
            } else {
                INK
            },
            true,
        );
        let description = if open {
            format!("{name}, open. {}", crate::cup::def(i).summary())
        } else {
            format!(
                "{name}, locked. Earn bronze in the {} to open it.",
                crate::cup::def(i - 1).name
            )
        };
        accessible_button(&response, &description);
        if response.clicked() {
            m.settings.ladder.pick = i as u8;
        }
    }
    let cup = m.settings.cup_at(id);
    let stage = cup.stage();
    p.text_in(
        (28., base + 56., 375.),
        14.,
        &format!("CUP {} OF 3   /   SOLO THREE-ARENA SERIES", id + 1),
        INK,
        false,
    );
    p.text(25., base + 70., 42., &def.name.to_uppercase(), INK, true);
    p.accessible_label(
        p.rect(28., base + 70., 357., 56.),
        egui::Id::new("cup programme"),
        &format!(
            "{}. Three {}-second heats. {}.",
            def.name,
            def.heat_secs,
            def.summary()
        ),
    );
    p.text(
        28.,
        base + 124.,
        17.,
        &format!("Ride for {} seconds. Every frag counts.", def.heat_secs),
        INK,
        true,
    );
    p.text_in((28., base + 149., 375.), 15., &def.bars_line(), INK, false);
    for (i, arena) in def.arenas.into_iter().enumerate() {
        let y = base + 176. + i as f32 * 70.;
        let selected = unlocked && i == stage;
        let rect = p.rect(28., y, 357., 62.);
        p.ui.painter().rect_filled(
            rect,
            2.,
            if selected {
                INK
            } else {
                Color32::from_rgb(231, 220, 194)
            },
        );
        let ink = if selected { PAPER } else { INK };
        p.text(40., y + 2., 25., arena.title(), ink, true);
        let (sub, description) = match cup.heats[i].filter(|_| unlocked) {
            Some(h) => {
                let standing = h.standing.map_or_else(|| "Finished".into(), |v| v.label());
                let frags = frag_count(h.frags);
                let speed = f32::from(h.peak_tenths) * 0.1;
                (
                    format!("{standing}    /    {frags}    /    {speed:.1} m/s"),
                    format!(
                        "{}. {standing}. {frags}. Peak speed {speed:.1} metres per second.",
                        arena.title()
                    ),
                )
            }
            None => {
                let heat = i + 1;
                let field = def.field_label(i);
                (
                    format!("Heat {heat}    /    {field}"),
                    format!("Heat {heat}, {}. {field}.", arena.title()),
                )
            }
        };
        p.accessible_label(rect, egui::Id::new(("cup heat", id, i)), &description);
        p.text(
            41.,
            y + 38.,
            15.,
            &sub,
            if selected { MINT } else { INK },
            false,
        );
    }
    fonts::set(page_text);
    // The three colourways this cup can award.
    // The heading keeps short of the first swatch.
    p.text_in((28., base + 392., 58.), 13., "REWARDS", INK, true);
    for tier in 0..3 {
        let index = id * 3 + tier;
        let reward = &crate::cup::REWARDS[index];
        let x = 92. + tier as f32 * 101.;
        let y = base + 389.;
        let held = earned >> index & 1 == 1;
        let [r, g, b] = if held {
            reward.plumage
        } else {
            [185, 176, 154]
        };
        let [tr, tg, tb] = if held { reward.tack } else { [160, 152, 132] };
        p.ui.painter()
            .rect_filled(p.rect(x, y, 16., 22.), 1., Color32::from_rgb(r, g, b));
        p.ui.painter().rect_filled(
            p.rect(x + 16., y, 8., 22.),
            1.,
            Color32::from_rgb(tr, tg, tb),
        );
        p.text(
            x + 29.,
            y + 1.,
            12.,
            if held {
                reward.name
            } else {
                crate::cup::TIERS[tier]
            },
            INK,
            held,
        );
        if unseen >> index & 1 == 1 {
            p.text(x + 29., y + 12., 9., "NEW", ORANGE, true);
        }
        p.accessible_label(
            p.rect(x, y, 99., 22.),
            egui::Id::new(("cup reward", index)),
            &if held {
                format!(
                    "{} reward, {}, earned.",
                    crate::cup::TIERS[tier],
                    reward.name
                )
            } else {
                format!(
                    "{} reward, locked. Earn {} in this Cup.",
                    crate::cup::TIERS[tier],
                    crate::cup::TIERS[tier]
                )
            },
        );
    }
    if !unlocked {
        let need = crate::cup::def(id - 1);
        p.text_in((28., base + 426., 375.), 17., "LOCKED", ORANGE, true);
        let first = format!("Earn bronze ({} frags) in the {}", need.bars[0], need.name);
        p.text_in((28., base + 447., 375.), 15., &first, INK, false);
        p.text_in(
            (28., base + 464., 375.),
            15.,
            "to open this Cup.",
            INK,
            false,
        );
        let requirement = format!("{first} to open this Cup.");
        p.announce(
            p.rect(28., base + 426., 357., 56.),
            egui::Id::new("cup locked"),
            &format!("{} is locked. {requirement}", def.name),
        );
    } else {
        if stage == 3 {
            p.text(
                28.,
                base + 424.,
                24.,
                &format!("{}   /   {}", cup.medal(def), frag_count(cup.total())),
                INK,
                true,
            );
        } else {
            let arena = peck_session::ArenaId::ALL
                .iter()
                .position(|&a| a == cup.next_map(def))
                .unwrap_or(0);
            p.text_in(
                (28., base + 424., 375.),
                17.,
                crate::cup::LINES[arena],
                INK,
                true,
            );
        }
        let summary = match cup.best {
            Some(best) => format!("Cup total  {}     /     Personal best  {best}", cup.total()),
            None if stage > 0 => {
                format!("{} cup frags    /    {}", cup.total(), cup.next_target(def))
            }
            _ => "Progress saves after each heat.".into(),
        };
        p.text_in((28., base + 458., 375.), 16., &summary, INK, false);
        let total = frag_count(cup.total());
        let progress = match (stage, cup.best) {
            (3, Some(best)) => format!(
                "Cup complete. {}. {total}. Personal best {}.",
                cup.medal(def),
                frag_count(best)
            ),
            (3, None) => format!("Cup complete. {}. {total}.", cup.medal(def)),
            (_, Some(best)) => format!(
                "Cup total {total}. Personal best {}. {}.",
                frag_count(best),
                cup.next_target(def)
            ),
            (1.., None) => format!("Cup total {total}. {}.", cup.next_target(def)),
            _ => "Progress saves after each heat.".into(),
        };
        p.announce(
            p.rect(28., base + 422., 357., 56.),
            egui::Id::new("cup progress"),
            &progress,
        );
    }
    // The career line opens the service record.
    let record = if m.settings.matches > 0 {
        format!(
            "Service record   {} starts  /  {} wins  /  {} frags",
            m.settings.matches, m.settings.wins, m.settings.frags
        )
    } else {
        "Service record".to_owned()
    };
    if chip(p, [28., base + 484., 357., 26.], &record, false) {
        return Some(Choice::ServiceRecord);
    }
    if unlocked {
        let start = if stage == 3 {
            "Run a new Cup".to_owned()
        } else {
            format!(
                "Start heat {}   /   {}",
                stage + 1,
                cup.next_map(def).title()
            )
        };
        if p.primary_button(28., base + 516., 357., &start) {
            return Some(Choice::Heat);
        }
    } else {
        let rect = p.rect(28., base + 516., 357., 41.);
        p.ui.painter()
            .rect_filled(rect, 2., Color32::from_rgb(201, 189, 162));
        p.text(41., base + 520., 24., "Cup locked", INK, true);
    }
    if chip(p, [28., base + 574., 89., 34.], "Warm-up", false) {
        return Some(Choice::Practice);
    }
    if chip(p, [121., base + 574., 97., 34.], "Field guide", false) {
        return Some(Choice::FieldGuide);
    }
    if chip(p, [222., base + 574., 105., 34.], "Rider garage", false) {
        return Some(Choice::Garage);
    }
    if chip(p, [331., base + 574., 54., 34.], "Back", false) {
        return Some(Choice::Home);
    }
    None
}
