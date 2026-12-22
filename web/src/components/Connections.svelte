<script lang="ts">
  import { app, report, selectConnection } from "../lib/app.svelte";
  import { deleteConnection } from "../lib/commands";
  import Brand from "./Brand.svelte";
  import Icon from "./Icon.svelte";

  function open(id: string) {
    selectConnection(id);
    app.form = null;
  }
</script>

<main>
  <div>
    <header>
      <Brand size={44} />
      <div>
        <h1>Connections</h1>
        <p class="muted">A calmer place for PostgreSQL.</p>
      </div>
      <span class="space"></span>
      <button class="primary" onclick={() => (app.form = "new")}><Icon name="plus" />New connection</button>
    </header>
    <ul>
      {#each app.connections as connection (connection.id)}
        <li data-color={connection.color ?? ""} class={{ current: connection.id === app.connectionId }}>
          <span class="mark"></span>
          <div class="about">
            <strong>{connection.name}</strong>{#if connection.readOnly}<span class="chip">Read-only</span>{/if}
            <p class="muted">{connection.user}@{connection.host}:{connection.port}/{connection.database}</p>
          </div>
          {#if connection.id !== "env"}
            <button class="icon" aria-label="Edit {connection.name}" title="Edit" onclick={() => (app.form = connection)}><Icon name="edit" /></button>
            <button class="icon" aria-label="Delete {connection.name}" title="Delete" onclick={() => report(deleteConnection(connection))}><Icon name="trash" /></button>
          {/if}
          <button aria-label="Open {connection.name}" onclick={() => open(connection.id)}>Open</button>
        </li>
      {/each}
    </ul>
  </div>
</main>

<style>
  main { height: 100%; overflow: auto; padding: 48px 16px; background: var(--bg); }
  main > div { max-width: 640px; margin: 0 auto; }
  header { display: flex; align-items: center; gap: 14px; margin-bottom: 24px; }
  .space { flex: 1; }
  ul { display: grid; gap: 8px; margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: center; gap: 6px; padding: 12px 12px 12px 16px; border: 1px solid var(--border); border-radius: 10px; background: var(--surface); }
  .current { border-color: var(--brand); }
  .mark { flex: none; width: 10px; height: 10px; margin-right: 8px; border-radius: 50%; background: var(--mark); }
  .about { flex: 1; min-width: 0; }
  strong { font-weight: 600; }
  p { overflow: hidden; font-size: 12px; text-overflow: ellipsis; white-space: nowrap; }
  .chip { margin-left: 8px; padding: 1px 7px; border-radius: 6px; background: var(--clay-soft); color: var(--on-clay-soft); font-size: 11px; }
</style>
