<script lang="ts" generics="T extends string">
  import type { Snippet } from "svelte";

  interface Props {
    label: string;
    value: T;
    items: { value: T; label: string }[];
    choose: (value: T) => void;
    vertical?: boolean;
    /** What to draw in each tab, instead of its label. */
    tab?: Snippet<[{ value: T; label: string }]>;
  }
  let { label, value, items, choose, vertical = false, tab }: Props = $props();
  let box: HTMLDivElement;

  function keys(event: KeyboardEvent) {
    const [back, on] = vertical ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
    const step = event.key === back ? -1 : event.key === on ? 1 : 0;
    if (!step) return;
    event.preventDefault();
    const at = items.findIndex((item) => item.value === value);
    const next = (at + step + items.length) % items.length;
    choose(items[next]!.value);
    (box.children[next] as HTMLElement).focus();
  }
</script>

<div bind:this={box} class={{ vertical }} role="tablist" aria-label={label} aria-orientation={vertical ? "vertical" : "horizontal"}>
  {#each items as item (item.value)}
    <button
      role="tab"
      aria-selected={item.value === value}
      tabindex={item.value === value ? 0 : -1}
      onclick={() => choose(item.value)}
      onkeydown={keys}
    >
      {#if tab}{@render tab(item)}{:else}{item.label}{/if}
    </button>
  {/each}
</div>

<style>
  div { display: flex; gap: 2px; padding: 2px; border-radius: 8px; background: var(--raised); }
  button { flex: 1; min-height: calc(var(--control) - 4px); padding: 0 10px; border: 0; background: transparent; color: var(--muted); font-size: 12px; }
  button[aria-selected="true"] { background: var(--popover); color: var(--text); box-shadow: 0 1px 2px rgb(0 0 0 / 0.08); }
  .vertical { flex-direction: column; padding: 0; background: transparent; }
  .vertical button { flex: none; justify-content: flex-start; gap: 10px; min-height: 32px; font-size: 13px; }
  .vertical button[aria-selected="true"] { background: var(--selected); color: var(--on-selected); box-shadow: none; }
</style>
