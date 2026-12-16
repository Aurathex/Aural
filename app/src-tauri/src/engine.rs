//! Owns the speech worker process for the active model. Loading happens on a
//! background thread; status is kept separately so the UI never waits on a load.

use aural_core::error::ErrorCode;
use aural_engines::live::{LiveMode, LiveText};
use aural_engines::{Backend, Engine};
use aural_models::{ModelEntry, ModelStore};
use aural_stt_protocol::client::{ClientError, SttClient, WorkerKiller, WorkerSpec};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EngineStatus {
    NoModel,
    Loading {
        model: String,
    },
    Ready {
        model: String,
        label: String,
        backend: String,
    },
    Error {
        model: String,
        message: String,
    },
    /// Freed after a while without dictation; loads again at the next hotkey press,
    /// while you speak.
    Sleeping {
        model: String,
    },
}

pub struct EngineHost {
    client: Mutex<Option<SttClient>>,
    /// Stops the current worker without waiting for `client` (held during a
    /// transcription); lives outside that lock on purpose.
    killer: Mutex<Option<WorkerKiller>>,
    status: Mutex<EngineStatus>,
    /// Bumped by every load/unload so a slow, superseded load can't install itself.
    generation: AtomicU64,
    /// Last dictation, for freeing memory when idle.
    last_used: Mutex<Instant>,
    /// The current load is a wake-up from Sleeping: dictation may already go ahead.
    waking: AtomicBool,
}

impl Default for EngineHost {
    fn default() -> Self {
        Self {
            client: Mutex::new(None),
            killer: Mutex::new(None),
            status: Mutex::new(EngineStatus::NoModel),
            generation: AtomicU64::new(0),
            last_used: Mutex::new(Instant::now()),
            waking: AtomicBool::new(false),
        }
    }
}

