<script lang="ts">
  import { app, report } from "../lib/app.svelte";
  import { layout, setLayout } from "../lib/layout.svelte";
  import { tabs } from "../lib/tabs.svelte";
  import Details from "./Details.svelte";
  import Editor from "./Editor.svelte";
  import Results from "./Results.svelte";
  import Split from "./Split.svelte";
  import StatusBar from "./StatusBar.svelte";
  import TabBar from "./TabBar.svelte";
  import TableView from "./TableView.svelte";
  import Tree from "./Tree.svelte";

  const tab = $derived(tabs.active);

  $effect(() => {
    if (app.connectionId) tabs.ensure();
  });

  function keys(event: KeyboardEvent) {
    if (event.key === "Escape" && !event.defaultPrevented && (tab?.running || tab?.exporting || tab?.loading)) report(tab.cancel());
  }
</script>

<svelte:window onkeydown={keys} />

<div class="workspace">
  {#if layout.wide && layout.showTree}
    <Split direction="row" label="Tree width" size={layout.tree} min={160} resized={(tree) => setLayout({ tree })}>
      {#snippet first()}<Tree />{/snippet}
      {#snippet second()}{@render work()}{/snippet}
    </Split>
  {:else}
    {@render work()}
    {#if layout.overlay && !layout.wide}<div class="overlay"><Tree /></div>{/if}
  {/if}
</div>

{#snippet work()}
  {#if tab}
    <main>
      <TabBar />
      {#if tab.table}
        {#key tab.id}<TableView {tab} table={tab.table} />{/key}
      {:else if tab.object}
        {#key tab.id}<Details connectionId={tab.connectionId} object={tab.object} />{/key}
      {:else}
        <Split
          direction="column"
          label="Editor height"
          size={layout.editor}
          resized={(editor) => setLayout({ editor })}
        >
          {#snippet first()}<Editor {tab} />{/snippet}
          {#snippet second()}<Results {tab} />{/snippet}
        </Split>
      {/if}
      <StatusBar {tab} />
    </main>
  {/if}
{/snippet}

<style>
  .workspace { position: relative; min-width: 0; min-height: 0; }
  .overlay { position: absolute; inset: 0 auto 0 0; z-index: 5; width: min(320px, 85vw); border-right: 1px solid var(--border); }
  main { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; min-height: 0; height: 100%; }
</style>
