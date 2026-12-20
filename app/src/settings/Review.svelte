<script lang="ts">
  import { call } from "../lib/api";
  import Diff from "../lib/Diff.svelte";
  import type { Review } from "../lib/types";

  let { review }: { review: Review | null } = $props();
  let dialog: HTMLDialogElement;
  let error = $state<string | null>(null);
  $effect(() => {
    if (!dialog) return;
    if (review && !dialog.open) dialog.showModal();
    if (!review && dialog.open) dialog.close();
  });
  async function choose(choice: "rewrite" | "original" | "cancel") {
    if (!review) return;
    error = null;
    try {
      await call("resolve_review", { id: review.id, choice });
    } catch (e) {
      error = String(e);
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="review-title" oncancel={(e) => { e.preventDefault(); void choose("cancel"); }}>
  <h2 id="review-title">Check the rewrite</h2>
  {#if review}
    <h3>You said</h3>
    <pre>{review.original}</pre>
    <h3>Rewrite</h3>
    <pre>{review.rewrite}</pre>
    <h3>Changes</h3>
    <Diff before={review.original} after={review.rewrite} />
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <div class="actions">
    <button class="btn" onclick={() => choose("cancel")}>Cancel</button>
    <button class="btn" onclick={() => choose("original")}>Insert original</button>
    <button class="btn primary" onclick={() => choose("rewrite")}>Insert rewrite</button>
  </div>
</dialog>

<style>
  dialog { width: min(680px, calc(100vw - 40px)); max-height: calc(100vh - 48px); padding: 28px; border: 1px solid var(--line); border-radius: 14px; color: var(--ink); background: var(--paper, var(--side)); box-shadow: 0 16px 64px #0003; }
  dialog::backdrop { background: #0005; }
  h2 { margin: 0; font: 600 22px var(--font-display); }
  h3 { margin: 18px 0 6px; font-size: 13px; }
  pre { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; font: 14px/1.6 var(--font); padding: 12px; border: 1px solid var(--line); border-radius: 8px; max-height: 20vh; overflow: auto; }
  .actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 22px; }
</style>
