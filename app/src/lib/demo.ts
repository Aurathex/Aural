// Demo backend used only when the UI runs in a plain browser (design review and
// screenshots). It never runs inside the app. Model data mirrors the real catalog.
// Scenarios: `?pc=gpu` (default: RTX 4070 laptop) or `?pc=cpu` (8 GB laptop, no
// graphics card); add `&fresh` for a PC that has never been checked.

import type {
  AppState,
  Backend,
  DictionaryEntry,
  Hardware,
  HistoryEntry,
  HotkeyCheck,
  HwStep,
  Label,
  ModelStatus,
  Settings,
  StatsSummary,
  Totals,
  VariantResult,
} from "./types";

type Handler = (payload: unknown) => void;
const handlers = new Map<string, Set<Handler>>();

function emit(event: string, payload: unknown) {
  handlers.get(event)?.forEach((h) => h(payload));
}

const params = typeof location === "undefined" ? new URLSearchParams() : new URLSearchParams(location.search);
const gpuPc = params.get("pc") !== "cpu";
const fresh = params.has("fresh");

const settings: Settings = {
  schema_version: 1,
  hotkey: { keys: ["Ctrl", "Win"], mode: "push_to_talk" },
  audio: { device: null },
  stt: { active_model: null, active_variant: null, idle_unload_minutes: 10 },
  startup: { launch_at_login: false },
  ui: { pill_position: "bottom", sounds: true },
  live: { enabled: true },
  text: { touchup: true, cleanup: "light", dictionary: true, ai_model: null, ai_reword_words: false, ai_reword_numbers: false, ai_style: "mine", review_rewrite: false },
  apps: [{ app: "windowsterminal.exe", cleanup: "off", dictionary: null, live: null, history: null }],
  history: { enabled: true, keep_days: 30, stats: true },
  updates: { notify: params.has("ask-updates") ? null : true, last_check: null, skipped: null },
};

function model(
  id: string,
  name: string,
  engine: ModelStatus["engine"],
  description: string,
  size_bytes: number,
  min_ram_mb: number,
  backends: Backend[],
  license_id: string,
  precision: string,
): ModelStatus {
  return {
    id,
    name,
    engine,
    description,
    size_bytes,
    min_ram_mb,
    state: { kind: "available" },
    removable: false,
    compatible: true,
    recommended: false,
    license_id,
    attribution: `${name} (${license_id}).`,
    variants: backends.map((b) => `${id}@${b}`),
    runtime: engine === "whisper" ? "ggml" : "onnx",
    precision,
    retired: false,
  };
}

const models: ModelStatus[] = [
  model("parakeet-tdt-0.6b-v2-int8", "Parakeet TDT 0.6B v2", "parakeet", "Very accurate for English. Quick on most modern PCs.", 661_331_448, 2048, ["cpu", "directml"], "CC-BY-4.0", "int8"),
  model("parakeet-tdt-0.6b-v3-int8", "Parakeet TDT 0.6B v3", "parakeet", "Newer Parakeet that also understands 24 other European languages. Very accurate.", 670_619_706, 2048, ["cpu", "directml"], "CC-BY-4.0", "int8"),
  model("moonshine-streaming-small", "Moonshine Streaming small", "moonshine", "Shows your words while you speak. Light on memory.", 275_000_000, 768, ["cpu"], "MIT", "int8"),
  model("whisper-large-v3-turbo-q5", "Whisper large-v3 turbo", "whisper", "Whisper's large model, sped up. Very accurate; works best with a graphics card.", 574_041_195, 1536, ["cpu", "vulkan"], "MIT", "q5_0"),
  // Retired in 0.3.5; listed because this demo PC still has it.
  { ...model("whisper-small.en-q8", "Whisper small.en", "whisper", "Good accuracy, lighter on memory.", 264_477_561, 1024, ["cpu", "vulkan"], "MIT", "q8_0"), retired: true, state: { kind: "installed" }, removable: true },
];

function result(variant: string, wer: number, p50: number, ram: number, vram: number | null, measured: boolean, load = 1500): VariantResult {
  return {
    variant,
    metrics: { wer, words: measured ? 396 : 0, p50_ms: p50, p95_ms: Math.round(p50 * 1.5), rtf: p50 / 7700 },
    load_ms: load,
    ram_mb: ram,
    vram_mb: vram,
    spread: 1.5,
    passes: measured ? 3 : 0,
    stability: { state: "stable" },
    measured,
    error: null,
  };
}

