<script lang="ts">
  /** Outline icons on a 16-unit grid. Decorative: the control beside or around it has the name. */
  const paths = {
    plus: "M8 3v10M3 8h10",
    close: "M4 4l8 8M12 4l-8 8",
    edit: "M3 13l.7-3L11 2.7 13.3 5 6 12.3zM9.5 4.2l2.3 2.3",
    sun: "M8 5a3 3 0 100 6 3 3 0 000-6zM8 1v1.5M8 13.5V15M1 8h1.5M13.5 8H15M3 3l1 1M12 12l1 1M13 3l-1 1M4 12l-1 1",
    moon: "M13.5 9.5A6 6 0 116.5 2.5a5 5 0 007 7z",
    system: "M2 3h12v8H2zM6 14h4M8 11v3",
    chevron: "M6 4l4 4-4 4",
    panel: "M2 3h12v10H2zM6 3v10",
    refresh: "M13 8a5 5 0 11-1.5-3.5L13 6M13 3v3h-3",
    table: "M2 3h12v10H2zM2 6.5h12M2 10h12M6.5 6.5V13",
    view: "M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 6.2a1.8 1.8 0 100 3.6 1.8 1.8 0 000-3.6z",
    function: "M10.5 3c-2 0-2.3 1-2.6 3L7 11c-.3 1.600-.8 2-2.500 2M5.500 7h5",
    sequence: "M3 4h1v4M3 8h2M8 5h6M8 11h6M3 11h2v2H3",
    type: "M3 4V3h10v1M8 3v10M6 13h4",
    info: "M8 2a6 6 0 100 12A6 6 0 008 2zM8 7.5V11M8 5v.5",
  };
  let { name }: { name: keyof typeof paths } = $props();
</script>

<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
  <path d={paths[name]} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
</svg>
