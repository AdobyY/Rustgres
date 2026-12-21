<script lang="ts">
  import { app, start } from "./lib/app.svelte";
  import ConnectionForm from "./components/ConnectionForm.svelte";
  import Dialog from "./components/Dialog.svelte";
  import Icon from "./components/Icon.svelte";
  import { handleShortcut } from "./lib/commands";
  import Login from "./components/Login.svelte";
  import Palette from "./components/Palette.svelte";
  import TopBar from "./components/TopBar.svelte";
  import Workspace from "./components/Workspace.svelte";

  start();
</script>

<svelte:window onkeydowncapture={handleShortcut} />

{#if app.loggedIn === false}
  <Login />
{:else if app.loggedIn}
  <div class="page">
    {#if app.connections.length}<TopBar />{/if}
    {#if app.form}
      {#key app.form}
        <ConnectionForm editing={app.form === "new" ? null : app.form} />
      {/key}
    {:else}
      <Workspace />
    {/if}
  </div>
{/if}

{#if app.notice}
  <div class="notice" role="alert">
    <span>{app.notice}</span>
    <button class="icon" aria-label="Dismiss" onclick={() => (app.notice = null)}><Icon name="close" /></button>
  </div>
{/if}

{#if app.palette}
  {#key app.palette}<Palette mode={app.palette} />{/key}
{/if}

{#if app.question}
  <Dialog question={app.question} />
{/if}

<style>
  .page { display: grid; grid-template-rows: auto minmax(0, 1fr); height: 100%; }
  .page > :global(:only-child) { grid-row: 1 / -1; }
  .notice {
    position: fixed; right: 16px; bottom: 40px; z-index: 10; display: flex; align-items: center; gap: 8px;
    max-width: 480px; padding: 8px 8px 8px 16px; border: 1px solid var(--field); border-radius: 6px; background: var(--raised);
  }
</style>