const R = "recommended", A = "most_accurate", F = "fastest";
const L = (...ls: string[]) => ls.map((label) => ({ label }) as Label);
const slow: Label[] = [{ label: "wont_work_well", reason: { kind: "too_slow" } }];
const noGpu: Label[] = [{ label: "wont_work_well", reason: { kind: "no_gpu" } }];

const hardware: Hardware = gpuPc
  ? {
      cpu_name: "Intel(R) Core(TM) Ultra 9 185H",
      total_ram_mb: 15_770,
      free_ram_mb: 6_200,
      logical_cores: 22,
      physical_cores: 16,
      avx2: true,
      avx512: false,
      gpus: [
        { name: "NVIDIA GeForce RTX 4070 Laptop GPU", vendor: "nvidia", vram_mb: 7_948, integrated: false, driver: "32.0.16.1714", luid: 1 },
        { name: "Intel(R) Arc(TM) Graphics", vendor: "intel", vram_mb: 2_048, integrated: true, driver: "32.0.101.8132", luid: 2 },
      ],
    }
  : {
      cpu_name: "Intel(R) Core(TM) i5-1135G7",
      total_ram_mb: 7_900,
      free_ram_mb: 3_600,
      logical_cores: 8,
      physical_cores: 4,
      avx2: true,
      avx512: true,
      gpus: [{ name: "Intel(R) Iris(R) Xe Graphics", vendor: "intel", vram_mb: 128, integrated: true, driver: "31.0.101.5186", luid: 1 }],
    };

const results: VariantResult[] = gpuPc
  ? [
      result("parakeet-tdt-0.6b-v2-int8@cpu", 0.005, 350, 772, null, true, 1858),
      result("parakeet-tdt-0.6b-v2-int8@directml", 0.005, 664, 769, 1001, true, 3021),
      result("parakeet-tdt-0.6b-v3-int8@cpu", 0.012, 320, 900, null, false),
      result("parakeet-tdt-0.6b-v3-int8@directml", 0.012, 610, 900, 1100, false),
      result("moonshine-streaming-small@cpu", 0.03, 300, 420, null, false),
      result("whisper-large-v3-turbo-q5@cpu", 0.02, 15_200, 1004, null, false),
      result("whisper-large-v3-turbo-q5@vulkan", 0.004, 310, 620, 1200, false),
    ]
  : [
      result("parakeet-tdt-0.6b-v2-int8@cpu", 0.005, 460, 772, null, true, 2600),
      result("parakeet-tdt-0.6b-v3-int8@cpu", 0.012, 430, 900, null, false),
      result("moonshine-streaming-small@cpu", 0.03, 420, 420, null, false),
      result("whisper-large-v3-turbo-q5@cpu", 0.02, 21_000, 1004, null, false),
    ];

const labels: Record<string, Label[]> = gpuPc
  ? {
      "parakeet-tdt-0.6b-v2-int8@cpu": L(R, F),
      "parakeet-tdt-0.6b-v2-int8@directml": [],
      "parakeet-tdt-0.6b-v3-int8@cpu": [],
      "parakeet-tdt-0.6b-v3-int8@directml": [],
      "moonshine-streaming-small@cpu": L("live_text"),
      "whisper-large-v3-turbo-q5@cpu": slow,
      "whisper-large-v3-turbo-q5@vulkan": L(A),
    }
  : {
      "parakeet-tdt-0.6b-v2-int8@cpu": L(R, A, F),
      "parakeet-tdt-0.6b-v2-int8@directml": noGpu,
      "parakeet-tdt-0.6b-v3-int8@cpu": [],
      "parakeet-tdt-0.6b-v3-int8@directml": noGpu,
      "moonshine-streaming-small@cpu": L("live_text"),
      "whisper-large-v3-turbo-q5@cpu": slow,
      "whisper-large-v3-turbo-q5@vulkan": noGpu,
    };

if (!fresh) {
  const pk = models[0]!;
  pk.state = { kind: "active" };
  settings.stt.active_model = pk.id;
  settings.stt.active_variant = `${pk.id}@cpu`;
}

