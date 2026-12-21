<script lang="ts">
  import type { Tab } from "../lib/tabs.svelte";
  import Failure from "./Failure.svelte";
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
    {#if tab.plan}
      <button role="tab" aria-selected={tab.pane === "plan"} onclick={() => (tab.pane = "plan")}>Plan</button>
    {/if}
    <button role="tab" aria-selected={tab.pane === "messages"} onclick={() => (tab.pane = "messages")}>
      Messages{#if tab.messages.length}&nbsp;<span class="muted">{tab.messages.length}</span>{/if}
    </button>
  </div>

  {#if tab.pane === "result" && tab.shown}
    {#key tab.shown}<Grid {tab} result={tab.shown} />{/key}
  {:else if tab.pane === "plan" && tab.plan}
    <section class="plan" aria-label="Plan">
      {#if tab.plan.analyzed}
        <p class="muted">The statement ran and was rolled back. Effects outside its transaction, such as sequence numbers used, are not undone.</p>
      {/if}
      <!-- Focusable, so that the keyboard can scroll it. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre tabindex="0">{tab.plan.text}</pre>
    </section>
  {:else if tab.pane === "result"}
    <p class="empty muted">
      {tab.running ? "Running…" : "Ctrl+Enter runs the statement at the cursor. Ctrl+Shift+Enter runs everything."}
    </p>
  {:else}
    <div class="messages">
      {#each tab.messages as message, i (i)}
        {#if message.error}
          <Failure {tab} text={message.text} error={message.error} />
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
  .plan { display: block; padding: 12px 16px; overflow: auto; }
  pre { margin: 0; font: 13px/1.6 var(--mono); }
  .plan p { margin-bottom: 8px; }
  .warning { color: var(--warning-text); }
</style>
