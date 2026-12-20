// Mirrors the Rust types serialized by the Tauri commands (app/src-tauri/src/state.rs).

export type HotkeyMode = "push_to_talk" | "toggle";
export type PillPosition = "bottom" | "top";

export interface Settings {
  schema_version: number;
  hotkey: { keys: string[]; mode: HotkeyMode };
  audio: { device: string | null };
  stt: { active_model: string | null; active_variant: string | null; idle_unload_minutes: number };
  startup: { launch_at_login: boolean };
  ui: { pill_position: PillPosition; sounds: boolean };
  live: { enabled: boolean };
  text: {
    touchup: boolean;
    cleanup: CleanupMode;
    dictionary: boolean;
    ai_model: string | null;
    ai_reword_words: boolean;
    ai_reword_numbers: boolean;
    ai_style: AiStyle;
    review_rewrite: boolean;
  };
  apps: AppProfile[];
  history: { enabled: boolean; keep_days: number; stats: boolean };
  /** notify null: the one-time question has not been answered yet. */
  updates: { notify: boolean | null; last_check: number | null; skipped: string | null };
}

export type CleanupMode = "off" | "light" | "ai";
export type AiStyle = "mine" | "casual" | "formal" | "concise";

/** An AI rewrite waiting for approval. */
export interface Review {
  id: number;
  original: string;
  rewrite: string;
}
export type PasteShortcut = "ctrl_v" | "ctrl_shift_v" | "shift_insert";

/** Settings for one app by program file; null follows the general settings. */
export interface AppProfile {
  app: string;
  paste_shortcut?: PasteShortcut | null;
  cleanup: CleanupMode | null;
  dictionary: boolean | null;
  live: boolean | null;
  history: boolean | null;
}

export interface DictionaryEntry {
  write: string;
  heard: string[];
}

export interface Suggestion {
  heard: string;
  write: string;
  count: number;
}

export interface Words {
  entries: DictionaryEntry[];
  learned: { suggestions: Suggestion[]; dismissed: [string, string][] };
}

export interface TextModelStatus {
  id: string;
  name: string;
  description: string;
  size_bytes: number;
  min_ram_mb: number;
  license_id: string;
  attribution: string;
  state: "available" | "downloading" | "installed";
  downloaded: number;
  /** The model AI tidy-up and touch-up use now. */
  in_use: boolean;
}

export type TextEngineStatus =
  | { state: "off" }
  | { state: "loading"; model: string }
  | { state: "ready"; model: string; label: string }
  | { state: "error"; model: string; message: string };

export interface HistoryEntry {
  id: number;
  at: number;
  text: string;
  raw?: string;
  corrected?: string;
  app: string;
  variant: string;
  audio_ms: number;
  words: number;
}

export interface Totals {
  dictations: number;
  words: number;
  audio_ms: number;
}

export interface StatsSummary {
  all_time: Totals;
  last_7_days: Totals;
  today: Totals;
  words_per_minute: number | null;
  recent: [number, Totals][];
  variants: [string, number][];
  apps: [string, number][];
  live: number;
  cleaned: number;
}

/** Whether words show while you speak, for the model in use (app/src-tauri/src/live.rs). */
export type LiveStatus = "off" | "no_model" | "native" | "phrases" | "too_slow";

/** Live text shown above the pill while you speak. */
export interface LiveText {
  stable: string;
  tentative: string;
}

export type ModelState =
  | { kind: "available" }
  | { kind: "downloading"; downloaded: number; total: number }
  | { kind: "installed" }
  | { kind: "active" };

export interface ModelStatus {
  id: string;
  name: string;
  engine: "parakeet" | "whisper" | "moonshine";
  description: string;
  size_bytes: number;
  min_ram_mb: number;
  state: ModelState;
  removable: boolean;
  compatible: boolean;
  recommended: boolean;
  license_id: string;
  attribution: string;
  /** Variant ids, `"<model>@<backend>`". */
  variants: string[];
  runtime: "onnx" | "ggml";
  precision: string;
  /** No longer offered; listed only because it is installed. */
  retired: boolean;
}

export interface InputDevice {
  name: string;
  is_default: boolean;
}

