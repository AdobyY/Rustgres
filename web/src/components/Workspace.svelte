<script lang="ts">
  import { app, report } from "../lib/app.svelte";
  import { layout, setLayout } from "../lib/layout.svelte";
  import { tabs } from "../lib/tabs.svelte";
  import Editor from "./Editor.svelte";
  import Results from "./Results.svelte";
  import Split from "./Split.svelte";
  import StatusBar from "./StatusBar.svelte";
  import TabBar from "./TabBar.svelte";

  const tab = $derived(tabs.active);

  $effect(() => {
    if (app.connectionId) tabs.ensure();
  });

  function keys(event: KeyboardEvent) {
    if (event.key === "Escape" && !event.defaultPrevented && tab?.running) report(tab.cancel());
  }
</script>

<svelte:window onkeydown={keys} />

{#if tab}
  <main>
    <TabBar />
    <Split
      direction="column"
      label="Editor height"
      size={layout.editor}
      resized={(editor) => setLayout({ editor })}
    >
      {#snippet first()}<Editor {tab} />{/snippet}
      {#snippet second()}<Results {tab} />{/snippet}
    </Split>
    <StatusBar {tab} />
  </main>
{/if}

<style>
  main { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; min-height: 0; height: 100%; }
</style>
