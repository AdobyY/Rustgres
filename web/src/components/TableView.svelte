<script lang="ts">
  import { onMount } from "svelte";
  import { report } from "../lib/app.svelte";
  import type { Table } from "../lib/table.svelte";
  import type { Tab } from "../lib/tabs.svelte";
  import Details from "./Details.svelte";
  import Failure from "./Failure.svelte";
  import Grid from "./Grid.svelte";
  import Review from "./Review.svelte";

  let { tab, table }: { tab: Tab; table: Table } = $props();

  // svelte-ignore state_referenced_locally
  let filter = $state(table.filter);

  onMount(() => {
    if (!tab.shown && !tab.running) report(table.load());
  });

  const tool = $derived(tab.shown?.grid);
</script>

<div class="table">
  <div class="bar">
    <div role="tablist" aria-label="View">
      <button role="tab" aria-selected={table.view === "data"} onclick={() => (table.view = "data")}>Data</button>
      <button role="tab" aria-selected={table.view === "details"} onclick={() => (table.view = "details")}>Details</button>
    </div>
    {#if table.view === "data" && !table.review}
      <form
        onsubmit={(event) => {
          event.preventDefault();
          report(table.reload({ filter }));
        }}
      >
        <input
          bind:value={filter}
          aria-label="Filter rows"
          placeholder="WHERE condition, such as id > 100"
          spellcheck="false"
          autocomplete="off"
        />
      </form>
      {#if table.editable}
        <button onclick={() => tool?.addRow()}>Add row</button>
        <button onclick={() => tool?.deleteRows()}>Delete row</button>
        <button onclick={() => tool?.setNull()}>Set NULL</button>
        {#if table.count}
          <button onclick={() => tool?.undo()}>Undo change</button>
          <button class="primary" onclick={() => report(table.preview())}>Review {table.countText}</button>
        {/if}
      {:else if table.reason}
        <span class="muted reason">{table.reason}</span>
      {/if}
    {/if}
  </div>
  <div class="body">
    {#if table.view === "details"}
      <Details connectionId={tab.connectionId} object={table.object} />
    {:else if table.review}
      <Review {tab} {table} />
    {:else if tab.failure}
      <div class="message"><Failure {tab} text={tab.failure.text} error={tab.failure.error} /></div>
    {:else if tab.shown}
      {#key tab.shown}<Grid {tab} result={tab.shown} {table} />{/key}
    {:else}
      <p class="message muted">Loading…</p>
    {/if}
  </div>
</div>

<style>
  .table { display: grid; grid-template-rows: auto minmax(0, 1fr); min-height: 0; }
  .bar { display: flex; align-items: center; gap: 6px; min-width: 0; height: 40px; padding-right: 8px; border-bottom: 1px solid var(--border); overflow-x: auto; scrollbar-width: none; }
  [role="tablist"] { display: flex; align-self: stretch; }
  [role="tab"] { height: 100%; border: 0; border-radius: 0; color: var(--muted); }
  [role="tab"][aria-selected="true"] { color: var(--text); box-shadow: inset 0 -2px var(--accent); }
  [role="tab"]:focus-visible { outline-offset: -2px; }
  form { flex: 1; min-width: 160px; }
  .bar button, input { min-height: 28px; }
  input { font: 13px var(--mono) !important; }
  .reason { font-size: 13px; }
  .body { min-width: 0; min-height: 0; }
  .message { padding: 12px 16px; }
</style>
