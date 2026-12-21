<script lang="ts">
  import type { PgFail } from "../lib/api";
  import { report } from "../lib/app.svelte";
  import type { Tab } from "../lib/tabs.svelte";

  let { text, error, tab }: { text: string; error?: PgFail | null; tab: Tab } = $props();
</script>

<div role="alert">
  <p class="error">{text}</p>
  {#if error?.detail}<p>{error.detail}</p>{/if}
  {#if error?.hint}<p>Hint: {error.hint}</p>{/if}
  {#if error?.sqlstate}<p class="muted">SQLSTATE {error.sqlstate}</p>{/if}
  {#if error?.kind === "connection" || error?.kind === "refused"}
    <button onclick={() => report(tab.reconnect())}>Reconnect</button>
  {/if}
</div>

<style>
  div { font: 13px/1.6 var(--mono); overflow-wrap: anywhere; }
  p { white-space: pre-wrap; }
  button { margin-top: 8px; font-family: var(--sans); }
</style>