/// Worker executables are installed next to aural.exe (Tauri sidecars).
pub fn worker_exe(engine: Engine) -> PathBuf {
    let name = match engine {
        Engine::Parakeet | Engine::Moonshine | Engine::Cohere => "aural-stt-onnx.exe",
        Engine::Whisper => "aural-stt-ggml.exe",
    };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

pub fn threads() -> usize {
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    (logical / 2).saturating_sub(1).clamp(1, 8)
}

/// What the worker loads: the model folder (ONNX) or its single weights file (ggml).
pub fn model_path(entry: &ModelEntry, store: &ModelStore) -> PathBuf {
    match entry.engine {
        Engine::Parakeet | Engine::Moonshine | Engine::Cohere => store.dir(&entry.id),
        Engine::Whisper => store.dir(&entry.id).join(&entry.files[0].name),
    }
}

impl EngineHost {
    pub fn status(&self) -> EngineStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(EngineStatus::NoModel)
    }

    fn set_status(&self, s: EngineStatus) {
        if let Ok(mut g) = self.status.lock() {
            *g = s;
        }
    }

    pub fn mark_loading(&self, model: &str) {
        self.set_status(EngineStatus::Loading {
            model: model.to_owned(),
        });
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.status(), EngineStatus::Ready { .. })
    }

    /// A dictation can start: the model is ready, asleep (it wakes now), or waking.
    pub fn usable(&self) -> bool {
        match self.status() {
            EngineStatus::Ready { .. } | EngineStatus::Sleeping { .. } => true,
            EngineStatus::Loading { .. } => self.waking.load(Ordering::SeqCst),
            _ => false,
        }
    }

    pub fn is_sleeping(&self) -> bool {
        matches!(self.status(), EngineStatus::Sleeping { .. })
    }

    /// Marks the start of a wake-up load (the caller then reloads the model).
    pub fn begin_wake(&self) -> bool {
        let sleeping = self.is_sleeping();
        if sleeping {
            self.waking.store(true, Ordering::SeqCst);
        }
        sleeping
    }

    pub fn touch(&self) {
        *self.last_used.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
    }

    pub fn idle_secs(&self) -> u64 {
        self.last_used
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .elapsed()
            .as_secs()
    }

    /// Free the model's memory but remember it, so the next dictation reloads it.
    /// Only a ready model sleeps. Returns whether it did.
    pub fn sleep(&self) -> bool {
        let EngineStatus::Ready { model, .. } = self.status() else {
            return false;
        };
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.stop_current();
        if let Ok(mut c) = self.client.try_lock() {
            *c = None;
        }
        self.set_status(EngineStatus::Sleeping { model });
        true
    }

    /// While a wake-up load runs, wait for it (at most `timeout`) so the recording
    /// is transcribed instead of failing with "No model".
    fn wait_awake(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline
            && matches!(
                self.status(),
                EngineStatus::Loading { .. } | EngineStatus::Sleeping { .. }
            )
            && self.waking.load(Ordering::SeqCst)
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Kill the current worker immediately; a transcription in progress ends with an
    /// error instead of being waited for.
    fn stop_current(&self) {
        if let Some(k) = self.killer.lock().ok().and_then(|mut g| g.take()) {
            k.kill();
        }
    }

    /// Stop the worker and free the model's memory. Never blocks on a transcription
    /// or a load in progress.
    pub fn unload(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.waking.store(false, Ordering::SeqCst);
        self.stop_current();
        if let Ok(mut c) = self.client.try_lock() {
            *c = None;
        }
        self.set_status(EngineStatus::NoModel);
    }

    /// Start a fresh worker for `entry` on `backend` and load it (blocking; call off the
    /// UI thread). The client lock is only taken briefly to swap workers, never during
    /// the load. Returns this load's error message when it failed and is still the latest
    /// load (so a caller never blames this variant for a newer load's failure).
    pub fn load(&self, entry: &ModelEntry, backend: Backend, store: &ModelStore) -> Option<String> {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.stop_current();
        self.set_status(EngineStatus::Loading {
            model: entry.id.clone(),
        });
        let model_path = model_path(entry, store);
        let spawned = SttClient::spawn(WorkerSpec {
            exe: worker_exe(entry.engine),
            args: vec![],
        });
        let result = spawned.and_then(|mut c| {
            if let Ok(mut k) = self.killer.lock() {
                *k = Some(c.killer());
            }
            c.load(
                model_path,
                entry.engine,
                backend,
                threads(),
                Duration::from_secs(180),
            )?;
            Ok(c)
        });
        if self.generation.load(Ordering::SeqCst) != generation {
            return None; // superseded by a newer load or an unload; drop this worker
        }
        self.waking.store(false, Ordering::SeqCst);
        self.touch();
        match result {
            Ok(client) => {
                self.set_status(EngineStatus::Ready {
                    model: entry.id.clone(),
                    label: client.label().unwrap_or(&entry.name).to_owned(),
                    backend: client.backend().unwrap_or("cpu").to_owned(),
                });
                let mut guard = self.client.lock().unwrap_or_else(|p| p.into_inner());
                *guard = Some(client);
            }
            Err(e) => {
                let message = e.to_string();
                self.set_status(EngineStatus::Error {
                    model: entry.id.clone(),
                    message: message.clone(),
                });
                return Some(message);
            }
        }
        None
    }

    fn with_client<T>(
        &self,
        f: impl FnOnce(&mut SttClient) -> Result<T, ClientError>,
    ) -> Result<T, ErrorCode> {
        let mut guard = self.client.lock().map_err(|_| ErrorCode::EngineFailed)?;
        let client = guard.as_mut().ok_or(ErrorCode::NoModel)?;
        f(client).map_err(|e| match e {
            ClientError::NotLoaded | ClientError::Stopped => ErrorCode::NoModel,
            _ => ErrorCode::EngineFailed,
        })
    }

    pub fn live_begin(&self) -> Result<LiveMode, ErrorCode> {
        self.touch();
        self.with_client(|c| c.live_begin(Duration::from_secs(10)))
    }

    pub fn live_push(&self, pcm: &[f32]) -> Result<LiveText, ErrorCode> {
        self.with_client(|c| c.live_push(pcm, Duration::from_secs(30)))
    }

    /// `seconds`: length of the whole recording, for the timeout.
    pub fn live_end(&self, pcm: &[f32], seconds: u64) -> Result<String, ErrorCode> {
        self.with_client(|c| c.live_end(pcm, Duration::from_secs(30 + 2 * seconds)))
    }

    pub fn live_cancel(&self) {
        let _ = self.with_client(|c| {
            c.live_cancel();
            Ok(())
        });
    }

    pub fn transcribe(&self, pcm: &[f32]) -> Result<String, ErrorCode> {
        self.touch();
        self.wait_awake(Duration::from_secs(120));
        let mut guard = self.client.lock().map_err(|_| ErrorCode::EngineFailed)?;
        let client = guard.as_mut().ok_or(ErrorCode::NoModel)?;
        let seconds = pcm.len() as u64 / 16_000;
        let timeout = Duration::from_secs(30 + 2 * seconds);
        client.transcribe(pcm, timeout).map_err(|e| match e {
            ClientError::NotLoaded | ClientError::Stopped => ErrorCode::NoModel,
            _ => ErrorCode::EngineFailed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> EngineHost {
        let e = EngineHost::default();
        e.set_status(EngineStatus::Ready {
            model: "parakeet".into(),
            label: "Parakeet".into(),
            backend: "cpu".into(),
        });
        e
    }

    #[test]
    fn a_ready_model_sleeps_and_stays_usable_for_the_next_dictation() {
        let e = ready();
        assert!(e.sleep());
        assert_eq!(
            e.status(),
            EngineStatus::Sleeping {
                model: "parakeet".into()
            }
        );
        assert!(e.usable(), "the hotkey must still start a dictation");
        assert!(e.begin_wake());
        e.mark_loading("parakeet");
        assert!(e.usable(), "a waking model accepts the dictation");
    }

    #[test]
    fn only_a_ready_model_sleeps() {
        let e = EngineHost::default();
        assert!(!e.sleep());
        e.mark_loading("x");
        assert!(!e.sleep());
        assert!(!e.usable(), "an ordinary load still says no model yet");
    }

    #[test]
    fn transcribing_after_sleep_without_a_wake_fails_fast_as_no_model() {
        let e = ready();
        e.sleep();
        let t = Instant::now();
        assert_eq!(e.transcribe(&[0.0; 16]), Err(ErrorCode::NoModel));
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn use_resets_the_idle_clock() {
        let e = EngineHost::default();
        *e.last_used.lock().unwrap() = Instant::now() - Duration::from_secs(700);
        assert!(e.idle_secs() >= 700);
        e.touch();
        assert!(e.idle_secs() < 5);
    }
}
