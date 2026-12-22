//! What the user can do about an AI rewrite: approve it before it is typed (off unless
//! chosen), or put their own words back afterwards with Ctrl + Alt + Z.

use crate::state::{lock, App};
use aural_platform::insert::{self, InsertOutcome, PasteChord};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

/// How long after typing a rewrite Ctrl + Alt + Z may still replace it. Later than
/// this, the app's own undo would likely remove something else.
pub const UNDO_WINDOW: Duration = Duration::from_secs(30);

/// A dictation waiting for the user's choice.
#[derive(Debug, Clone)]
pub struct Held {
    pub raw: String,
    pub original: String,
    pub rewrite: String,
    pub target: isize,
    pub paste: Option<PasteChord>,
    pub session: crate::text::Session,
}

#[derive(Clone, Serialize)]
pub struct ReviewDto {
    pub id: u64,
    pub original: String,
    pub rewrite: String,
}

/// The last rewrite that was typed.
#[derive(Debug, Clone)]
pub struct Typed {
    pub original: String,
    pub target: isize,
    pub paste: Option<PasteChord>,
    pub at: Instant,
    /// Keys typed before this rewrite, to notice typing afterwards.
    keys: u64,
    clicked: bool,
}

impl Typed {
    pub fn new(original: String, target: isize, paste: Option<PasteChord>) -> Self {
        // Forget earlier clicks, such as the one on "Insert rewrite".
        let _ = insert::mouse_clicked();
        Self {
            original,
            target,
            paste,
            at: Instant::now(),
            keys: aural_platform::hook::keys_typed(),
            clicked: false,
        }
    }

    /// The user has typed or clicked since, so the app's undo may remove their work.
    fn touched(&self) -> bool {
        self.clicked || aural_platform::hook::keys_typed() != self.keys
    }
}

#[derive(Default)]
pub struct Rewrites {
    /// The last id given, and the dictations waiting, oldest first.
    held: Mutex<(u64, VecDeque<(u64, Held)>)>,
    typed: Mutex<Option<Typed>>,
}

impl Rewrites {
    pub fn view(&self) -> Option<ReviewDto> {
        let held = lock(&self.held);
        held.1.front().map(|(id, h)| ReviewDto {
            id: *id,
            original: h.original.clone(),
            rewrite: h.rewrite.clone(),
        })
    }

    /// Hold `next` for review, after any already waiting. Dictated while the review
    /// window (`own_window`) was in front, it belongs where the one before it goes.
    pub fn hold(&self, mut next: Held, own_window: isize) {
        let mut held = lock(&self.held);
        if next.target == own_window {
            if let Some((_, before)) = held.1.back() {
                next.target = before.target;
                next.paste = before.paste;
            }
        }
        held.0 += 1;
        let id = held.0;
        held.1.push_back((id, next));
    }

    /// Everything still waiting, for keeping it when Aural closes.
    pub fn drain(&self) -> Vec<Held> {
        lock(&self.held).1.drain(..).map(|(_, h)| h).collect()
    }

    /// Take the held dictation, once, if `id` still names it.
    pub fn take(&self, id: u64) -> Option<Held> {
        let mut held = lock(&self.held);
        if held.1.front().is_some_and(|(front, _)| *front == id) {
            held.1.pop_front().map(|(_, h)| h)
        } else {
            None
        }
    }

    pub fn typed(&self, t: Option<Typed>) {
        *lock(&self.typed) = t;
    }

    /// A rewrite was typed recently enough to undo.
    fn can_undo(&self) -> bool {
        lock(&self.typed)
            .as_ref()
            .is_some_and(|t| t.at.elapsed() <= UNDO_WINDOW)
    }

