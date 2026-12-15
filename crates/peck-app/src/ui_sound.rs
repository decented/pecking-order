//! Which interface cue each menu action and widget plays, and the throttle
//! that keeps hover ticks and slider detents from chattering.
use crate::{saved_media::Act, sound_cues::UiCue, ui::Choice};
use egui::{WidgetType, output::OutputEvent};

/// The cue for a menu choice. Only choices that start a match ring the
/// start bell; `None` is silent (replay scrubbing, reconnecting audio, which
/// confirms itself once the new device is open).
pub fn choice_cue(choice: Choice) -> Option<UiCue> {
    use Choice::*;
    Some(match choice {
        // Starting a match, a heat, a course or a training run.
        Heat | RetryHeat | Ride | Bots | Practice | BasicTraining | TrainingBegin
        | TargetPractice | Gallery | GorgeRun | Narrows | RideCourse | DailyGorge | RetryCourse
        | RideDailyAgainst(_) | StartGrid | Rematch => UiCue::Start,
        // Leaving or cancelling.
        Back | Home | Resume | LeaveFieldGuide | LeaveServiceRecord | LeaveTraining
        | LeaveTargetPractice | CancelSceneLoad | CancelBinding | CancelPadBinding
        | CancelBindingSwap | CancelSignIn | CancelPairing | SkipFinale | TrainingSkip
        | SkipTrainingStep | Quit | RemoveRider(_) | BlockRider(_) | DeleteRecording(_)
        | RemoveUnreadable | StopReconnecting => UiCue::Back,
        // Flipping an option or a transport control.
        Fullscreen | ReplayToggle | ReplaySpeed | ReplayCamera | ReplayPanel | ReplayKillerView
        | ReplayPhoto | RideCamera | CourseLevel | CourseTwist | CoursePair | SetCourseLevel(_)
        | SetCourseTwist(_) | PickCourse(_) | RelayTab(_) | RelayMove(..) | GiveReturnPasses(_)
        | InvitePicker | ListPublicly(_) | DailyBoard(_) | KeepRecording(_) => UiCue::Toggle,
        // The Clips and photos tab.
        Media(act) => match act {
            Act::Close | Act::Delete => UiCue::Back,
            Act::Tab(_) | Act::Play => UiCue::Toggle,
            Act::Refresh | Act::View(_) | Act::SaveAs | Act::ShowFolder => UiCue::Confirm,
        },
        // Stepping through a replay.
        ReplayNext | ReplayRewind | ReplaySeek(_) | ReplayFight(_) => UiCue::Slider,
        ReplayFrame(_) | ReplayScrub { .. } | ReconnectAudio => return None,
        // Everything else opens a page or does a thing.
        Opening
        | CupCard
        | FieldGuide
        | ServiceRecord
        | SelectSkirmish
        | SelectHost
        | RoomLobby
        | Replay
        | ReplayDeath(_)
        | ReplayLibrary
        | WatchRecording(_)
        | OpenRecording
        | ReplayPhotoSave
        | ReplayClip
        | Courses
        | Garage
        | Advanced
        | Accessibility
        | Controls
        | Bind(_)
        | PadBind(_)
        | BindMouse(..)
        | ClearBinding(_)
        | RestoreKeyboardDefaults
        | SwapBindings
        | TrainingContinue
        | Host
        | Browse
        | QuickJoin
        | Room(_)
        | Rejoin
        | Address
        | Settings
        | Account
        | Contacts
        | SignIn
        | SignInOtherWay
        | SignInBunker
        | OpenSignInLink
        | SignOut
        | PairContacts
        | OpenPairLink
        | ConfirmPairing
        | RefreshContacts
        | ForgetContacts
        | InviteContact(_)
        | JoinInvite(_)
        | Relays
        | RelayAdd
        | RelayRemove(_)
        | RelayRestore
        | RelayCheck
        | RelayTest
        | DismissInvite(_)
        | OpenCrashFolder
        | DismissCrash
        | Friends
        | ShareFriendLink
        | OpenFriendLink
        | SendFriendHello
        | AcceptHello(_)
        | DeclineHello(_)
        | AddFriend(_)
        | InviteFriend(_)
        | PassForFriend(_)
        | RemoveFriend(_)
        | PlayedWith
        | AddPlayed(_)
        | ForgetPlayed(_)
        | ClearPlayed
        | SeenAddedYou
        | Keeps
        | JoinKeep(_)
        | ForgetKeep(_)
        | Passes
        | NewGuestPass
        | RevokePass(_)
        | ClearPasses
        | LobbyGuestPass
        | PublicRoom(_)
        | QuickPlay
        | HostPublic
        | DownloadUpdate => UiCue::Confirm,
    })
}