export type EngineStatus =
  | { state: "no_model" }
  | { state: "loading"; model: string }
  | { state: "ready"; model: string; label: string; backend: string }
  | { state: "error"; model: string; message: string }
  /** Freed after a while unused; loads again while you speak. */
  | { state: "sleeping"; model: string };

export interface AppState {
  version: string;
  settings: Settings;
  hotkey_display: string;
  models: ModelStatus[];
  devices: InputDevice[];
  hardware: Hardware;
  engine: EngineStatus;
  mic_consent: "allowed" | "blocked";
  autostart: boolean;
  data_dir: string;
  notice: string | null;
  last_transcript_available: boolean;
  results: VariantResult[];
  labels: Record<string, Label[]>;
  hardware_test: HwTestStatus;
  live: LiveStatus;
  words: Words;
  text_models: TextModelStatus[];
  text_engine: TextEngineStatus;
  recent_apps: string[];
  history_count: number;
  touchup: TouchupPreview;
  review: Review | null;
  /** A newer Aural release found by the opt-in update check. */
  update: { version: string; summary: string } | null;
}

export type Verdict =
  | { verdict: "ok" }
  | { verdict: "warn"; message: string }
  | { verdict: "reject"; message: string };

export interface HotkeyCheck {
  display: string;
  verdict: Verdict;
}

export type PillState =
  | { state: "hidden" }
  | { state: "listening" }
  | { state: "processing" }
  | { state: "success" }
  | { state: "error"; error: string }
  /** Ended without text for an ordinary reason (held too briefly, cancelled, silent). */
  | { state: "notice"; error: string };

export interface PillView {
  state: PillState;
  label: string | null;
  /** Where the pill is, when it shows a live-text caption this time. */
  caption?: PillPosition | null;
}

export interface ProgressEvent {
  id: string;
  downloaded: number;
  total: number;
}

export type Backend = "cpu" | "vulkan" | "cuda" | "directml";

export interface Gpu {
  name: string;
  vendor: "nvidia" | "amd" | "intel" | "other";
  vram_mb: number;
  integrated: boolean;
  driver: string;
  luid: number;
}

export interface Hardware {
  cpu_name: string;
  total_ram_mb: number;
  free_ram_mb: number;
  logical_cores: number;
  physical_cores: number;
  avx2: boolean;
  avx512: boolean;
  gpus: Gpu[];
}

export interface RunMetrics {
  wer: number;
  words: number;
  p50_ms: number;
  p95_ms: number;
  rtf: number;
}

export type Stability = { state: "stable" } | { state: "unstable"; reason: string };

export interface VariantResult {
  variant: string;
  metrics: RunMetrics | null;
  load_ms: number;
  ram_mb: number;
  vram_mb: number | null;
  spread: number;
  passes: number;
  stability: Stability;
  measured: boolean;
  error: string | null;
}

export type Reason =
  | { kind: "no_gpu" }
  | { kind: "gpu_failed"; detail: string }
  | { kind: "not_enough_memory"; need_mb: number }
  | { kind: "not_enough_gpu_memory"; need_mb: number }
  | { kind: "too_slow" }
  | { kind: "too_many_mistakes" }
  | { kind: "unstable"; detail: string };

export type Label =
  | { label: "recommended" }
  | { label: "most_accurate" }
  | { label: "fastest" }
  | { label: "live_text" }
  | { label: "wont_work_well"; reason: Reason };

export type HwStep =
  | { step: "detecting" }
  | { step: "downloading_probes" }
  | { step: "calibrating"; backend: Backend }
  | { step: "measuring"; variant: string }
  | { step: "estimating" }
  | { step: "done" };

export interface HwTestStatus {
  running: boolean;
  step: HwStep | null;
  done: number;
  total: number;
  tested: boolean;
  stale: boolean;
  /** The two small test models are already on this PC. */
  test_models_installed: boolean;
  /** When the running check started (Unix ms). */
  started_at_ms: number | null;
  /** Test-model download progress in bytes, while downloading them. */
  download_done: number;
  download_total: number;
  /** When this PC was last checked (Unix ms). */
  tested_at_ms: number | null;
}

export interface TouchupPreview {
  id: number;
  phase: "" | "working" | "review" | "applying" | "error" | "done";
  original: string;
  target: string;
  suggestion: string;
  error: string | null;
}
