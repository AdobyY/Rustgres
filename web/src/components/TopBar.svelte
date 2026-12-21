<script lang="ts">
  import { app, currentConnection, nextTheme, selectConnection } from "../lib/app.svelte";
  import { shortcutText } from "../lib/commands";
  import { toggleTree, treeShown } from "../lib/layout.svelte";
  import Icon from "./Icon.svelte";

  const connection = $derived(currentConnection());
  const themeIcon = { system: "system", dark: "moon", light: "sun" } as const;
</script>

<header>
  {#if !app.form}
    <button class="icon" aria-label="Schema tree" title="Schema tree" aria-pressed={treeShown()} onclick={toggleTree}>
      <Icon name="panel" />
    </button>
  {/if}
  <strong>Rustgres</strong>
  <span class="connection" data-color={connection?.color}>
    {#if connection?.color}<span class="mark"></span>{/if}
    <select
      aria-label="Connection"
      value={app.connectionId}
      onchange={(event) => selectConnection(event.currentTarget.value)}
    >
      {#each app.connections as c (c.id)}
        <option value={c.id}>{c.name === c.database ? c.name : `${c.name} / ${c.database}`}</option>
      {/each}
    </select>
  </span>
  {#if connection && connection.id !== "env"}
    <button class="icon" aria-label="Edit connection" title="Edit connection" onclick={() => (app.form = connection)}>
      <Icon name="edit" />
    </button>
  {/if}
  <button class="icon" aria-label="Add connection" title="Add connection" onclick={() => (app.form = "new")}>
    <Icon name="plus" />
  </button>
  <span class="space"></span>
  <button class="quiet" onclick={() => (app.palette = "commands")}>Commands <kbd>{shortcutText("Ctrl+K")}</kbd></button>
  <button class="icon" aria-label="Theme: {app.theme}" title="Theme: {app.theme}" onclick={nextTheme}>
    <Icon name={themeIcon[app.theme]} />
  </button>
</header>

<style>
  header { display: flex; align-items: center; gap: 4px; height: 44px; padding: 0 8px; border-bottom: 1px solid var(--border); }
  strong { margin: 0 12px 0 4px; }
  .connection { display: inline-flex; align-items: center; gap: 8px; min-width: 0; }
  .mark { flex: none; width: 10px; height: 10px; border-radius: 50%; background: var(--mark); }
  select { width: auto; max-width: 320px; }
  kbd { margin-left: 4px; color: var(--muted); font: 12px var(--mono); }
  .space { flex: 1; }
</style>
