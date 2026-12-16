//! Pure dictation state machine: events in, state + side effects out. The app executes
//! the effects; nothing here touches the OS, so every transition is unit-tested.

pub use crate::error::ErrorCode;
pub use crate::settings::HotkeyMode;
use serde::Serialize;

/// Holds shorter than this are treated as accidental taps and discarded.
pub const MIN_HOLD_MS: u64 = 250;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Listening {
        since_ms: u64,
    },
    Processing,
    Inserting {
        text: String,
    },
    /// Showing success or an error; `Settled` returns to Idle.
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    HotkeyDown {
        t_ms: u64,
    },
    HotkeyUp {
        t_ms: u64,
    },
    Cancel,
    MaxDurationReached,
    Transcript(String),
    TranscriptEmpty,
    Inserted,
    /// Paste keys sent to the right window; the app did not visibly read the text.
    InsertUnconfirmed,
    InsertFailed(ErrorCode),
    /// Platform already handled clipboard recovery; preserve any newer user copy.
    InsertRecovery(ErrorCode),
    Failed(ErrorCode),
    Settled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "error", rename_all = "snake_case")]
pub enum PillState {
    Hidden,
    Listening,
    Processing,
    Success,
    Error(ErrorCode),
    /// A dictation ended without text for an ordinary reason: say which, briefly.
    Notice(Notice),
}

/// Why a dictation ended without text. Never drop one silently: the user should know
/// whether to hold longer, check the microphone, or wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// Released before `MIN_HOLD_MS`.
    HoldLonger,
    /// Another key (or Esc) was pressed while holding the shortcut.
    Cancelled,
    /// The recording was silent, or the model heard no words.
    NothingHeard,
    /// The shortcut was pressed while the previous dictation was still being read.
    StillFinishing,
}

impl Notice {
    pub const ALL: [Notice; 4] = [
        Notice::HoldLonger,
        Notice::Cancelled,
        Notice::NothingHeard,
        Notice::StillFinishing,
    ];

