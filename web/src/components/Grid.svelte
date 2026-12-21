<script lang="ts">
  import type { Result, Tab } from "../lib/tabs.svelte";

  let { result }: { tab: Tab; result: Result } = $props();
</script>

<div role="grid">
  {#each result.rows as row, i (i)}
    <div role="row">
      {#each row as cell, j (j)}<span role="gridcell">{cell === null ? "NULL" : typeof cell === "string" ? cell : cell.short}</span>{/each}
    </div>
  {/each}
</div>