const state: AppState = {
  version: "0.3.1",
  settings,
  hotkey_display: "Ctrl + Win",
  models,
  devices: [
    { name: "Microphone Array (Realtek Audio)", is_default: true },
    { name: "Headset Microphone (USB Audio)", is_default: false },
  ],
  hardware,
  engine: fresh
    ? { state: "no_model" }
    : { state: "ready", model: models[0]!.id, label: models[0]!.name, backend: "cpu" },
  mic_consent: "allowed",
  autostart: false,
  data_dir: "C:\\Users\\you\\AppData\\Local\\com.aurathex.aural",
  notice: null,
  last_transcript_available: false,
  results: fresh ? [] : results,
  labels: fresh ? {} : labels,
  hardware_test: {
    running: false,
    step: null,
    done: 0,
    total: 0,
    tested: !fresh,
    stale: false,
    test_models_installed: !fresh,
    started_at_ms: null,
    download_done: 0,
    download_total: 0,
    tested_at_ms: fresh ? null : Date.now() - 3 * 86_400_000,
  },
  live: "phrases",
  words: {
    entries: [
      { write: "Aurathex", heard: ["aura thex", "or a thex"] },
      { write: "Kubernetes", heard: [] },
    ],
    learned: { suggestions: [{ heard: "kate", write: "Cate", count: 2 }], dismissed: [] },
  },
  text_models: [
    {
      id: "gemma-4-e2b-it-q4",
      name: "Writing helper (best)",
      description: "Rewrites in a casual, formal or concise style. About 2 to 5 seconds per sentence on a fast processor, much longer on a slow one.",
      size_bytes: 3_646_000_000,
      min_ram_mb: 2048,
      license_id: "Apache-2.0",
      attribution: "Gemma 4 E2B by Google DeepMind, Apache License 2.0.",
      state: "available",
      downloaded: 0,
      in_use: false,
    },
    {
      id: "qwen2.5-0.5b-instruct-q4",
      name: "Writing helper (small)",
      description: "Tidies punctuation, capitals and hesitations on this PC. About 1 second per sentence on a modern processor.",
      size_bytes: 793_189_171,
      min_ram_mb: 1536,
      license_id: "Apache-2.0",
      attribution: "Qwen2.5-0.5B-Instruct by the Qwen team, Alibaba Cloud, Apache License 2.0.",
      state: "available",
      downloaded: 0,
      in_use: false,
    },
  ],
  text_engine: { state: "off" },
  recent_apps: ["slack.exe", "outlook.exe", "code.exe", "windowsterminal.exe"],
  history_count: 3,
  update: null,
  touchup: { id: 0, phase: "", original: "", target: "", suggestion: "", error: null },
  review: new URLSearchParams(location.search).has("review") ? { id: 1, original: "Hey so me and Sam was gonna send it Friday.", rewrite: "Sam and I were going to send it on Friday." } : null,
};

const now = Math.floor(Date.now() / 1000);
const history: HistoryEntry[] = [
  { id: 3, at: now - 120, text: "Can you send me the Q3 report by Tuesday?", app: "outlook.exe", variant: "parakeet-tdt-0.6b-v2-int8@cpu", audio_ms: 3200, words: 9 },
  { id: 2, at: now - 3600, text: "Deploy is done, checking the logs now.", raw: "um deploy is done checking the logs now", app: "slack.exe", variant: "parakeet-tdt-0.6b-v2-int8@cpu", audio_ms: 2600, words: 7 },
  { id: 1, at: now - 86400 * 2, text: "Email or a thex about the website.", corrected: "Email Aurathex about the website.", app: "outlook.exe", variant: "parakeet-tdt-0.6b-v2-int8@cpu", audio_ms: 2900, words: 6 },
];

const day = Math.floor(now / 86400);
const summary: StatsSummary = {
  all_time: { dictations: 214, words: 3890, audio_ms: 1_512_000 },
  last_7_days: { dictations: 41, words: 702, audio_ms: 280_000 },
  today: { dictations: 6, words: 88, audio_ms: 36_000 },
  words_per_minute: 154.4,
  recent: Array.from({ length: 14 }, (_, i) => [day - 13 + i, { dictations: (i * 7) % 11, words: ((i * 7) % 11) * 17, audio_ms: 0 }] as [number, Totals]),
  variants: [["parakeet-tdt-0.6b-v2-int8@cpu", 190], ["moonshine-streaming-small@cpu", 24]],
  apps: [["slack.exe", 102], ["outlook.exe", 71], ["code.exe", 41]],
  live: 180,
  cleaned: 97,
};

let levelTimer: number | undefined;
let testTimer: number | undefined;

