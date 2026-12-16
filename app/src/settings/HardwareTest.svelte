<script lang="ts">
  import { onDestroy } from "svelte";
  import { call } from "../lib/api";
  import { backgroundMeasuring, recheckChoices, stepText } from "../lib/copy";
  import {
    accuracyText,
    progress,
    recommendationCard,
    remainingSeconds,
    stageIndex,
    STAGES,
    waitText,
    type CardOption,
  } from "../lib/hwcard";
  import type { AppState } from "../lib/types";

  let { app, update }: { app: AppState; update: (next: AppState) => void } = $props();
  let error = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let now = $state(Date.now());
  const tick = window.setInterval(() => (now = Date.now()), 1000);
  onDestroy(() => window.clearInterval(tick));

  const t = $derived(app.hardware_test);
  const modelName = (variant: string) => app.models.find((m) => m.id === variant.split("@")[0])?.name;

  const stage = $derived(stageIndex(t.step));
  const detail = $derived(t.step ? stepText(t.step, t.step.step === "measuring" ? modelName(t.step.variant) : undefined) : "Getting ready…");
  const fraction = $derived(progress(t));
  const elapsed = $derived(t.started_at_ms ? Math.max(0, Math.round((now - t.started_at_ms) / 1000)) : 0);
  const left = $derived(remainingSeconds(fraction, elapsed));
  const mb = (bytes: number) => Math.round(bytes / 1_000_000);

  const card = $derived(
    recommendationCard({
      models: app.models,
      results: app.results,
      labels: app.labels,
      activeVariant: app.settings.stt.active_variant,
    }),
  );
  const ready = $derived(card?.main.action === "in_use" && app.engine.state === "ready");
  const testedOn = $derived(t.tested_at_ms ? new Date(t.tested_at_ms).toLocaleDateString(undefined, { dateStyle: "medium" }) : null);

  const background = $derived(
    backgroundMeasuring(t, t.step?.step === "measuring" ? modelName(t.step.variant) : undefined),
  );

  const clock = (s: number) => (s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${String(s % 60).padStart(2, "0")} s`);

  async function start(allowDownload: boolean) {
    error = null;
    try {
      update(await call<AppState>("start_hardware_test", { allowProbeDownload: allowDownload }));
    } catch (e) {
      error = String(e);
    }
  }

  async function act(o: CardOption) {
    error = null;
    busy = o.variant;
    try {
      const cmd = o.action === "use" ? "use_variant" : "download_and_use";
      const args = o.action === "use" ? { id: o.variant } : { variant: o.variant };
      const next = await call<AppState | undefined>(cmd, args);
      if (next) update(next);
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
  }

  const cancel = () => call("cancel_hardware_test");
</script>

{#snippet facts(o: CardOption)}
  <dl class="facts">
    <div><dt>Wait</dt><dd>{waitText(o.waitMs)}</dd></div>
    <div><dt>Accuracy</dt><dd>{accuracyText(o.wer)}</dd></div>
    <div><dt>Download</dt><dd class="num">{o.sizeMb} MB</dd></div>
  </dl>
{/snippet}

{#snippet action(o: CardOption, primary: boolean)}
  {#if o.action === "in_use"}
    <span class="in-use">In use</span>
  {:else if o.action === "downloading"}
    <div class="bar" role="progressbar" aria-label={`Downloading ${o.name}`} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(o.progress * 100)}>
      <span style:width={`${Math.round(o.progress * 100)}%`}></span>
    </div>
    <span class="num pct">{Math.round(o.progress * 100)}%</span>
  {:else}
    <button class="btn" class:primary disabled={busy === o.variant} onclick={() => act(o)}>
      {o.action === "use" ? "Use this model" : "Download and use"}
    </button>
  {/if}
{/snippet}

<section class="card" aria-labelledby="hwtest-title">
  {#if t.running}
    <h2 id="hwtest-title">Testing your PC</h2>
    <ol class="stepper" aria-label="Test steps">
      {#each STAGES as s, i (s)}
        <li class:done={i < stage} class:current={i === stage} aria-current={i === stage ? "step" : undefined}>
          <span class="dot" aria-hidden="true"></span>{s}
        </li>
      {/each}
    </ol>
    <div class="bar big" role="progressbar" aria-label="Test progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(fraction * 100)}>
      <span style:width={`${Math.max(4, Math.round(fraction * 100))}%`}></span>
    </div>
    <p class="live" aria-live="polite">{detail}</p>
    <p class="meta num">
      {#if t.step?.step === "downloading_probes" && t.download_total > 0}
        {mb(t.download_done)} of {mb(t.download_total)} MB ·
      {/if}
      {clock(elapsed)} so far{#if left !== null && left > 0} · about {clock(left)} left{/if}
    </p>
    <p class="muted">You can keep dictating while this runs.</p>
    <div class="buttons"><button class="btn" onclick={cancel}>Cancel</button></div>
  {:else if !t.tested}
    <h2 id="hwtest-title">Find the right model for this PC</h2>
    <p>
      Aural measures your processor, memory and graphics card, then times two small test models on them. It takes about
      a minute or two and downloads about 75 MB. Nothing leaves your PC, and nothing changes until you choose.
    </p>
    <div class="buttons">
      <button class="btn primary" onclick={() => start(true)}>Test my PC</button>
      <button class="btn quiet" onclick={() => start(false)}>Test without downloading</button>
    </div>
  {:else if t.stale}
    <h2 id="hwtest-title">Your PC has changed</h2>
    <p>Something changed since the last test, such as a new graphics card or driver. Test again to update the advice.</p>
    <div class="buttons">
      {#each recheckChoices(t) as c, i (c.label)}
        <button class="btn" class:primary={i === 0} class:quiet={i > 0} onclick={() => start(c.allowDownload)}>{c.label}</button>
      {/each}
    </div>
  {:else if card}
    <p class="eyebrow">Best for this PC</p>
    <div class="main">
      <div class="head">
        <h2 id="hwtest-title">{card.main.name}</h2>
        <p class="why">{card.main.why}</p>
      </div>
      <div class="act">{@render action(card.main, true)}</div>
    </div>
    {@render facts(card.main)}
    {#if ready}
      <p class="ready" role="status">Ready. Hold {app.hotkey_display} to try it.</p>
    {/if}
    {#if !card.main.measured}<p class="muted small">Expected speed, based on a quick test of your PC.</p>{/if}
    {#if card.others.length}
      <details class="others">
        <summary>Other good options ({card.others.length})</summary>
        <ul>
          {#each card.others as o (o.variant)}
            <li>
              <div class="head"><strong>{o.name}</strong><span class="why">{o.why}</span></div>
              {@render facts(o)}
              <div class="act">{@render action(o, false)}</div>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
    <p class="foot muted small">
      {#if testedOn}Tested on {testedOn}. {/if}
      {#each recheckChoices(t) as c (c.label)}
        <button class="link" onclick={() => start(c.allowDownload)}>{c.label.replace("Check my PC again", "Test again")}</button>
      {/each}
    </p>
  {:else}
    <h2 id="hwtest-title">No clear winner yet</h2>
    <p>None of the models measured fast enough on this PC to recommend. Download one below and Aural will time it here.</p>
    <div class="buttons">
      {#each recheckChoices(t) as c (c.label)}
        <button class="btn quiet" onclick={() => start(c.allowDownload)}>{c.label}</button>
      {/each}
    </div>
  {/if}
  {#if background}<p class="live" aria-live="polite">{background}</p>{/if}
  {#if error}
    <p class="error" role="alert">That didn't work. Please try again.</p>
    <details class="tech"><summary>Technical details</summary>{error}</details>
  {/if}
</section>

<style>
  .card {
    margin: 0 0 16px;
    padding: 16px 18px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  h2 { margin: 0 0 4px; font-size: 15px; font-weight: 600; }
  p { margin: 0 0 10px; color: var(--ink-2); }
  .live { color: var(--ink); font-weight: 600; margin-top: 10px; }
  .meta { color: var(--ink-3); font-size: 12px; margin-top: -6px; }
  .small { font-size: 12px; }
  .buttons { display: flex; gap: 8px; flex-wrap: wrap; }
  .error { color: var(--ink); font-weight: 600; margin-top: 8px; }

  .stepper { list-style: none; margin: 10px 0 12px; padding: 0; display: grid; grid-template-columns: repeat(5, 1fr); gap: 6px; }
  .stepper li { display: flex; flex-direction: column; gap: 6px; font-size: 11.5px; color: var(--ink-3); }
  .stepper .dot { width: 100%; height: 3px; border-radius: 2px; background: var(--line); transition: background 200ms ease; }
  .stepper li.done .dot { background: var(--ink-2); }
  .stepper li.current { color: var(--ink); font-weight: 600; }
  .stepper li.current .dot { background: var(--accent, var(--ink)); }

  .bar { position: relative; height: 6px; border-radius: 3px; background: var(--line); overflow: hidden; flex: 1; min-width: 120px; }
  .bar span { position: absolute; inset: 0 auto 0 0; background: var(--accent, var(--ink)); border-radius: 3px; transition: width 400ms ease; }
  .bar.big span::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgb(255 255 255 / 0.35), transparent);
    animation: sweep 1.4s linear infinite;
  }
  @keyframes sweep { from { transform: translateX(-100%); } to { transform: translateX(100%); } }
  .pct { font-size: 12px; color: var(--ink-3); min-width: 3ch; }

  .eyebrow { margin: 0 0 6px; font-size: 11px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--ink-3); }
  .main { display: flex; gap: 16px; align-items: center; justify-content: space-between; flex-wrap: wrap; }
  .main h2 { font-size: 17px; }
  .why { margin: 0; color: var(--ink-2); }
  .act { display: flex; align-items: center; gap: 8px; }
  .in-use { font-size: 12px; font-weight: 600; color: var(--ink-2); }
  .ready { margin: 10px 0 0; color: var(--ink); font-weight: 600; }

  .facts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin: 12px 0 10px; }
  .facts div { min-width: 0; }
  .facts dt { font-size: 11px; color: var(--ink-3); margin-bottom: 2px; }
  .facts dd { margin: 0; font-size: 12.5px; color: var(--ink); }

  .others { margin-top: 6px; border-top: 1px solid var(--line); padding-top: 8px; }
  .others summary { cursor: pointer; font-weight: 600; font-size: 13px; color: var(--ink); padding: 4px 0; }
  .others summary:focus-visible, .link:focus-visible { outline: 2px solid var(--focus, var(--ink)); outline-offset: 2px; border-radius: 4px; }
  .others ul { list-style: none; margin: 6px 0 0; padding: 0; display: flex; flex-direction: column; gap: 12px; }
  .others li { padding: 10px 0; border-bottom: 1px solid var(--line); }
  .others li:last-child { border-bottom: none; }
  .others .head { display: flex; gap: 8px; align-items: baseline; flex-wrap: wrap; }
  .others .facts { margin: 8px 0; }
  .foot { margin: 10px 0 0; }
  .link { background: none; border: none; padding: 0 6px 0 0; font: inherit; color: var(--ink); text-decoration: underline; cursor: pointer; }

  @media (prefers-reduced-motion: reduce) {
    .bar span, .stepper .dot { transition: none; }
    .bar.big span::after { animation: none; }
  }
</style>
