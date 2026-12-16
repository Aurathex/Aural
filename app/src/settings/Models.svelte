<script lang="ts">
  import { call } from "../lib/api";
  import { hardwareText, placeText, variantBackend } from "../lib/copy";
  import ModelRow from "../lib/ModelRow.svelte";
  import HardwareTest from "./HardwareTest.svelte";
  import type { AppState } from "../lib/types";

  let { app, update }: { app: AppState; update: (next: AppState) => void } = $props();
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function act(cmd: string, id: string) {
    error = null;
    busy = id;
    try {
      const next = await call<AppState | undefined>(cmd, { id });
      if (next) update(next);
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
  }

  const current = $derived(app.models.filter((m) => !m.retired));
  const retired = $derived(app.models.filter((m) => m.retired));
  // Where to switch from a retired model: the PC check's pick, else the default pick.
  const replacement = $derived.by(() => {
    const v = Object.entries(app.labels).find(([, ls]) => ls.some((l) => l.label === "recommended"))?.[0];
    if (v) return { variant: v, name: app.models.find((m) => m.id === v.split("@")[0])?.name ?? v };
    const m = app.models.find((x) => x.recommended);
    return m ? { variant: `${m.id}@cpu`, name: m.name } : null;
  });

  const idleChoices = [
    { minutes: 0, label: "Never" },
    { minutes: 5, label: "After 5 minutes" },
    { minutes: 10, label: "After 10 minutes" },
    { minutes: 30, label: "After 30 minutes" },
    { minutes: 60, label: "After 1 hour" },
  ];
  // How long the model in use takes to load again, as measured by the PC check.
  const reloadSeconds = $derived.by(() => {
    const v = app.settings.stt.active_variant;
    const r = v ? app.results.find((x) => x.variant === v) : undefined;
    return r && r.load_ms > 0 ? Math.max(1, Math.round(r.load_ms / 1000)) : null;
  });

  async function setIdle(minutes: number) {
    error = null;
    try {
      const next = await call<AppState | undefined>("save_settings", {
        settings: { ...app.settings, stt: { ...app.settings.stt, idle_unload_minutes: minutes } },
      });
      if (next) update(next);
    } catch (e) {
      error = String(e);
    }
  }

  async function switchTo(variant: string) {
    error = null;
    busy = variant;
    try {
      const id = variant.split("@")[0];
      const installed = app.models.find((m) => m.id === id)?.state.kind !== "available";
      const next = await call<AppState | undefined>(installed ? "use_variant" : "download_and_use", installed ? { id: variant } : { variant });
      if (next) update(next);
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
  }

  function engineLine(a: AppState): string {
    const e = a.engine;
    const where = a.settings.stt.active_variant
      ? placeText(variantBackend(a.settings.stt.active_variant)).replace("On", "on")
      : "";
    if (e.state === "ready") return `Ready · ${a.models.find((m) => m.id === e.model)?.name ?? e.label} ${where}`;
    if (e.state === "loading") return "Getting the model ready…";
    if (e.state === "sleeping") return `Resting to save memory · ${a.models.find((m) => m.id === e.model)?.name ?? e.model} loads again when you dictate`;
    if (e.state === "error") return "The model couldn't start. Choose another one below, or check your PC again.";
    return "No model yet. Download one to start dictating.";
  }
</script>

<div class="page">
  <h1>Models</h1>
  <p class="lede">Speech is turned into text on this PC. Models download once from Hugging Face and are checked before use.</p>

  <div class="summary">
    <span class="dot" class:ready={app.engine.state === "ready"} class:busy={app.engine.state === "loading"}></span>
    <span>{engineLine(app)}</span>
    <span class="hw">{hardwareText(app.hardware)}</span>
    {#if app.engine.state === "error"}
      <details class="tech"><summary>Technical details</summary>{app.engine.message}</details>
    {/if}
  </div>

  <HardwareTest {app} {update} />

  {#if error}
    <div class="callout" role="alert">
      <div class="text">That didn't work. Please try again.</div>
      <details class="tech"><summary>Technical details</summary>{error}</details>
    </div>
  {/if}

  <div class="rows">
    {#each current as m (m.id)}
      <ModelRow {m} {app} {busy} {act} />
    {/each}
  </div>

  <section class="idle" aria-labelledby="idle-title">
    <div class="text">
      <h2 id="idle-title">Free memory when not dictating</h2>
      <p class="muted">
        The speech model rests after this long without dictation and loads again when you press the hotkey, while you speak{#if reloadSeconds}
          (about {reloadSeconds} s on this PC){/if}.
      </p>
    </div>
    <select class="field" aria-label="Free memory when not dictating" value={app.settings.stt.idle_unload_minutes} onchange={(e) => setIdle(Number(e.currentTarget.value))}>
      {#each idleChoices as c (c.minutes)}<option value={c.minutes}>{c.label}</option>{/each}
    </select>
  </section>

  {#if retired.length}
    <section class="retired" aria-labelledby="retired-title">
      <h2 id="retired-title">Retired</h2>
      <p class="muted">
        These models are no longer offered: a newer one is faster or more accurate. They keep working until you switch.
      </p>
      <ul>
        {#each retired as m (m.id)}
          <li>
            <div class="text">
              <div class="name">{m.name}{#if m.state.kind === "active"} <span class="tag">In use</span>{/if}</div>
              <div class="desc">{m.description}</div>
            </div>
            <div class="actions">
              {#if replacement && m.state.kind === "active"}
                <button class="btn primary" disabled={busy === replacement.variant} onclick={() => switchTo(replacement!.variant)}>
                  Switch to {replacement.name}
                </button>
              {/if}
              {#if m.state.kind === "installed"}
                <button class="btn quiet" disabled={busy === m.id} onclick={() => act("remove_model", m.id)}>Delete</button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  <p class="foot muted">Removing a model frees its disk space; you can download it again at any time. The model in use can't be removed. Choose another first.</p>
</div>

<style>
  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    row-gap: 2px;
    margin: 0 0 16px;
    padding: 10px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .summary .hw { flex-basis: 100%; padding-left: 18px; color: var(--ink-3); font-size: 12px; }
  .summary details.tech { flex-basis: 100%; padding-left: 18px; color: var(--ink-3); font-size: 12px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; border: 1.5px solid var(--ink-3); flex: none; }
  .dot.ready { background: var(--ink); border-color: var(--ink); }
  .dot.busy { border-color: var(--ink); animation: pulse 1s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.3; } }
  .foot { margin-top: 16px; font-size: 12px; }
  .idle { display: flex; gap: 16px; align-items: center; justify-content: space-between; margin-top: 24px; padding: 12px 14px; border: 1px solid var(--line); border-radius: var(--radius); }
  .idle h2 { font-size: 14px; font-weight: 600; margin: 0 0 4px; }
  .idle p { margin: 0; font-size: 12.5px; }
  .idle select { flex: none; }
  .retired { margin-top: 24px; }
  .retired h2 { font-size: 14px; font-weight: 600; margin: 0 0 4px; }
  .retired ul { list-style: none; margin: 10px 0 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius); }
  .retired li { display: flex; gap: 12px; align-items: center; justify-content: space-between; padding: 12px 14px; }
  .retired li + li { border-top: 1px solid var(--line); }
  .retired .name { font-weight: 600; }
  .retired .desc { color: var(--ink-2); font-size: 12.5px; }
  .retired .actions { display: flex; gap: 8px; flex: none; }
  .tag { font-size: 11px; font-weight: 600; color: var(--ink-3); margin-left: 6px; }
</style>
