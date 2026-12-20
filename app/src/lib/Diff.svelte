<script lang="ts">
  import { diffWords } from "./diff";
  let { before, after }: { before: string; after: string } = $props();
  let parts = $derived(diffWords(before, after));
</script>

<p class="diff">
  {#each parts as p, i (i)}
    {#if p.kind === "removed"}<del>{p.text}</del>{:else if p.kind === "added"}<ins>{p.text}</ins>{:else}<span>{p.text}</span>{/if}{" "}
  {/each}
</p>

<style>
  .diff { margin: 4px 0 0; font-size: 13px; line-height: 1.6; user-select: text; overflow-wrap: anywhere; }
  del { color: var(--ink-3); }
  ins { font-weight: 700; text-decoration: underline; }
</style>