/// The cue for an egui widget event. Buttons are left to their choice, since
/// most of them return one; `None` is silent (typing, text selection).
pub fn widget_cue(event: &OutputEvent) -> Option<UiCue> {
    match event {
        OutputEvent::FocusGained(_) => Some(UiCue::Focus),
        OutputEvent::Clicked(info) | OutputEvent::ValueChanged(info) => match info.typ {
            WidgetType::Slider | WidgetType::DragValue => Some(UiCue::Slider),
            WidgetType::Checkbox
            | WidgetType::RadioButton
            | WidgetType::RadioGroup
            | WidgetType::SelectableLabel
            | WidgetType::ComboBox => Some(UiCue::Toggle),
            WidgetType::Button | WidgetType::ColorButton
                if matches!(event, OutputEvent::Clicked(_)) =>
            {
                Some(UiCue::Confirm)
            }
            _ => None,
        },
        _ => None,
    }
}

/// The shortest gap between two focus ticks, and between two slider detents.
const FOCUS_GAP: f64 = 0.05;
const SLIDER_GAP: f64 = 0.07;

/// One frame's interface sound at most, throttled.
#[derive(Default)]
pub struct UiSounds {
    hovered: Option<egui::Id>,
    focus_at: f64,
    slider_at: f64,
}
impl UiSounds {
    /// What to play this frame, given its widget `events`, the control under
    /// the pointer, whether a menu choice was made (its own cue then plays
    /// from `choose`), and the time in seconds.
    pub fn frame(
        &mut self,
        events: &[OutputEvent],
        hovered: Option<egui::Id>,
        chose: bool,
        now: f64,
    ) -> Option<UiCue> {
        let mut cue = events.iter().filter_map(widget_cue).max();
        if chose && cue.is_some_and(|c| c >= UiCue::Toggle) {
            // The click that made the choice: its cue plays from the choice.
            cue = None;
        }
        if hovered.is_some() && hovered != self.hovered {
            cue = cue.max(Some(UiCue::Focus));
        }
        self.hovered = hovered;
        if chose {
            // The choice's own cue wins over a hover tick or slider detent.
            return None;
        }
        match cue? {
            UiCue::Focus => {
                if now - self.focus_at < FOCUS_GAP {
                    return None;
                }
                self.focus_at = now;
            }
            UiCue::Slider => {
                if now - self.slider_at < SLIDER_GAP {
                    return None;
                }
                self.slider_at = now;
            }
            _ => {}
        }
        cue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::WidgetInfo;

    /// One of each menu choice.
    fn every_choice() -> Vec<Choice> {
        use Choice::*;
        let addr = "127.0.0.1:1".parse().unwrap();
        vec![
            Opening,
            SkipFinale,
            CancelSceneLoad,
            CupCard,
            RetryHeat,
            FieldGuide,
            LeaveFieldGuide,
            Heat,
            Fullscreen,
            SelectSkirmish,
            SelectHost,
            Replay,
            ReplayDeath(0),
            ReplayLibrary,
            WatchRecording(0),
            OpenRecording,
            ReplayToggle,
            ReplayNext,
            ReplayRewind,
            ReplayFrame(true),
            ReplaySeek(0),
            ReplayFight(0),
            ReplayScrub {
                tick: 0,
                held: false,
            },
            ReplaySpeed,
            ReplayCamera,
            ReplayKillerView,
            ReplayPhoto,
            ReplayPhotoSave,
            ReplayClip,
            RideCamera,
            CourseLevel,
            CourseTwist,
            CoursePair,
            DailyGorge,
            Courses,
            PickCourse(0),
            SetCourseLevel(0),
            SetCourseTwist(0),
            RideCourse,
            ReconnectAudio,
            OpenCrashFolder,
            DismissCrash,
            Garage,
            Advanced,
            Accessibility,
            Controls,
            Bind(0),
            PadBind(7),
            CancelPadBinding,
            BindMouse(0, "MouseLeft"),
            ClearBinding(0),
            CancelBinding,
            RestoreKeyboardDefaults,
            SwapBindings,
            CancelBindingSwap,
            Practice,
            BasicTraining,
            TrainingBegin,
            TrainingSkip,
            TrainingContinue,
            SkipTrainingStep,
            LeaveTraining,
            RetryCourse,
            TargetPractice,
            LeaveTargetPractice,
            Gallery,
            GorgeRun,
            Narrows,
            Ride,
            Bots,
            Host,
            StartGrid,
            Browse,
            QuickJoin,
            Room(addr),
            Address,
            Settings,
            Back,
            Resume,
            Quit,
            Account,
            Contacts,
            SignIn,
            SignInOtherWay,
            SignInBunker,
            OpenSignInLink,
            CancelSignIn,
            SignOut,
            PairContacts,
            OpenPairLink,
            ConfirmPairing,
            CancelPairing,
            RefreshContacts,
            ForgetContacts,
            InvitePicker,
            InviteContact(0),
            JoinInvite(0),
            Relays,
            RelayTab(crate::relays::Which::Game),
            RelayAdd,
            RelayRemove(0),
            RelayMove(0, true),
            RelayRestore,
            RelayCheck,
            RelayTest,
            DismissInvite(0),
            Friends,
            ShareFriendLink,
            OpenFriendLink,
            SendFriendHello,
            AcceptHello(0),
            DeclineHello(0),
            AddFriend(0),
            InviteFriend(0),
            PassForFriend(0),
            RemoveFriend(0),
            PlayedWith,
            AddPlayed(0),
            ForgetPlayed(0),
            ClearPlayed,
            SeenAddedYou,
            Keeps,
            JoinKeep(0),
            ForgetKeep(0),
            Passes,
            NewGuestPass,
            RevokePass(0),
            ClearPasses,
            GiveReturnPasses(true),
            LobbyGuestPass,
            PublicRoom(0),
            QuickPlay,
            HostPublic,
            ListPublicly(true),
            DownloadUpdate,
            Home,
            Rematch,
            RoomLobby,
        ]
    }

    #[test]
    fn each_choice_class_has_its_cue_and_only_match_starts_ring_the_bell() {
        use Choice::*;
        let starts = [
            Heat,
            RetryHeat,
            Ride,
            Bots,
            Practice,
            BasicTraining,
            TrainingBegin,
            TargetPractice,
            Gallery,
            GorgeRun,
            Narrows,
            RideCourse,
            DailyGorge,
            RetryCourse,
            StartGrid,
            Rematch,
        ];
        let choices = every_choice();
        for &choice in &choices {
            let cue = choice_cue(choice);
            assert_eq!(
                cue == Some(UiCue::Start),
                starts.contains(&choice),
                "{:?}",
                cue
            );
            assert_ne!(cue, Some(UiCue::Error), "a choice is not an error");
        }
        // The classes.
        for (choice, cue) in [
            (Back, UiCue::Back),
            (Home, UiCue::Back),
            (Resume, UiCue::Back),
            (CancelSignIn, UiCue::Back),
            (Settings, UiCue::Confirm),
            (Friends, UiCue::Confirm),
            (Host, UiCue::Confirm),
            (Fullscreen, UiCue::Toggle),
            (SetCourseLevel(1), UiCue::Toggle),
            (ReplayToggle, UiCue::Toggle),
            (ReplaySeek(5), UiCue::Slider),
        ] {
            assert_eq!(choice_cue(choice), Some(cue));
        }
        assert_eq!(
            choice_cue(ReplayScrub {
                tick: 1,
                held: true
            }),
            None
        );
        // Most menu choices are not match starts: the bell is rare.
        let bells = choices
            .iter()
            .filter(|c| choice_cue(**c) == Some(UiCue::Start))
            .count();
        assert!(bells * 6 < choices.len(), "{bells} of {}", choices.len());
    }

    fn info(typ: WidgetType) -> WidgetInfo {
        WidgetInfo::new(typ)
    }

    #[test]
    fn each_widget_kind_has_its_cue() {
        let cases = [
            (
                OutputEvent::FocusGained(info(WidgetType::Button)),
                Some(UiCue::Focus),
            ),
            (
                OutputEvent::Clicked(info(WidgetType::Checkbox)),
                Some(UiCue::Toggle),
            ),
            (
                OutputEvent::Clicked(info(WidgetType::SelectableLabel)),
                Some(UiCue::Toggle),
            ),
            (
                OutputEvent::ValueChanged(info(WidgetType::Slider)),
                Some(UiCue::Slider),
            ),
            (
                OutputEvent::Clicked(info(WidgetType::Slider)),
                Some(UiCue::Slider),
            ),
            (
                OutputEvent::Clicked(info(WidgetType::Button)),
                Some(UiCue::Confirm),
            ),
            (OutputEvent::ValueChanged(info(WidgetType::TextEdit)), None),
            (
                OutputEvent::TextSelectionChanged(info(WidgetType::TextEdit)),
                None,
            ),
        ];
        for (event, cue) in cases {
            assert_eq!(widget_cue(&event), cue, "{event:?}");
            assert_ne!(widget_cue(&event), Some(UiCue::Start));
        }
    }

    #[test]
    fn hover_ticks_once_per_control_and_slider_detents_are_throttled() {
        let mut ui = UiSounds::default();
        let a = egui::Id::new("a");
        let b = egui::Id::new("b");
        assert_eq!(ui.frame(&[], Some(a), false, 1.), Some(UiCue::Focus));
        assert_eq!(ui.frame(&[], Some(a), false, 1.1), None, "still on a");
        assert_eq!(ui.frame(&[], None, false, 1.2), None);
        assert_eq!(ui.frame(&[], Some(b), false, 1.3), Some(UiCue::Focus));
        // Sweeping fast across controls ticks at most every 50 ms.
        assert_eq!(ui.frame(&[], Some(a), false, 1.31), None);
        // A slider dragged every frame ticks at most every 70 ms.
        let drag = [OutputEvent::ValueChanged(info(WidgetType::Slider))];
        let ticks = (0..60)
            .filter(|i| {
                ui.frame(&drag, Some(a), false, 2. + f64::from(*i) / 60.)
                    .is_some()
            })
            .count();
        assert!((11..=15).contains(&ticks), "{ticks} ticks in one second");
        // A click that made a choice leaves its cue to the choice.
        let click = [OutputEvent::Clicked(info(WidgetType::Button))];
        assert_eq!(ui.frame(&click, Some(b), true, 5.), None);
        assert_eq!(ui.frame(&click, Some(b), false, 6.), Some(UiCue::Confirm));
        let toggle = [OutputEvent::Clicked(info(WidgetType::Checkbox))];
        assert_eq!(ui.frame(&toggle, Some(b), false, 7.), Some(UiCue::Toggle));
    }
}
