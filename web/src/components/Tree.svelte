<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../lib/app.svelte";
  import { catalog, type TreeRow } from "../lib/catalog.svelte";
  import { layout } from "../lib/layout.svelte";
  import { tabs } from "../lib/tabs.svelte";
  import Icon from "./Icon.svelte";

  const HEIGHT = 26;
  const uid = $props.id();

  let box: HTMLDivElement;
  let top = $state(0);
  let height = $state(0);
  let activeKey = $state<string>();

  $effect(() => {
    const id = app.connectionId;
    untrack(() => catalog.use(id));
  });

  const rows = $derived(catalog.rows);
  const active = $derived(Math.max(0, rows.findIndex((row) => row.key === activeKey)));
  const shown = $derived.by(() => {
    const first = Math.max(0, Math.floor(top / HEIGHT) - 5);
    const slice = rows.slice(first, Math.ceil((top + height) / HEIGHT) + 5);
    const list = slice.map((row, i) => ({ row, index: first + i }));
    // Assistive technology follows the active row, so it always exists.
    const current = rows[active];
    if (current && !list.some(({ index }) => index === active)) list.push({ row: current, index: active });
    return list;
  });

  function select(index: number) {
    index = Math.max(0, Math.min(rows.length - 1, index));
    activeKey = rows[index]?.key;
    const y = index * HEIGHT;
    if (y < box.scrollTop) box.scrollTop = y;
    else if (y + HEIGHT > box.scrollTop + height) box.scrollTop = y + HEIGHT - height;
  }

  function use(row: TreeRow) {
    if (!row.object) return catalog.toggle(row);
    tabs.openObject(row.object);
    layout.overlay = false;
  }

  function parentOf(index: number) {
    const depth = rows[index]!.depth;
    return rows.findLastIndex((row, i) => i < index && row.depth < depth);
  }

  function keys(event: KeyboardEvent) {
    const row = rows[active];
    if (!row || event.ctrlKey || event.metaKey || event.altKey) return;
    const page = Math.max(1, Math.floor(height / HEIGHT) - 1);
    if (event.key === "ArrowDown") select(active + 1);
    else if (event.key === "ArrowUp") select(active - 1);
    else if (event.key === "PageDown") select(active + page);
    else if (event.key === "PageUp") select(active - page);
    else if (event.key === "Home") select(0);
    else if (event.key === "End") select(rows.length - 1);
    else if (event.key === "Enter" || event.key === " ") use(row);
    else if (event.key === "ArrowRight") {
      if (row.open) select(active + 1);
      else catalog.toggle(row, true);
    } else if (event.key === "ArrowLeft") {
      if (row.open) catalog.toggle(row, false);
      else if (row.depth) select(parentOf(active));
    } else return;
    event.preventDefault();
  }

  const icons: Record<string, "table" | "view" | "function" | "sequence" | "type"> = {
    table: "table",
    "foreign table": "table",
    view: "view",
    "materialized view": "view",
    function: "function",
    procedure: "function",
    aggregate: "function",
    sequence: "sequence",
    type: "type",
  };
</script>

<aside aria-label="Schema">
  <div class="head">
    <input
      type="search"
      placeholder="Filter"
      aria-label="Filter"
      value={catalog.filter}
      oninput={(event) => catalog.search(event.currentTarget.value)}
      onkeydown={(event) => {
        if (event.key === "Escape" && catalog.filter) {
          event.preventDefault();
          catalog.search("");
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          box.focus();
        }
      }}
    />
    <button class="icon" aria-label="Refresh schema" title="Refresh schema" onclick={() => catalog.refresh()}>
      <Icon name="refresh" />
    </button>
  </div>
  {#if catalog.error}
    <p class="error message" role="alert">{catalog.error}</p>
  {:else if catalog.filter && !rows.length && !catalog.loading}
    <p class="muted message">No matches</p>
  {/if}
  <div
    bind:this={box}
    bind:clientHeight={height}
    class="tree"
    role="tree"
    tabindex="0"
    aria-label="Schema tree"
    aria-busy={catalog.loading}
    aria-activedescendant={rows.length ? `${uid}-${rows[active]!.key}` : undefined}
    onscroll={() => (top = box.scrollTop)}
    onkeydown={keys}
  >
    <div style:height="{rows.length * HEIGHT}px">
      {#each shown as { row, index } (row.key)}
        <!-- The tree itself handles keys for its items. -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
        <div
          id="{uid}-{row.key}"
          class={["row", { active: index === active, plain: row.kind === "message" }]}
          role="treeitem"
          aria-label={row.kind === "object" && catalog.filter ? `${row.label} ${row.note}` : row.label}
          aria-level={row.depth + 1}
          aria-expanded={row.open}
          aria-selected={index === active}
          title={row.object ? `${row.schema}.${row.label}${row.object.arguments !== undefined ? `(${row.object.arguments})` : ""}` : undefined}
          style:top="{index * HEIGHT}px"
          style:padding-left="{4 + row.depth * 14}px"
          onclick={() => {
            activeKey = row.key;
            use(row);
          }}
        >
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span
            class={["chevron", { open: row.open }]}
            onclick={(event) => {
              if (row.open === undefined) return;
              event.stopPropagation();
              activeKey = row.key;
              catalog.toggle(row);
            }}
          >{#if row.open !== undefined}<Icon name="chevron" />{/if}</span>
          {#if row.object}<span class="muted glyph"><Icon name={icons[row.object.kind]!} /></span>{/if}
          <span class="label">{row.label}</span>
          {#if row.note}<span class="muted note">{row.note}</span>{/if}
        </div>
      {/each}
    </div>
  </div>
  <label class="system">
    <input
      type="checkbox"
      checked={catalog.system}
      onchange={(event) => catalog.showSystem(event.currentTarget.checked)}
    /> System schemas
  </label>
</aside>

<style>
  aside { display: grid; grid-template-rows: auto auto minmax(0, 1fr) auto; height: 100%; min-height: 0; background: var(--surface); }
  .head { display: flex; gap: 4px; padding: 6px; border-bottom: 1px solid var(--border); }
  .message { grid-row: 2; padding: 8px 12px; overflow-wrap: anywhere; }
  .tree { grid-row: 3; overflow: hidden auto; }
  .tree:focus-visible { outline: none; }
  .tree > div { position: relative; }
  .row { position: absolute; left: 0; right: 0; display: flex; align-items: center; height: 26px; padding-right: 8px; font-size: 13px; white-space: nowrap; cursor: pointer; }
  .row:hover { background: var(--raised); }
  .tree:focus .active { background: var(--selected); outline: 1px solid var(--accent); outline-offset: -1px; }
  .plain { color: var(--muted); cursor: default; }
  .chevron { display: grid; place-items: center; flex: none; width: 18px; height: 100%; }
  .chevron > :global(svg) { width: 12px; transition: transform 100ms; }
  .chevron.open > :global(svg) { transform: rotate(90deg); }
  .glyph { display: grid; margin-right: 6px; }
  .glyph > :global(svg) { width: 14px; }
  .label { overflow: hidden; text-overflow: ellipsis; }
  .note { margin-left: 6px; overflow: hidden; font-size: 12px; text-overflow: ellipsis; }
  .system { grid-row: 4; display: flex; align-items: center; gap: 8px; height: 30px; padding: 0 12px; border-top: 1px solid var(--border); font-size: 13px; }
</style>