function runTest(allowDownload: boolean) {
  const steps: HwStep[] = [
    { step: "detecting" },
    ...(allowDownload ? [{ step: "downloading_probes" } as HwStep] : []),
    { step: "calibrating", backend: "cpu" },
    ...(gpuPc ? [{ step: "calibrating", backend: "vulkan" } as HwStep] : []),
    { step: "measuring", variant: `${models[0]!.id}@cpu` },
    { step: "estimating" },
  ];
  let i = 0;
  state.hardware_test = {
    ...state.hardware_test,
    running: true,
    step: steps[0]!,
    done: 0,
    total: steps.length,
    started_at_ms: Date.now(),
    download_done: 0,
    download_total: allowDownload ? 75_000_000 : 0,
  };
  testTimer = window.setInterval(() => {
    i++;
    if (i >= steps.length) {
      window.clearInterval(testTimer);
      state.results = results;
      state.labels = allowDownload ? labels : {};
      state.hardware_test = {
        running: false,
        step: { step: "done" },
        done: 0,
        total: 0,
        tested: true,
        stale: false,
        test_models_installed: allowDownload,
        started_at_ms: null,
        download_done: 0,
        download_total: 0,
        tested_at_ms: Date.now(),
      };
      emit("state-changed", structuredClone(state));
      return;
    }
    const downloading = steps[i]!.step === "downloading_probes";
    state.hardware_test = {
      ...state.hardware_test,
      step: steps[i]!,
      done: i,
      download_done: downloading ? 40_000_000 : state.hardware_test.download_total,
    };
    emit("hwtest-progress", structuredClone(state.hardware_test));
  }, 900);
}