    fn watch_clicks(&self) {
        if let Some(t) = lock(&self.typed).as_mut() {
            t.clicked |= insert::mouse_clicked();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undo {
    /// Press the app's undo, then type the original.
    Swap,
    /// Leave the app alone; put the original on the clipboard.
    Copy,
}

/// Keys are only sent to the same window, soon after, with nothing typed or clicked
/// since, and never to a terminal (where Ctrl + Z does something else).
pub fn undo_plan(
    typed_into: isize,
    front: isize,
    age: Duration,
    terminal: bool,
    touched: bool,
) -> Undo {
    if typed_into != 0 && typed_into == front && age <= UNDO_WINDOW && !terminal && !touched {
        Undo::Swap
    } else {
        Undo::Copy
    }
}

/// The window undo keys may go to after an insertion: none (0) when the paste could not
/// be confirmed, because the app's own undo would then remove the user's earlier work.
pub fn undo_target(outcome: InsertOutcome, window: isize) -> isize {
    if outcome == InsertOutcome::Inserted {
        window
    } else {
        0
    }
}

/// Keep the choice made on a held dictation in history.
pub fn record_held(app: &Arc<App>, held: &Held, text: &str) {
    crate::text::record(app, &held.raw, text, &held.session);
    app.remember(text);
}

/// Aural is closing with reviews open: their words go to history.
pub fn keep_held(app: &Arc<App>) {
    for held in app.rewrites.drain() {
        record_held(app, &held, &held.original);
    }
}

/// `choice`: "rewrite", "original" or "cancel" (types nothing; history keeps the words).
#[tauri::command]
pub async fn resolve_review(
    app: State<'_, Arc<App>>,
    id: u64,
    choice: String,
) -> Result<(), String> {
    let app = Arc::clone(&app);
    let held = app
        .rewrites
        .take(id)
        .ok_or("This review is no longer available.")?;
    app.broadcast();
    let text = match choice.as_str() {
        "rewrite" => held.rewrite.clone(),
        "original" => held.original.clone(),
        "cancel" => {
            record_held(&app, &held, &held.original);
            return Ok(());
        }
        other => return Err(format!("unknown choice {other}")),
    };
    record_held(&app, &held, &text);
    tauri::async_runtime::spawn_blocking(move || {
        insert::focus_window(held.target);
        match insert::insert_with_paste(&text, held.target, held.paste) {
            Ok(InsertOutcome::CopiedOnly(_)) => {
                app.set_notice(
                    "The other app couldn't be reached, so the text was copied. Paste it there."
                        .to_owned(),
                );
                crate::tray::show_settings(&app.handle);
            }
            Ok(outcome) => {
                let typed = (text == held.rewrite).then(|| {
                    let target = undo_target(outcome, held.target);
                    Typed::new(held.original, target, held.paste)
                });
                app.rewrites.typed(typed);
            }
            Err(e) => {
                let _ = insert::recover_insert_error(&e);
                app.set_notice(format!("The text couldn't be typed: {e}"));
            }
        }
        if app.rewrites.view().is_some() {
            // Another dictation still waits; let the other app take this one first.
            std::thread::sleep(Duration::from_millis(300));
            crate::tray::show_settings(&app.handle);
        }
        app.broadcast();
    })
    .await
    .map_err(|e| e.to_string())
}

/// Put the user's own words back where the last rewrite was typed.
fn undo(app: &Arc<App>) {
    let Some(last) = lock(&app.rewrites.typed).take() else {
        return;
    };
    // Wait until Ctrl + Alt + Z is let go, or the keys would join the ones sent.
    let deadline = Instant::now() + Duration::from_secs(2);
    while insert::keys_down(&[0x11, 0x12, 0x5A]) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let front = insert::foreground_target();
    let terminal =
        last.paste.is_some() || insert::plan(&front, front.hwnd, true, false).single_line;
    let swapped = undo_plan(
        last.target,
        front.hwnd,
        last.at.elapsed(),
        terminal,
        last.touched(),
    ) == Undo::Swap
        && insert::send_undo().is_ok()
        && {
            std::thread::sleep(Duration::from_millis(80));
            matches!(
                insert::insert(&last.original, last.target),
                Ok(InsertOutcome::Inserted | InsertOutcome::PasteSent)
            )
        };
    if !swapped {
        let _ = insert::set_clipboard_text(&last.original, false);
        app.set_notice("Your own words were copied. Paste them where you want them.".to_owned());
        crate::tray::show_settings(&app.handle);
    }
    app.broadcast();
}

/// Ctrl + Alt + Z, registered only while there is a rewrite to undo: on some keyboard
/// layouts the same keys (AltGr + Z) type a letter.
pub fn start_shortcut(app: &Arc<App>) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};
    let app = app.clone();
    std::thread::spawn(move || {
        const ID: i32 = 0x4156;
        let mut registered = false;
        let mut warned = false;
        loop {
            let wanted = app.rewrites.can_undo();
            if wanted && !registered {
                // SAFETY: thread-owned hotkey; no HWND or pointers outlive this thread.
                match unsafe {
                    RegisterHotKey(
                        None,
                        ID,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        u32::from(b'Z'),
                    )
                } {
                    Ok(()) => registered = true,
                    Err(e) if !warned => {
                        warned = true;
                        app.set_notice(format!(
                            "The undo shortcut Ctrl + Alt + Z is unavailable: {e}"
                        ));
                        app.broadcast();
                    }
                    Err(_) => {}
                }
            }
            if !wanted && registered {
                let _ = unsafe { UnregisterHotKey(None, ID) };
                registered = false;
            }
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_HOTKEY {
                    let app = app.clone();
                    std::thread::spawn(move || undo(&app));
                }
            }
            app.rewrites.watch_clicks();
            std::thread::sleep(Duration::from_millis(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(text: &str) -> Held {
        Held {
            raw: text.into(),
            original: text.into(),
            rewrite: format!("{text}!"),
            target: 7,
            paste: None,
            session: Default::default(),
        }
    }

    #[test]
    fn keys_are_sent_only_to_the_same_window_soon_untouched_and_never_a_terminal() {
        let soon = Duration::from_secs(5);
        assert_eq!(undo_plan(7, 7, soon, false, false), Undo::Swap);
        assert_eq!(undo_plan(7, 8, soon, false, false), Undo::Copy);
        assert_eq!(undo_plan(7, 7, soon, true, false), Undo::Copy);
        assert_eq!(undo_plan(7, 7, soon, false, true), Undo::Copy);
        assert_eq!(
            undo_plan(7, 7, UNDO_WINDOW + soon, false, false),
            Undo::Copy
        );
        assert_eq!(undo_plan(0, 0, soon, false, false), Undo::Copy);
    }

    #[test]
    fn held_rewrites_wait_in_line_and_are_used_once() {
        let r = Rewrites::default();
        r.hold(held("one"), 99);
        r.hold(held("two"), 99);
        let id = r.view().unwrap().id;
        assert_eq!(r.view().unwrap().original, "one", "the first is not lost");
        assert_eq!(r.take(id).unwrap().original, "one");
        assert!(r.take(id).is_none(), "never typed twice");
        assert_eq!(r.view().unwrap().original, "two");
        assert_eq!(r.drain().len(), 1, "kept when Aural closes");
        assert!(r.view().is_none());
    }

    #[test]
    fn a_dictation_made_in_the_review_window_goes_to_the_first_ones_app() {
        let r = Rewrites::default();
        r.hold(held("one"), 99);
        let mut second = held("two");
        second.target = 99;
        r.hold(second, 99);
        let first = r.view().unwrap().id;
        r.take(first);
        let second = r.view().unwrap().id;
        assert_eq!(r.take(second).unwrap().target, 7);
    }

    #[test]
    fn an_unconfirmed_paste_is_never_undone_with_keys() {
        assert_eq!(undo_target(InsertOutcome::Inserted, 7), 7);
        assert_eq!(undo_target(InsertOutcome::PasteSent, 7), 0);
    }

    #[test]
    fn the_undo_keys_are_taken_only_while_there_is_something_to_undo() {
        let r = Rewrites::default();
        assert!(!r.can_undo());
        r.typed(Some(Typed::new("one".into(), 7, None)));
        assert!(r.can_undo());
        r.typed(None);
        assert!(!r.can_undo());
    }
}
