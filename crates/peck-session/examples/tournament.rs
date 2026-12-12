//! Run the normal authority and bot brains to match completion, measuring their weapon choices.
use peck_session::{authority::*, *};

fn options(mut args: impl Iterator<Item = String>) -> Result<(&'static str, Twists, bool)> {
    let mut profile = ("standard", Twists::STANDARD);
    let mut quick = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--quick" => quick = true,
            "--rules" => {
                profile = match args.next().as_deref() {
                    Some("standard") => ("standard", Twists::STANDARD),
                    Some("classic") => ("classic", Twists(0)),
                    _ => return Err("choose standard or classic for --rules".into()),
                };
            }
            _ => return Err("usage: tournament [--rules standard|classic] [--quick]".into()),
        }
    }
    Ok((profile.0, profile.1, quick))
}

fn play(rules: Rules, seed: u64) -> Result<Game> {
    let mut game = Game::new(rules, seed);
    let frame = game
        .broadcast_frame(1001)
        .ok_or("missing tournament rider")?;
    if frame.version != VERSION || frame.twists != rules.twists || game.seed() != seed {
        return Err("tournament authority does not match the selected rules and seed".into());
    }
    while game.outcome().is_none() && game.tick_no <= MATCH_TICKS {
        game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ)?)?;
    }
    if game.outcome().is_none() {
        return Err("match did not end".into());
    }
    Ok(game)
}

fn main() -> Result<()> {
    let (profile, twists, quick) = options(std::env::args().skip(1))?;
    let limit = if quick { 1 } else { usize::MAX };
    let mut grand = [0u32; 6];
    let cases = [4, 8].into_iter().flat_map(|seats| {
        ArenaId::ALL
            .into_iter()
            .zip([19, 142, 318, 77])
            .map(move |(map, seed)| (seats, map, seed))
    });
    for (seats, map, seed) in cases.take(limit) {
        println!(
            "tournament profile={profile} rules_version={VERSION} twists={} seed={seed} edition=headless adapter=none arena={map:?} seats={seats}",
            twists.0,
        );
        let g = play(
            Rules {
                map,
                bots: seats,
                seats,
                twists,
                ..Rules::default()
            },
            seed,
        )?;
        println!(
            "ticks {} winner {:?} kills [laser, egg, seed, zap, peck, sling] {:?}",
            g.tick_no,
            g.outcome(),
            g.kills
        );
        println!("shots {:?}, pickups {:?}", g.shots, g.pickups);
        for (total, n) in grand.iter_mut().zip(g.kills) {
            *total += n;
        }
    }
    println!("Aggregate kills {grand:?}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_profiles_and_quick_option() -> Result<()> {
        let parse = |args: &[&str]| options(args.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(parse(&[])?, ("standard", Twists::STANDARD, false));
        assert_eq!(parse(&["--quick"])?, ("standard", Twists::STANDARD, true));
        assert_eq!(
            parse(&["--rules", "classic"])?,
            ("classic", Twists(0), false)
        );
        assert!(parse(&["--rules"]).is_err());
        assert!(parse(&["--rules", "unknown"]).is_err());
        Ok(())
    }
}