    /// Short text for the pill (at most 20 characters).
    pub fn label(self) -> &'static str {
        match self {
            Notice::HoldLonger => "Hold a little longer",
            Notice::Cancelled => "Cancelled: key press",
            Notice::NothingHeard => "Didn't hear anything",
            Notice::StillFinishing => "Still finishing…",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    StartCapture,
    StopCaptureDiscard,
    StopCaptureAndTranscribe,
    Insert(String),
    CopyToClipboard(String),
    RememberLast(String),
    Pill(PillState),
}

fn start(t_ms: u64) -> (State, Vec<Effect>) {
    (
        State::Listening { since_ms: t_ms },
        vec![Effect::StartCapture, Effect::Pill(PillState::Listening)],
    )
}

fn stop() -> (State, Vec<Effect>) {
    (
        State::Processing,
        vec![
            Effect::StopCaptureAndTranscribe,
            Effect::Pill(PillState::Processing),
        ],
    )
}

fn discard(why: Notice) -> (State, Vec<Effect>) {
    (
        State::Done,
        vec![
            Effect::StopCaptureDiscard,
            Effect::Pill(PillState::Notice(why)),
        ],
    )
}

pub fn step(state: State, event: Event, mode: HotkeyMode) -> (State, Vec<Effect>) {
    use Event as E;
    match (state, event) {
        (State::Idle | State::Done, E::HotkeyDown { t_ms }) => start(t_ms),

        (State::Listening { since_ms }, E::HotkeyUp { t_ms }) if mode == HotkeyMode::PushToTalk => {
            if t_ms.saturating_sub(since_ms) < MIN_HOLD_MS {
                discard(Notice::HoldLonger)
            } else {
                stop()
            }
        }
        (State::Listening { .. }, E::HotkeyDown { .. }) if mode == HotkeyMode::Toggle => stop(),
        (State::Listening { .. }, E::MaxDurationReached) => stop(),
        (State::Listening { .. }, E::Cancel) => discard(Notice::Cancelled),
        (State::Listening { .. }, E::Failed(code)) => (
            State::Done,
            vec![
                Effect::StopCaptureDiscard,
                Effect::Pill(PillState::Error(code)),
            ],
        ),

        (State::Processing, E::Transcript(text)) => (
            State::Inserting { text: text.clone() },
            vec![Effect::Insert(text)],
        ),
        (State::Processing, E::TranscriptEmpty) => (
            State::Done,
            vec![Effect::Pill(PillState::Notice(Notice::NothingHeard))],
        ),
        (s @ (State::Processing | State::Inserting { .. }), E::HotkeyDown { .. }) => (
            s,
            vec![Effect::Pill(PillState::Notice(Notice::StillFinishing))],
        ),
        (State::Processing, E::Failed(code)) => {
            (State::Done, vec![Effect::Pill(PillState::Error(code))])
        }

        (State::Inserting { .. }, E::Inserted) => {
            (State::Done, vec![Effect::Pill(PillState::Success)])
        }
        (State::Inserting { text }, E::InsertUnconfirmed) => (
            State::Done,
            vec![Effect::RememberLast(text), Effect::Pill(PillState::Success)],
        ),
        (State::Inserting { text }, E::InsertRecovery(code)) => (
            State::Done,
            vec![
                Effect::RememberLast(text),
                Effect::Pill(PillState::Error(code)),
            ],
        ),
        // Never lose a transcript: it goes to the clipboard and the tray's
        // "Paste last transcript".
        (State::Inserting { text }, E::InsertFailed(code)) => (
            State::Done,
            vec![
                Effect::CopyToClipboard(text.clone()),
                Effect::RememberLast(text),
                Effect::Pill(PillState::Error(code)),
            ],
        ),

        (State::Done, E::Settled) => (State::Idle, vec![Effect::Pill(PillState::Hidden)]),

        (s, _) => (s, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HotkeyMode::{PushToTalk, Toggle};

    fn step_all(mode: HotkeyMode, events: Vec<Event>) -> (State, Vec<Effect>) {
        let mut state = State::Idle;
        let mut all = Vec::new();
        for e in events {
            let (s, fx) = step(state, e, mode);
            state = s;
            all.extend(fx);
        }
        (state, all)
    }

    #[test]
    fn ptt_down_up_transcribes() {
        let (s, fx) = step_all(
            PushToTalk,
            vec![Event::HotkeyDown { t_ms: 0 }, Event::HotkeyUp { t_ms: 900 }],
        );
        assert_eq!(s, State::Processing);
        assert_eq!(
            fx,
            vec![
                Effect::StartCapture,
                Effect::Pill(PillState::Listening),
                Effect::StopCaptureAndTranscribe,
                Effect::Pill(PillState::Processing),
            ]
        );
    }

    #[test]
    fn tap_under_250ms_discards() {
        let (s, fx) = step_all(
            PushToTalk,
            vec![
                Event::HotkeyDown { t_ms: 1000 },
                Event::HotkeyUp { t_ms: 1100 },
            ],
        );
        assert_eq!(s, State::Done);
        assert!(fx.contains(&Effect::StopCaptureDiscard));
        assert_eq!(
            fx.last(),
            Some(&Effect::Pill(PillState::Notice(Notice::HoldLonger)))
        );
    }

    #[test]
    fn toggle_second_press_stops_and_key_up_is_ignored() {
        let (s, fx) = step_all(
            Toggle,
            vec![
                Event::HotkeyDown { t_ms: 0 },
                Event::HotkeyUp { t_ms: 50 },
                Event::HotkeyDown { t_ms: 2000 },
            ],
        );
        assert_eq!(s, State::Processing);
        assert!(fx.contains(&Effect::StopCaptureAndTranscribe));
    }

    #[test]
    fn cancel_while_listening_discards_and_hides() {
        let (s, fx) = step_all(
            PushToTalk,
            vec![Event::HotkeyDown { t_ms: 0 }, Event::Cancel],
        );
        assert_eq!(s, State::Done);
        assert_eq!(
            &fx[2..],
            &[
                Effect::StopCaptureDiscard,
                Effect::Pill(PillState::Notice(Notice::Cancelled))
            ]
        );
    }

    #[test]
    fn hotkey_while_processing_says_it_is_still_finishing() {
        let (s, fx) = step(State::Processing, Event::HotkeyDown { t_ms: 5 }, PushToTalk);
        assert_eq!(s, State::Processing);
        assert_eq!(
            fx,
            vec![Effect::Pill(PillState::Notice(Notice::StillFinishing))]
        );
        let inserting = State::Inserting { text: "x".into() };
        let (s, fx) = step(inserting.clone(), Event::HotkeyDown { t_ms: 5 }, PushToTalk);
        assert_eq!(s, inserting);
        assert_eq!(
            fx,
            vec![Effect::Pill(PillState::Notice(Notice::StillFinishing))]
        );
    }

    #[test]
    fn a_settle_while_still_processing_is_ignored() {
        let (s, fx) = step(State::Processing, Event::Settled, PushToTalk);
        assert_eq!(s, State::Processing);
        assert!(fx.is_empty());
    }

    #[test]
    fn a_notice_settles_back_to_hidden() {
        let (s, _) = step_all(
            PushToTalk,
            vec![Event::HotkeyDown { t_ms: 0 }, Event::HotkeyUp { t_ms: 10 }],
        );
        let (s, fx) = step(s, Event::Settled, PushToTalk);
        assert_eq!(s, State::Idle);
        assert_eq!(fx, vec![Effect::Pill(PillState::Hidden)]);
    }

    #[test]
    fn notice_labels_fit_the_pill() {
        for n in Notice::ALL {
            let l = n.label();
            assert!(!l.is_empty() && l.chars().count() <= 20, "{n:?}: {l:?}");
        }
    }

    #[test]
    fn max_duration_auto_stops() {
        let (s, fx) = step_all(
            PushToTalk,
            vec![Event::HotkeyDown { t_ms: 0 }, Event::MaxDurationReached],
        );
        assert_eq!(s, State::Processing);
        assert!(fx.contains(&Effect::StopCaptureAndTranscribe));
    }

    #[test]
    fn transcript_is_inserted_then_success_then_idle() {
        let (s, fx) = step(
            State::Processing,
            Event::Transcript("hello".into()),
            PushToTalk,
        );
        assert_eq!(
            s,
            State::Inserting {
                text: "hello".into()
            }
        );
        assert_eq!(fx, vec![Effect::Insert("hello".into())]);
        let (s, fx) = step(s, Event::Inserted, PushToTalk);
        assert_eq!(s, State::Done);
        assert_eq!(fx, vec![Effect::Pill(PillState::Success)]);
        let (s, fx) = step(s, Event::Settled, PushToTalk);
        assert_eq!(s, State::Idle);
        assert_eq!(fx, vec![Effect::Pill(PillState::Hidden)]);
    }

    #[test]
    fn empty_transcript_says_nothing_was_heard() {
        let (s, fx) = step(State::Processing, Event::TranscriptEmpty, PushToTalk);
        assert_eq!(s, State::Done);
        assert_eq!(
            fx,
            vec![Effect::Pill(PillState::Notice(Notice::NothingHeard))]
        );
    }

    #[test]
    fn platform_recovery_never_recopies_over_a_newer_user_clipboard() {
        let (state, effects) = step(
            State::Inserting {
                text: "retained transcript".into(),
            },
            Event::InsertRecovery(ErrorCode::InsertFailed),
            HotkeyMode::PushToTalk,
        );
        assert_eq!(state, State::Done);
        assert_eq!(
            effects,
            vec![
                Effect::RememberLast("retained transcript".into()),
                Effect::Pill(PillState::Error(ErrorCode::InsertFailed)),
            ]
        );
    }

    /// The paste keys went to the right window but the app gave no sign it read the
    /// text (it may read it in a way Aural cannot see). That is not an error to show;
    /// the text stays in "Paste last transcript" in case.
    #[test]
    fn an_unconfirmed_paste_is_shown_as_success_and_kept_for_recovery() {
        let (state, effects) = step(
            State::Inserting {
                text: "probably typed".into(),
            },
            Event::InsertUnconfirmed,
            HotkeyMode::PushToTalk,
        );
        assert_eq!(state, State::Done);
        assert_eq!(
            effects,
            vec![
                Effect::RememberLast("probably typed".into()),
                Effect::Pill(PillState::Success),
            ]
        );
    }

    #[test]
    fn insert_failure_copies_and_remembers() {
        let (s, _) = step(
            State::Processing,
            Event::Transcript("keep me".into()),
            PushToTalk,
        );
        let (s, fx) = step(s, Event::InsertFailed(ErrorCode::InsertBlocked), PushToTalk);
        assert_eq!(s, State::Done);
        assert_eq!(
            fx,
            vec![
                Effect::CopyToClipboard("keep me".into()),
                Effect::RememberLast("keep me".into()),
                Effect::Pill(PillState::Error(ErrorCode::InsertBlocked)),
            ]
        );
    }

    #[test]
    fn failure_while_processing_shows_error() {
        let (s, fx) = step(
            State::Processing,
            Event::Failed(ErrorCode::NoModel),
            PushToTalk,
        );
        assert_eq!(s, State::Done);
        assert_eq!(fx, vec![Effect::Pill(PillState::Error(ErrorCode::NoModel))]);
    }

    #[test]
    fn capture_failure_while_listening_shows_error() {
        let (s, fx) = step_all(
            PushToTalk,
            vec![
                Event::HotkeyDown { t_ms: 0 },
                Event::Failed(ErrorCode::MicUnavailable),
            ],
        );
        assert_eq!(s, State::Done);
        assert_eq!(
            fx.last(),
            Some(&Effect::Pill(PillState::Error(ErrorCode::MicUnavailable)))
        );
    }

    #[test]
    fn hotkey_during_done_starts_a_new_session() {
        let (s, fx) = step(State::Done, Event::HotkeyDown { t_ms: 10 }, PushToTalk);
        assert_eq!(s, State::Listening { since_ms: 10 });
        assert_eq!(fx[0], Effect::StartCapture);
    }
}
