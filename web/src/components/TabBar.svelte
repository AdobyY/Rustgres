<script lang="ts">
  import { currentConnection, report } from "../lib/app.svelte";
  import { tabs, type Tab } from "../lib/tabs.svelte";
  import Icon from "./Icon.svelte";

  const color = $derived(currentConnection()?.color);

  function move(event: KeyboardEvent, tab: Tab) {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const visible = tabs.visible;
    const next = visible[(visible.indexOf(tab) + step + visible.length) % visible.length]!;
    tabs.select(next);
    document.getElementById(`tab-${next.id}`)?.focus();
  }
</script>

<div class="bar" data-color={color}>
  <!-- A tab list may hold only tabs, so it names them and the close buttons stay outside it. -->
  <div role="tablist" aria-label="Open tabs" aria-owns={tabs.visible.map((tab) => `tab-${tab.id}`).join(" ")}></div>
  <div class="tabs">
    {#each tabs.visible as tab (tab.id)}
      <span class={["tab", { active: tab === tabs.active }]}>
        <button
          id="tab-{tab.id}"
          role="tab"
          aria-selected={tab === tabs.active}
          tabindex={tab === tabs.active ? 0 : -1}
          onclick={() => tabs.select(tab)}
          onkeydown={(event) => move(event, tab)}
        >
          {tab.title}{#if tab.running}<span class="muted" title="Running"> …</span>{/if}
        </button>
        <button class="icon" aria-label="Close {tab.title}" onclick={() => report(tabs.close(tab))}>
          <Icon name="close" />
        </button>
      </span>
    {/each}
  </div>
  <button class="icon" aria-label="New tab" title="New tab" onclick={() => tabs.open()}><Icon name="plus" /></button>
</div>

<style>
  .bar { display: flex; align-items: center; min-width: 0; height: 36px; border-bottom: 1px solid var(--border); background: var(--surface); }
  .tabs { display: flex; min-width: 0; height: 100%; overflow-x: auto; scrollbar-width: none; }
  .tab { display: flex; align-items: center; flex: none; border-right: 1px solid var(--border); box-shadow: inset 0 2px transparent; }
  .tab.active { background: var(--bg); box-shadow: inset 0 2px var(--mark, var(--accent)); }
  [role="tab"] { height: 100%; max-width: 220px; padding-right: 4px; overflow: hidden; text-overflow: ellipsis; border: 0; border-radius: 0; color: var(--muted); }
  .active [role="tab"] { color: var(--text); }
  .tab .icon { width: 28px; min-height: 28px; }
  [role="tab"]:focus-visible { outline-offset: -2px; }
</style>
