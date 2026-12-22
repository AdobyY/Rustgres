<script lang="ts">
  import type { Snippet } from "svelte";
  import type { IconName } from "../lib/icons";
  import Icon from "./Icon.svelte";

  /** What a list or panel says when it has nothing to show. */
  let { icon, title, children }: { icon: IconName; title: string; children?: Snippet } = $props();
</script>

<div>
  <span><Icon name={icon} /></span>
  <strong>{title}</strong>
  {#if children}<p class="muted">{@render children()}</p>{/if}
</div>

<style>
  div { display: grid; justify-items: center; align-content: center; gap: 6px; height: 100%; min-height: 120px; padding: 24px; text-align: center; }
  span { display: grid; place-items: center; width: 40px; height: 40px; margin-bottom: 4px; border-radius: 12px; background: var(--selected); color: var(--on-selected); }
  strong { font-weight: 600; }
  p { max-width: 340px; }
</style>
