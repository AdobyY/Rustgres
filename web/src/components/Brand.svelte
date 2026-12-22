<script lang="ts">
  /** The mark, as in docs/brand/rustgres-app-icon.svg. */
  let { size = 24 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
  <rect width="64" height="64" rx="16" fill="#718779" />
  <path d="M24.5 19.5h15M15.5 32h33M24.5 44.5h15" stroke="#f8f5ee" stroke-width="7" stroke-linecap="round" />
  <circle cx="48.5" cy="44.5" r="3.5" fill="#edb99d" />
</svg>

<style>
  svg { flex: none; }
</style>
