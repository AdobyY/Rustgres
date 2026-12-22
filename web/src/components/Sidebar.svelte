<script lang="ts">
  import { app } from "../lib/app.svelte";
  import { layout, setLayout, type Sidebar } from "../lib/layout.svelte";
  import HistoryList from "./HistoryList.svelte";
  import SavedList from "./SavedList.svelte";
  import Tabs from "./Tabs.svelte";
  import Tree from "./Tree.svelte";

  const items: { value: Sidebar; label: string }[] = [
    { value: "explorer", label: "Explorer" },
    { value: "history", label: "History" },
    { value: "saved", label: "Saved" },
  ];
</script>

<div class="sidebar">
  <div class="switch">
    <Tabs label="Sidebar" value={layout.sidebar} {items} choose={(sidebar) => setLayout({ sidebar })} />
  </div>
  {#if layout.sidebar === "explorer"}
    <Tree />
  {:else if layout.sidebar === "history"}
    {#key app.connectionId}<HistoryList />{/key}
  {:else}
    <SavedList />
  {/if}
</div>

<style>
  .sidebar { display: grid; grid-template-rows: auto minmax(0, 1fr); height: 100%; min-height: 0; background: var(--chrome); }
  .switch { padding: 8px 10px 6px; }
</style>
