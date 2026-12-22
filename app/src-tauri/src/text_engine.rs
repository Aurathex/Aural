//! The text model for AI cleanup, in its own ONNX worker process (never the speech
//! worker, so neither model's memory or a crash affects the other). Loaded only while AI
//! cleanup is in use and a text model is downloaded.

use aural_stt_protocol::client::{ClientError, SttClient, WorkerKiller, WorkerSpec};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TextStatus {
    Off,
    Loading { model: String },
    Ready { model: String, label: String },
    Error { model: String, message: String },
}

pub struct TextHost {
    client: Mutex<Option<SttClient>>,
    killer: Mutex<Option<WorkerKiller>>,
    status: Mutex<TextStatus>,
    generation: AtomicU64,
    /// Last load or rewrite, for freeing memory when idle.
    used: Mutex<Instant>,
}

impl Default for TextHost {
    fn default() -> Self {
        Self {
            client: Mutex::new(None),
            killer: Mutex::new(None),
            status: Mutex::new(TextStatus::Off),
            generation: AtomicU64::new(0),
            used: Mutex::new(Instant::now()),
        }
    }
}

/// Whether `model` should be (re)loaded: not when it is loading, ready, or failed to
/// start (a failed model is retried when the user turns AI tidy-up off and on again or
/// picks another model, not on every settings change).
pub fn needs_load(status: &TextStatus, model: &str) -> bool {
    match status {
        TextStatus::Off => true,
        TextStatus::Loading { model: m }
        | TextStatus::Ready { model: m, .. }
        | TextStatus::Error { model: m, .. } => m != model,
    }
}

/// A worker still busy with an abandoned rewrite (timeout) or gone (crash) would make
/// every later rewrite wait; it is replaced.
pub fn replace_after(e: &ClientError) -> bool {
    matches!(e, ClientError::Timeout | ClientError::WorkerDied(_))
}

/// How long a rewrite may take before the light result is used instead: 20 seconds, and
/// more for a long dictation, but nobody waits longer than a minute for their text.
pub fn rewrite_timeout(text: &str) -> Duration {
    let extra = text.split_whitespace().count().saturating_sub(40) as u64 * 250;
    Duration::from_millis((20_000 + extra).min(60_000))
}

/// The same for selected text, which may be 3,000 characters and shows its progress.
pub fn touchup_timeout(text: &str) -> Duration {
    let extra = text.chars().count().saturating_sub(500) as u64 * 60;
    Duration::from_millis((60_000 + extra).min(210_000))
}

