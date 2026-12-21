<script lang="ts">
  import { report } from "../lib/app.svelte";
  import type { Tab } from "../lib/tabs.svelte";
  import Grid from "./Grid.svelte";

  let { tab }: { tab: Tab } = $props();
</script>

<section aria-label="Results">
  <div class="bar" role="tablist" aria-label="Results">
    {#each tab.results as result, i (result.key)}
      <button
        role="tab"
        aria-selected={tab.pane === "result" && tab.shown === result}
        onclick={() => {
          tab.shown = result;
          tab.pane = "result";
        }}>{tab.results.length > 1 ? `Result ${i + 1}` : "Result"}</button
      >
    {/each}
    <button role="tab" aria-selected={tab.pane === "messages"} onclick={() => (tab.pane = "messages")}>
      Messages{#if tab.messages.length}&nbsp;<span class="muted">{tab.messages.length}</span>{/if}
    </button>
  </div>

  {#if tab.pane === "result" && tab.shown}
    {#key tab.shown}<Grid {tab} result={tab.shown} />{/key}
  {:else if tab.pane === "result"}
    <p class="empty muted">
      {tab.running ? "Running…" : "Ctrl+Enter runs the statement at the cursor. Ctrl+Shift+Enter runs everything."}
    </p>
  {:else}
    <div class="messages">
      {#each tab.messages as message, i (i)}
        {#if message.error}
          <div role="alert">
            <p class="error">{message.text}</p>
            {#if message.error.detail}<p>{message.error.detail}</p>{/if}
            {#if message.error.hint}<p>Hint: {message.error.hint}</p>{/if}
            {#if message.error.sqlstate}<p class="muted">SQLSTATE {message.error.sqlstate}</p>{/if}
            {#if message.error.kind === "connection" || message.error.kind === "refused"}
              <button onclick={() => report(tab.reconnect())}>Reconnect</button>
            {/if}
          </div>
        {:else}
          <p class={{ warning: message.kind === "notice" }}>{message.text}</p>
        {/if}
      {/each}
    </div>
  {/if}
</section>

<style>
  section { display: grid; grid-template-rows: auto minmax(0, 1fr); height: 100%; min-width: 0; }
  .bar { display: flex; height: 33px; overflow-x: auto; border-bottom: 1px solid var(--border); background: var(--surface); scrollbar-width: none; }
  .bar button { border: 0; border-radius: 0; color: var(--muted); }
  .bar button[aria-selected="true"] { color: var(--text); box-shadow: inset 0 -2px var(--accent); }
  .bar button:focus-visible { outline-offset: -2px; }
  .empty, .messages { padding: 12px 16px; }
  .messages { overflow: auto; font: 13px/1.6 var(--mono); overflow-wrap: anywhere; }
  .messages p { white-space: pre-wrap; }
  .messages > * + * { margin-top: 4px; }
  .warning { color: var(--warning-text); }
  .messages button { margin-top: 8px; font-family: var(--sans); }
</style>