export const demo = {
  on(event: string, handler: Handler): () => void {
    if (!handlers.has(event)) handlers.set(event, new Set());
    handlers.get(event)!.add(handler);
    return () => handlers.get(event)?.delete(handler);
  },

  async call<T>(cmd: string, raw?: Record<string, unknown>): Promise<T> {
    // Like Tauri, pass plain data (the UI may hand over reactive proxies).
    const args = raw === undefined ? undefined : (JSON.parse(JSON.stringify(raw)) as Record<string, unknown>);
    switch (cmd) {
      case "get_state":
      case "set_update_notify":
        state.settings.updates.notify = Boolean(args?.on);
        state.update = args?.on ? { version: "0.3.6", summary: "Demo: a newer version with smaller fixes." } : null;
        emit("state-changed", structuredClone(state));
        return structuredClone(state) as T;
      case "skip_update":
        if (state.update) state.settings.updates.skipped = state.update.version;
        state.update = null;
        emit("state-changed", structuredClone(state));
        return structuredClone(state) as T;
      case "open_releases":
        return undefined as T;
      case "dismiss_notice":
        return structuredClone(state) as T;
      case "check_hotkey": {
        const keys = (args?.keys as string[]) ?? [];
        const display = keys.join(" + ");
        const r: HotkeyCheck =
          keys.length === 1 && ["Ctrl", "Alt", "Shift", "Win"].includes(keys[0]!)
            ? { display, verdict: { verdict: "reject", message: "A single modifier is used by too many shortcuts." } }
            : { display, verdict: { verdict: "ok" } };
        return r as T;
      }
      case "save_settings": {
        Object.assign(state.settings, args?.settings as Settings);
        state.hotkey_display = state.settings.hotkey.keys.join(" + ");
        state.autostart = state.settings.startup.launch_at_login;
        return structuredClone(state) as T;
      }
      case "start_hardware_test":
        runTest(Boolean(args?.allowProbeDownload));
        return structuredClone(state) as T;
      case "cancel_hardware_test":
        window.clearInterval(testTimer);
        state.hardware_test = { ...state.hardware_test, running: false, step: null };
        emit("state-changed", structuredClone(state));
        return undefined as T;
      case "download_and_use":
      case "download_model": {
        const variant = (args?.variant as string | undefined) ?? null;
        const m = state.models.find((x) => x.id === (variant?.split("@")[0] ?? args?.id));
        if (m) {
          let done = 0;
          m.state = { kind: "downloading", downloaded: 0, total: m.size_bytes };
          const t = window.setInterval(() => {
            done = Math.min(m.size_bytes, done + m.size_bytes / 25);
            emit("model-progress", { id: m.id, downloaded: done, total: m.size_bytes });
            if (done >= m.size_bytes) {
              window.clearInterval(t);
              if (variant) {
                for (const o of state.models) if (o.state.kind === "active") o.state = { kind: "installed" };
                state.settings.stt.active_model = null;
              }
              m.state = state.settings.stt.active_model ? { kind: "installed" } : { kind: "active" };
              m.removable = m.state.kind === "installed";
              if (!state.settings.stt.active_model) {
                state.settings.stt.active_model = m.id;
                state.settings.stt.active_variant = variant ?? `${m.id}@cpu`;
                state.engine = { state: "ready", model: m.id, label: m.name, backend: "cpu" };
              }
              emit("state-changed", structuredClone(state));
            }
          }, 120);
        }
        return structuredClone(state) as T;
      }
      case "use_variant": {
        const variant = args?.id as string;
        const id = variant.split("@")[0] ?? variant;
        for (const m of state.models) {
          if (m.state.kind === "active") { m.state = { kind: "installed" }; m.removable = true; }
          if (m.id === id) { m.state = { kind: "active" }; m.removable = false; }
        }
        state.settings.stt.active_model = id;
        state.settings.stt.active_variant = variant;
        return structuredClone(state) as T;
      }
      case "remove_model": {
        const m = state.models.find((x) => x.id === args?.id);
        if (m) { m.state = { kind: "available" }; m.removable = false; }
        return structuredClone(state) as T;
      }
      case "mic_test_start":
        levelTimer = window.setInterval(() => {
          const t = performance.now() / 300;
          emit("mic-levels", Array.from({ length: 12 }, (_, i) => Math.max(0, 0.55 + 0.4 * Math.sin(t + i * 0.7) - i * 0.03)));
        }, 33);
        return undefined as T;
      case "mic_test_stop":
        window.clearInterval(levelTimer);
        return undefined as T;
      case "history_search": {
        const q = String(args?.query ?? "").toLowerCase().split(/\s+/).filter(Boolean);
        return history.filter((e) => q.every((w) => `${e.text} ${e.corrected ?? ""} ${e.app}`.toLowerCase().includes(w))) as T;
      }
      case "history_delete": {
        const i = history.findIndex((e) => e.id === args?.id);
        if (i >= 0) history.splice(i, 1);
        state.history_count = history.length;
        return undefined as T;
      }
      case "history_clear":
        history.length = 0;
        state.history_count = 0;
        return undefined as T;
      case "history_correct": {
        const e = history.find((x) => x.id === args?.id);
        if (e) e.corrected = String(args?.text);
        return structuredClone(state) as T;
      }
      case "stats_summary":
        return structuredClone(summary) as T;
      case "set_dictionary":
        state.words.entries = args?.entries as DictionaryEntry[];
        return structuredClone(state) as T;
      case "accept_suggestion": {
        const [s] = state.words.learned.suggestions.splice(Number(args?.index), 1);
        if (s) state.words.entries.push({ write: s.write, heard: s.heard.toLowerCase() === s.write.toLowerCase() ? [] : [s.heard] });
        return structuredClone(state) as T;
      }
      case "dismiss_suggestion":
        state.words.learned.suggestions.splice(Number(args?.index), 1);
        return structuredClone(state) as T;
      case "reset_learning":
        state.words.learned = { suggestions: [], dismissed: [] };
        return structuredClone(state) as T;
      case "download_text_model": {
        const m = state.text_models.find((x) => x.id === args?.id);
        if (m) {
          m.state = "downloading";
          const t = window.setInterval(() => {
            m.downloaded = Math.min(m.size_bytes, m.downloaded + m.size_bytes / 20);
            emit("text-model-progress", { id: m.id, downloaded: m.downloaded, total: m.size_bytes });
            if (m.downloaded >= m.size_bytes) {
              window.clearInterval(t);
              m.state = "installed";
              state.settings.text.ai_model = m.id;
              state.text_engine = { state: "ready", model: m.id, label: "Qwen/Qwen2.5-0.5B-Instruct" };
              emit("state-changed", structuredClone(state));
            }
          }, 120);
        }
        return structuredClone(state) as T;
      }
      case "remove_text_model": {
        const m = state.text_models.find((x) => x.id === args?.id);
        if (m) { m.state = "available"; m.downloaded = 0; }
        state.text_engine = { state: "off" };
        return structuredClone(state) as T;
      }
      default:
        return undefined as T;
    }
  },
};