impl TextHost {
    pub fn status(&self) -> TextStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(TextStatus::Off)
    }

    fn set(&self, s: TextStatus) {
        if let Ok(mut g) = self.status.lock() {
            *g = s;
        }
    }

    pub fn loaded_model(&self) -> Option<String> {
        match self.status() {
            TextStatus::Ready { model, .. } | TextStatus::Loading { model } => Some(model),
            _ => None,
        }
    }

    fn touch(&self) {
        if let Ok(mut u) = self.used.lock() {
            *u = Instant::now();
        }
    }

    pub fn idle_secs(&self) -> u64 {
        self.used.lock().map_or(0, |u| u.elapsed().as_secs())
    }

    pub fn unload(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(k) = self.killer.lock().ok().and_then(|mut g| g.take()) {
            k.kill();
        }
        if let Ok(mut c) = self.client.try_lock() {
            *c = None;
        }
        self.set(TextStatus::Off);
    }

    /// Start a worker and load `dir` (blocking; call off the UI thread).
    pub fn load(&self, model: &str, dir: PathBuf) {
        self.touch();
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(k) = self.killer.lock().ok().and_then(|mut g| g.take()) {
            k.kill();
        }
        self.set(TextStatus::Loading {
            model: model.to_owned(),
        });
        let result = SttClient::spawn(WorkerSpec {
            exe: crate::engine::worker_exe(aural_engines::Engine::Parakeet),
            args: vec![],
        })
        .and_then(|mut c| {
            if let Ok(mut k) = self.killer.lock() {
                *k = Some(c.killer());
            }
            let label = c.load_text(dir, crate::engine::threads(), Duration::from_secs(180))?;
            Ok((c, label))
        });
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        match result {
            Ok((client, label)) => {
                *self.client.lock().unwrap_or_else(|p| p.into_inner()) = Some(client);
                self.set(TextStatus::Ready {
                    model: model.to_owned(),
                    label,
                });
            }
            Err(e) => self.set(TextStatus::Error {
                model: model.to_owned(),
                message: e.to_string(),
            }),
        }
    }

    /// Explicit selected-text editing reports failures instead of silently falling back.
    pub fn touchup(&self, text: &str) -> Result<String, String> {
        use aural_text::rewrite;
        self.touch();
        let mut guard = self
            .client
            .lock()
            .map_err(|_| "Writing helper is unavailable")?;
        let client = guard
            .as_mut()
            .ok_or("Download the writing helper and wait until it is ready in Writing settings.")?;
        let deadline = Instant::now() + touchup_timeout(text);
        let result = (|| {
            let mut output = String::new();
            for part in rewrite::touchup_parts(text) {
                let trimmed = part.trim();
                if trimmed.is_empty() {
                    output.push_str(part);
                    continue;
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(ClientError::Timeout);
                }
                let answer = client.generate(
                    rewrite::touchup_system(),
                    &rewrite::touchup_examples(),
                    &rewrite::user_prompt(trimmed),
                    rewrite::touchup_tokens(trimmed),
                    remaining,
                )?;
                let fixed =
                    rewrite::check_touchup(trimmed, &answer).map_err(ClientError::Engine)?;
                // Preserve whitespace outside the selected paragraph's words exactly.
                let leading = part.len() - part.trim_start().len();
                let trailing = part.trim_end().len();
                output.push_str(&part[..leading]);
                output.push_str(&fixed);
                output.push_str(&part[trailing..]);
            }
            Ok(output)
        })();
        match result {
            Ok(answer) => rewrite::check_with(
                text,
                &answer,
                rewrite::Allow {
                    words: true,
                    numbers: false,
                },
            )
            .map_err(|e| {
                format!("The writing helper's suggestion was rejected: {e}. Original text kept.")
            })
            .map(|_| answer),
            Err(e) => {
                if replace_after(&e) {
                    if let Some(k) = self.killer.lock().ok().and_then(|mut g| g.take()) {
                        k.kill();
                    }
                    *guard = None;
                    self.set(TextStatus::Off);
                }
                Err(format!("AI touch-up failed: {e}. Original text kept."))
            }
        }
    }

    /// The model's rewrite of `text`, or None when no model is ready or it failed. After
    /// a timeout or crash the worker is stopped and the status set to Off, so the next
    /// `reload_text_engine` starts a fresh one.
    pub fn rewrite(
        &self,
        text: &str,
        allow: aural_text::rewrite::Allow,
        style: aural_core::settings::AiStyle,
    ) -> Option<String> {
        use aural_core::settings::AiStyle;
        use aural_text::{rewrite, style as styles};
        let (system, examples, tokens) = match style {
            AiStyle::Mine => (
                rewrite::system(allow),
                rewrite::examples_for(allow),
                rewrite::max_tokens(text),
            ),
            _ => (
                styles::system(style),
                styles::examples(style),
                styles::max_tokens(text),
            ),
        };
        self.touch();
        // Woken by this dictation: give the load a moment rather than skip the rewrite.
        let deadline = Instant::now() + Duration::from_secs(10);
        while matches!(self.status(), TextStatus::Loading { .. }) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut guard = self.client.lock().ok()?;
        let client = guard.as_mut()?;
        let result = client.generate(
            &system,
            &examples,
            &rewrite::user_prompt(text),
            tokens,
            rewrite_timeout(text),
        );
        match result {
            Ok(t) => Some(t),
            Err(e) => {
                if replace_after(&e) {
                    if let Some(k) = self.killer.lock().ok().and_then(|mut g| g.take()) {
                        k.kill();
                    }
                    *guard = None;
                    self.set(TextStatus::Off);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aural_stt_protocol::client::ClientError;

    #[test]
    fn a_model_that_failed_to_start_is_not_retried_on_every_settings_change() {
        let failed = TextStatus::Error {
            model: "m".into(),
            message: "x".into(),
        };
        assert!(!needs_load(&failed, "m"));
        assert!(needs_load(&failed, "other"));
        assert!(needs_load(&TextStatus::Off, "m"));
        assert!(!needs_load(
            &TextStatus::Ready {
                model: "m".into(),
                label: "l".into()
            },
            "m"
        ));
    }

    #[test]
    fn longer_text_gets_more_time_up_to_a_limit() {
        let words = |n: usize| "word ".repeat(n);
        assert_eq!(rewrite_timeout(&words(10)).as_secs(), 20);
        assert_eq!(rewrite_timeout(&words(120)).as_secs(), 40);
        assert_eq!(rewrite_timeout(&words(5000)).as_secs(), 60);
        assert_eq!(touchup_timeout(&words(10)).as_secs(), 60);
        assert_eq!(touchup_timeout(&"x".repeat(3000)).as_secs(), 210);
    }

    #[test]
    fn a_rewrite_that_timed_out_or_crashed_replaces_the_worker() {
        assert!(replace_after(&ClientError::Timeout));
        assert!(replace_after(&ClientError::WorkerDied("x".into())));
        assert!(!replace_after(&ClientError::Engine("bad input".into())));
    }
}

#[cfg(test)]
mod touchup_integration {
    use super::*;
    #[test]
    #[ignore = "requires built ONNX worker and AURAL_TEST_LLM_DIR"]
    fn local_qwen_reviews_complete_paragraphs() {
        let host = TextHost::default();
        let worker = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("aural-stt-onnx.exe");
        let mut client = SttClient::spawn(WorkerSpec {
            exe: worker,
            args: vec![],
        })
        .unwrap();
        let label = client
            .load_text(
                PathBuf::from(std::env::var("AURAL_TEST_LLM_DIR").unwrap()),
                4,
                Duration::from_secs(180),
            )
            .unwrap();
        *host.killer.lock().unwrap() = Some(client.killer());
        *host.client.lock().unwrap() = Some(client);
        host.set(TextStatus::Ready {
            model: "test-local-qwen".into(),
            label,
        });
        let original = "me and sam was going to the shop. we has 42 dollars and needs to buy lunch.\n\ni dont think we should spends it all because we needs the bus fare home.";
        let started = std::time::Instant::now();
        let suggestion = host.touchup(original).unwrap();
        eprintln!(
            "Selected paragraph touch-up: {} ms; {suggestion}",
            started.elapsed().as_millis()
        );
        assert_ne!(suggestion, original);
        assert!(suggestion.contains("42"));
        assert!(
            suggestion.contains("\n\n"),
            "paragraph breaks were lost: {suggestion}"
        );
        assert!(suggestion.to_lowercase().contains("bus"));
        host.unload();
    }
}

/// Real audio through the real speech worker, Aural's text pipeline and the real writing
/// helper: everything a dictation does except the microphone and the keystrokes.
/// AURAL_E2E_WAVS (16 kHz mono .wav, each with its .txt), AURAL_E2E_STT (a whisper
/// .bin), AURAL_E2E_LLMS (name=folder;...). Workers sit next to the test's parent folder.
#[cfg(test)]
mod end_to_end {
    use super::*;
    use aural_core::settings::{AiStyle, CleanupMode, Settings};

    fn pcm(path: &std::path::Path) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        let (samples, _) = bytes[data..].as_chunks::<2>();
        samples
            .iter()
            .map(|&b| f32::from(i16::from_le_bytes(b)) / 32768.0)
            .collect()
    }

    fn worker(name: &str) -> SttClient {
        let exe = std::env::current_exe().unwrap();
        SttClient::spawn(WorkerSpec {
            exe: exe.parent().unwrap().parent().unwrap().join(name),
            args: vec![],
        })
        .unwrap()
    }

    #[test]
    #[ignore = "needs speech and writing models; see the module comment"]
    fn spoken_audio_is_typed_in_every_style() {
        let wavs = PathBuf::from(std::env::var("AURAL_E2E_WAVS").unwrap());
        let mut stt = worker("aural-stt-ggml.exe");
        stt.load(
            PathBuf::from(std::env::var("AURAL_E2E_STT").unwrap()),
            aural_engines::Engine::Whisper,
            aural_engines::Backend::Cpu,
            8,
            Duration::from_secs(120),
        )
        .unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&wavs)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "wav"))
            .collect();
        files.sort();
        let heard: Vec<(String, String)> = files
            .iter()
            .map(|f| {
                let said = std::fs::read_to_string(f.with_extension("txt")).unwrap();
                let got = stt.transcribe(&pcm(f), Duration::from_secs(120)).unwrap();
                (said.trim().to_owned(), got.trim().to_owned())
            })
            .collect();
        for (said, got) in &heard {
            println!("SPOKEN {said}\nHEARD  {got}");
        }
        for spec in std::env::var("AURAL_E2E_LLMS").unwrap().split(';') {
            let (name, dir) = spec.split_once('=').unwrap();
            let host = TextHost::default();
            let mut client = worker("aural-stt-onnx.exe");
            let label = client
                .load_text(PathBuf::from(dir), 8, Duration::from_secs(300))
                .unwrap();
            *host.killer.lock().unwrap() = Some(client.killer());
            *host.client.lock().unwrap() = Some(client);
            host.set(TextStatus::Ready {
                model: name.into(),
                label,
            });
            for style in [
                AiStyle::Mine,
                AiStyle::Casual,
                AiStyle::Formal,
                AiStyle::Concise,
            ] {
                let mut s = Settings::default();
                s.text.cleanup = CleanupMode::Ai;
                s.text.ai_style = style;
                for (_, got) in &heard {
                    let started = Instant::now();
                    let mut answer = None;
                    let p = crate::text::polish(&s, &Default::default(), "", got, |t, a, st| {
                        answer = host.rewrite(t, a, st);
                        answer.clone()
                    });
                    println!(
                        "ROW|{name}|{style:?}|{}|{}|{}|{}",
                        started.elapsed().as_millis(),
                        p.rewritten,
                        p.text,
                        if p.rewritten {
                            String::new()
                        } else {
                            answer.unwrap_or_default().replace('\n', " ")
                        },
                    );
                }
            }
            host.unload();
        }
    }
}
