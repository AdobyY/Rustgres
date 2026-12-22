<script lang="ts">
  import { currentConnection, report } from "../lib/app.svelte";
  import type { Tab } from "../lib/tabs.svelte";

  let { tab }: { tab: Tab } = $props();

  const readOnly = $derived(currentConnection()?.readOnly);
  const rows = $derived.by(() => {
    const result = tab.pane === "result" ? tab.shown : undefined;
    if (!result) return "";
    const known = result.total ?? result.known;
    const more = result.total === undefined && result.end !== "all" ? "+" : "";
    return `${known.toLocaleString("en")}${more} ${known === 1 && !more ? "row" : "rows"}`;
  });
  const canGoToEnd = $derived(tab.pane === "result" && tab.shown?.total === undefined && tab.shown?.canPage && !tab.shown.expired);
  const parts = $derived([
    tab.running ? "Running…" : tab.exporting ? "Exporting…" : tab.loading ? "Loading…" : rows,
    !tab.running && tab.ms !== undefined ? `${tab.ms.toLocaleString("en")} ms` : "",
    { auto: "Autocommit", open: "Transaction open", failed: "Transaction failed" }[tab.tx],
    readOnly ? "Read-only" : "",
  ]);
</script>

<footer>
  <span role="status" aria-label="Tab status" class={{ warning: tab.tx !== "auto" }}>
    {parts.filter(Boolean).join(" · ")}
  </span>
  {#if tab.running || tab.exporting || tab.loading}
    <button onclick={() => report(tab.cancel())}>Cancel <kbd>Esc</kbd></button>
  {:else}
    {#if canGoToEnd}
      <button onclick={() => report(tab.shown!.grid?.goToEnd() ?? Promise.resolve())}>Go to end</button>
    {/if}
    {#if tab.pane === "result" && tab.shown?.end}
      <button onclick={() => report(tab.export("csv"))}>Export CSV</button>
      <button onclick={() => report(tab.export("json"))}>Export JSON</button>
    {/if}
    {#if tab.tx === "open"}
      <button onclick={() => report(tab.run("commit"))}>Commit</button>
    {/if}
    {#if tab.tx !== "auto"}
      <button onclick={() => report(tab.run("rollback"))}>Roll back</button>
    {/if}
  {/if}
</footer>

<style>
  footer { display: flex; align-items: center; gap: 8px; height: 30px; padding: 0 12px; border-top: 1px solid var(--border); background: var(--surface); font-size: 13px; }
  .warning { color: var(--warning-text); }
  button { min-height: 24px; padding: 0 8px; }
  kbd { font: 12px var(--mono); color: var(--muted); }
</style>
