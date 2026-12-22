<script lang="ts">
  import { ICONS, type IconName } from "../lib/icons";

  /** Decorative: the control beside or around it has the name. */
  let { name, filled = false }: { name: IconName; filled?: boolean } = $props();
</script>

<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
  <path
    d={ICONS[name]}
    fill={filled ? "currentColor" : "none"}
    stroke="currentColor"
    stroke-width="1.3"
    stroke-linecap="round"
    stroke-linejoin="round"
  />
</svg>

<style>
  svg { flex: none; }
</style>
