use crate::ui::Settings;
use peck_session::Result;
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::Path,
    time::SystemTime,
};

const SETTINGS: &str = "settings.json";
const PREVIOUS: &str = "settings.previous.json";

fn read_profile(path: &Path) -> io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "The settings path must be a regular file.",
        ));
    }
    fs::read(path)
}

fn migrated(mut settings: Settings) -> Settings {
    settings.migrate();
    settings
}

pub fn load(dir: &Path) -> (Settings, String) {
    let mut blocked_path = false;
    let warning = match read_profile(&dir.join(SETTINGS)) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(settings) => return (migrated(settings), String::new()),
            Err(_) => "Your profile could not be read. Using default settings.".into(),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => {
            blocked_path = error.kind() == ErrorKind::InvalidData;
            format!("Your profile could not be read. {error}")
        }
    };
    if let Some(previous) = read_profile(&dir.join(PREVIOUS))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    {
        let notice = if blocked_path {
            "Loaded your previous profile. Move the current settings entry aside before saving."
        } else {
            "Loaded your previous profile. Save to use it as your current profile."
        };
        return (migrated(previous), notice.into());
    }
    (migrated(Settings::default()), warning)
}

pub fn save(dir: &Path, settings: &Settings) -> Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(SETTINGS);
    let bytes = serde_json::to_vec_pretty(settings)?;
    match read_profile(&path) {
        Ok(old) if old == bytes => return Ok(()),
        Ok(old) if serde_json::from_slice::<Settings>(&old).is_ok() => {
            write_atomic(&dir.join(PREVIOUS), &old)?;
        }
        Ok(old) => {
            let when = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?;
            let backup = dir.join(format!("settings.corrupt-{}.json", when.as_nanos()));
            write_atomic(&backup, &old)?;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    write_atomic(&path, &bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let write = || -> Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_file_settings_path_allows_recovery_and_stays_in_place() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("peck-profile-nonfile-{}", std::process::id()));
        fs::create_dir_all(path.join(SETTINGS))?;
        let previous = Settings {
            wins: 6,
            ..Settings::default()
        };
        fs::write(path.join(PREVIOUS), serde_json::to_vec(&previous)?)?;

        let (restored, message) = load(&path);
        assert_eq!(restored.wins, 6);
        assert!(message.contains("before saving"));
        assert!(save(&path, &restored).is_err());
        assert!(path.join(SETTINGS).is_dir());
        fs::remove_dir_all(path)?;
        Ok(())
    }

    #[test]
    fn a_bad_profile_recovers_career_records_and_keeps_the_original_bytes() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("peck-profile-recovery-{}", std::process::id()));
        fs::create_dir(&path)?;
        let mut settings = Settings {
            wins: 4,
            seen_opening: true,
            ..Settings::default()
        };
        save(&path, &settings)?;
        settings.wins = 5;
        save(&path, &settings)?;
        save(&path, &settings)?;
        fs::write(path.join(SETTINGS), b"{ incomplete")?;
        let (mut restored, warning) = load(&path);
        assert_eq!(restored.wins, 4);
        assert!(restored.seen_opening);
        assert!(warning.contains("previous profile"));
        restored.wins += 1;
        save(&path, &restored)?;
        let (current, warning) = load(&path);
        assert_eq!(current.wins, 5);
        assert!(warning.is_empty());
        let preserved = fs::read_dir(&path)?
            .collect::<std::io::Result<Vec<_>>>()?
            .into_iter()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings.corrupt-")
            })
            .expect("damaged profile archived");
        assert_eq!(fs::read(preserved.path())?, b"{ incomplete");
        fs::remove_dir_all(path)?;
        Ok(())
    }

    // A profile as written before the Cup ladder: no `ladder` field and no `standing`.
    fn old_profile(cup: &str) -> String {
        format!(r#"{{"cup":{cup},"matches":9,"wins":2,"frags":31,"seen_opening":true}}"#)
    }
    fn load_old(name: &str, json: &str) -> Settings {
        let path = std::env::temp_dir().join(format!("peck-profile-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join(SETTINGS), json).unwrap();
        let (settings, warning) = load(&path);
        assert!(warning.is_empty(), "{warning}");
        fs::remove_dir_all(path).unwrap();
        settings
    }
    const HEATS: &str = r#"{"frags":F,"peak_tenths":180}"#;
    fn heats(frags: [u16; 3]) -> String {
        let h = frags.map(|f| HEATS.replace('F', &f.to_string()));
        format!("[{},{},{}]", h[0], h[1], h[2])
    }

    #[test]
    fn an_old_profile_with_a_salt_flats_medal_opens_the_classic_and_keeps_its_rewards() {
        // Silver: 3 + 3 + 3 = 9 frags.
        let json = old_profile(&format!(r#"{{"heats":{},"best":9}}"#, heats([3, 3, 3])));
        let settings = load_old("silver", &json);
        assert_eq!(
            (settings.matches, settings.wins, settings.frags),
            (9, 2, 31)
        );
        assert_eq!(settings.cup.best, Some(9));
        assert!(settings.cup_unlocked(1));
        assert!(!settings.cup_unlocked(2));
        // Bronze and silver for Salt Flats, as new rewards the rider has not seen.
        assert_eq!(settings.rewards_earned(), 0b011);
        assert_eq!(settings.rewards_unseen(), 0b011);
        assert_eq!(settings.ladder.pick, 0);
        // Nothing the profile already held was touched.
        assert_eq!(settings.cup.total(), 9);
        assert_eq!(settings.cup.stage(), 3);
    }

    #[test]
    fn an_old_profile_with_a_finished_cup_but_no_recorded_best_is_repaired() {
        let json = old_profile(&format!(r#"{{"heats":{}}}"#, heats([2, 2, 12])));
        let settings = load_old("nobest", &json);
        assert_eq!(settings.cup.best, Some(16));
        assert!(settings.cup_unlocked(1));
        assert_eq!(settings.rewards_earned(), 0b111);
    }

    #[test]
    fn retrying_a_legacy_heat_only_credits_the_improvement() -> Result<()> {
        // The old save has heat scores and career totals but no credit ledger.
        let json = old_profile(&format!(r#"{{"heats":{}}}"#, heats([2, 2, 5])));
        let mut settings = load_old("retry", &json);
        let xp = settings.progress.xp;
        let cup = &mut settings.cup;
        let mut finish = cup.heats[2].unwrap();
        assert!(cup.retry_last());
        let def = crate::cup::def(0);
        finish.frags = 3;
        assert_eq!(cup.finish(def, cup.next_map(def), finish), 0);
        assert_eq!(cup.best, Some(9));

        let dir = std::env::temp_dir().join(format!("peck-retry-{}", std::process::id()));
        save(&dir, &settings)?;
        let (mut saved, warning) = load(&dir);
        fs::remove_dir_all(dir)?;
        assert!(warning.is_empty(), "{warning}");
        assert_eq!((saved.frags, saved.progress.xp), (31, xp));
        assert!(saved.cup.retry_last());
        finish.frags = 7;
        assert_eq!(saved.cup.finish(def, saved.cup.next_map(def), finish), 2);
        Ok(())
    }

    #[test]
    fn an_old_profile_below_bronze_or_part_way_through_leaves_the_ladder_closed() {
        let json = old_profile(&format!(r#"{{"heats":{},"best":2}}"#, heats([1, 1, 0])));
        let settings = load_old("finisher", &json);
        assert!(!settings.cup_unlocked(1));
        assert_eq!(settings.rewards_earned(), 0);
        let json = old_profile(&format!(
            r#"{{"heats":[{},{},null]}}"#,
            HEATS.replace('F', "9"),
            HEATS.replace('F', "9")
        ));
        let settings = load_old("partway", &json);
        assert_eq!(settings.cup.stage(), 2);
        assert!(!settings.cup_unlocked(1));
        assert_eq!(settings.rewards_earned(), 0);
        let settings = load_old("empty", "{}");
        assert_eq!(settings.cups().map(|c| c.stage()), [0, 0, 0]);
    }

    #[test]
    fn ladder_progress_round_trips_and_the_seen_marker_sticks() -> Result<()> {
        let path = std::env::temp_dir().join(format!("peck-profile-ladder-{}", std::process::id()));
        let mut settings = load_old(
            "base",
            &old_profile(&format!(r#"{{"heats":{},"best":15}}"#, heats([5, 5, 5]))),
        );
        assert_eq!(settings.rewards_earned(), 0b111);
        settings.ladder.pick = 1;
        settings.ladder.seen = 0b001;
        settings.ladder.later[0].best = Some(11);
        save(&path, &settings)?;
        let (restored, warning) = load(&path);
        assert!(warning.is_empty());
        assert_eq!(restored.ladder.pick, 1);
        assert_eq!(restored.rewards_unseen(), 0b110 | 0b011_000);
        assert!(restored.cup_unlocked(2));
        // A pick that is still locked falls back to the first cup on load.
        let mut locked = restored.clone();
        locked.ladder.later[0].best = None;
        locked.ladder.pick = 2;
        locked.migrate();
        assert_eq!(locked.ladder.pick, 0);
        fs::remove_dir_all(path)?;
        Ok(())
    }

    #[test]
    fn an_old_profile_is_granted_xp_from_its_career_totals_once() -> Result<()> {
        // 9 matches, 2 wins, 31 frags: 900 + 300 + 775 XP, which is level 3.
        let json = old_profile(&format!(r#"{{"heats":{},"best":9}}"#, heats([3, 3, 3])));
        let settings = load_old("xp-old", &json);
        assert_eq!(settings.progress.xp, 1975);
        assert_eq!(settings.progress.level(), 3);
        assert_eq!(settings.progress.title_name(), None);
        // Saving and loading again does not grant it a second time.
        let path = std::env::temp_dir().join(format!("peck-profile-xp-{}", std::process::id()));
        save(&path, &settings)?;
        let (again, warning) = load(&path);
        assert!(warning.is_empty());
        assert_eq!(again.progress.xp, 1975);
        let mut played = again.clone();
        played.record_match(true, 10);
        let report = played.progress.award(
            &crate::progression::MatchSummary::new(
                peck_session::ArenaId::Coop,
                1,
                &[peck_session::ScoreEntry {
                    id: 1,
                    frags: 10,
                    rider: 0,
                    team: 0,
                }],
                &[],
                0.,
            )
            .unwrap(),
            1_700_000_000,
        );
        save(&path, &played)?;
        let (restored, _) = load(&path);
        assert_eq!(restored.progress.xp, 1975 + report.gain());
        assert_eq!(restored.progress.week, played.progress.week);
        assert_eq!(restored.progress.slots, played.progress.slots);
        fs::remove_dir_all(path)?;
        Ok(())
    }

    #[test]
    fn a_veteran_profile_starts_at_level_fifteen_and_no_higher() {
        let json = r#"{"matches":600,"wins":250,"frags":9000,"seen_opening":true}"#;
        let settings = load_old("xp-veteran", json);
        assert_eq!(settings.progress.xp, crate::progression::xp_for_level(15));
        assert_eq!(settings.progress.level(), 15);
        assert_eq!(settings.progress.title_name(), Some("Dust Devil"));
        // Just under the cap stays under it.
        let settings = load_old("xp-near", r#"{"matches":100,"wins":10,"frags":200}"#);
        assert_eq!(settings.progress.xp, 10_000 + 1500 + 5000);
        assert_eq!(settings.progress.level(), 14);
    }

    #[test]
    fn a_new_profile_has_no_xp_and_is_not_granted_any_later() -> Result<()> {
        let path = std::env::temp_dir().join(format!("peck-profile-xp-new-{}", std::process::id()));
        let (mut fresh, _) = load(&path);
        assert_eq!((fresh.progress.xp, fresh.progress.version), (0, 1));
        // Play, save and reload: the matches played are not also granted as XP.
        fresh.record_match(true, 5);
        fresh.progress.xp = 400;
        save(&path, &fresh)?;
        let (restored, _) = load(&path);
        assert_eq!(restored.progress.xp, 400);
        fs::remove_dir_all(path)?;
        // A profile with no XP section at all gets the grant.
        let settings = load_old("xp-missing", r#"{"matches":2}"#);
        assert_eq!(settings.progress.xp, 200);
        Ok(())
    }

    #[test]
    fn a_fresh_profile_is_offered_training_and_a_rider_with_matches_is_not() {
        let (fresh, warning) = load(
            &std::env::temp_dir().join(format!("peck-profile-training-new-{}", std::process::id())),
        );
        assert!(warning.is_empty());
        assert!(fresh.training.should_offer());
        // A profile from before training existed, with a match behind it.
        let veteran = load_old("training-veteran", r#"{"matches":3,"wins":1,"frags":9}"#);
        assert!(!veteran.training.should_offer());
        assert!(!veteran.training.completed);
        // An old profile with no matches is new as far as training goes.
        let unplayed = load_old("training-unplayed", r#"{"seen_opening":true}"#);
        assert!(unplayed.training.should_offer());
    }

    #[test]
    fn finishing_training_pays_its_xp_once_and_the_flags_survive_a_save() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("peck-profile-training-{}", std::process::id()));
        let (mut settings, _) = load(&path);
        let before = settings.progress.xp;
        let paid = settings.complete_training();
        assert_eq!(
            paid,
            Some((before, before + crate::progression::TRAINING_XP))
        );
        assert_eq!(crate::progression::TRAINING_XP, 150);
        // Finishing it again, from the Field guide, pays nothing more.
        assert_eq!(settings.complete_training(), None);
        assert_eq!(settings.progress.xp, before + 150);
        save(&path, &settings)?;
        let (mut restored, warning) = load(&path);
        assert!(warning.is_empty());
        assert!(restored.training.completed && restored.training.offered);
        assert!(!restored.training.should_offer());
        assert_eq!(restored.progress.xp, before + 150);
        assert_eq!(restored.complete_training(), None);
        assert_eq!(restored.progress.xp, before + 150);
        fs::remove_dir_all(path)?;
        Ok(())
    }

    #[test]
    fn skipping_the_offer_is_remembered_without_paying_anything() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("peck-profile-training-skip-{}", std::process::id()));
        let (mut settings, _) = load(&path);
        settings.training.offered = true;
        save(&path, &settings)?;
        let (restored, _) = load(&path);
        assert!(!restored.training.should_offer());
        assert!(!restored.training.completed);
        assert_eq!(restored.progress.xp, 0);
        fs::remove_dir_all(path)?;
        Ok(())
    }
}
