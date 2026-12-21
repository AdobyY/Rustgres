<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { api, type Cell } from "../lib/api";
  import { app, report } from "../lib/app.svelte";
  import { PAGE } from "../lib/grid/pages";
  import { isScaled, ROW_HEIGHT, rowAt, scrollFor, trackHeight } from "../lib/grid/scroll";
  import { cellText, copyText, isNumeric, toTsv } from "../lib/grid/text";
  import type { Result, Tab } from "../lib/tabs.svelte";
  import CellView from "./CellView.svelte";

  let { tab, result }: { tab: Tab; result: Result } = $props();

  const HEAD = 30;
  const GUTTER = 64;
  const CHAR = 7.9;
  const OVERSCAN = 4;
  const uid = $props.id();

  let box: HTMLDivElement;
  let height = $state(0);
  let width = $state(0);
  let scrollLeft = $state(0);
  /** The first visible row, with a fraction. */
  let first = $state(0);
  /** Where scrolling was last set from code, to tell those events from the user's. */
  let expected = NaN;

  let cursor = $state({ row: 0, column: 0 });
  let anchor = $state({ row: 0, column: 0 });
  let opened = $state<{ column: string; typeName: string; value: string | null; incomplete: boolean } | null>(null);

  const total = $derived(result.total ?? result.known);
  /** Until the end is known, one more page leaves room to scroll on. */
  const tracked = $derived(result.total ?? result.known + (result.canPage ? PAGE : 0));
  const viewport = $derived(Math.max(0, height - HEAD));
  const scaled = $derived(isScaled(tracked));

  // svelte-ignore state_referenced_locally
  let widths = $state(measure());
  const lefts = $derived.by(() => {
    let left = GUTTER;
    const edges = widths.map((w) => (left += w) - w);
    return [...edges, left];
  });

  function measure() {
    return result.columns.map((column, i) => {
      let longest = column.name.length + column.typeName.length + 1;
      for (const row of result.rows.slice(0, 100)) longest = Math.max(longest, cellText(row[i]!).length, 4);
      return Math.round(Math.min(400, longest * CHAR + 20));
    });
  }

  // svelte-ignore state_referenced_locally
  let measured = result.rows.length;
  $effect(() => {
    // Column widths follow the first 100 rows as they arrive, then stay put.
    if (measured >= 100 || result.rows.length <= measured) return;
    measured = result.rows.length;
    widths = untrack(measure);
  });

  const range = (from: number, to: number) => Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);
  const visibleRows = $derived(
    range(Math.max(0, Math.floor(first) - OVERSCAN), Math.min(tracked, Math.ceil(first + viewport / ROW_HEIGHT) + OVERSCAN)),
  );
  const visibleColumns = $derived(
    range(0, widths.length).filter((i) => lefts[i + 1]! > scrollLeft && lefts[i]! < scrollLeft + width + 100),
  );

  /** Where the track is scrolled to, given `first`. */
  const top = $derived(scrollFor(first, viewport, tracked));

  $effect(() => {
    if (visibleRows.length && result.canPage) {
      const from = visibleRows[0]!;
      const to = Math.max(from, Math.min(visibleRows.at(-1)!, tracked - 1));
      untrack(() => result.pages.ensure(from, to));
    }
  });

  function scrolled() {
    scrollLeft = box.scrollLeft;
    if (Math.abs(box.scrollTop - expected) < 1.5) return;
    expected = NaN;
    first = rowAt(box.scrollTop, viewport, tracked);
  }

  function scrollTo(row: number) {
    first = Math.min(Math.max(0, row), Math.max(0, tracked - viewport / ROW_HEIGHT));
    // The track may have just grown, so wait for it.
    return tick().then(() => {
      box.scrollTop = top;
      expected = box.scrollTop;
    });
  }

  /** On a scaled track one pixel covers many rows, so the wheel moves by rows instead. */
  function wheel(event: WheelEvent) {
    if (!scaled || event.ctrlKey || event.shiftKey || !event.deltaY) return;
    event.preventDefault();
    const pixels = event.deltaMode === 1 ? event.deltaY * ROW_HEIGHT : event.deltaMode === 2 ? event.deltaY * viewport : event.deltaY;
    scrollTo(first + pixels / ROW_HEIGHT);
  }

  onMount(() => {
    box.addEventListener("wheel", wheel, { passive: false });
    result.goToEnd = () => goToEnd();
    return () => (result.goToEnd = undefined);
  });

  async function goToEnd(column = cursor.column) {
    await result.settled;
    if (result.total === undefined) await result.count(tab);
    move(total - 1, column, false);
    box.focus();
  }

  function move(row: number, column: number, extend: boolean) {
    row = Math.max(0, Math.min(total - 1, row));
    column = Math.max(0, Math.min(result.columns.length - 1, column));
    cursor = { row, column };
    if (!extend) anchor = { row, column };
    const shown = viewport / ROW_HEIGHT;
    if (row < first) scrollTo(row);
    else if (row + 1 > first + shown) scrollTo(row + 1 - shown);
    const left = lefts[column] ?? 0;
    const right = lefts[column + 1] ?? left;
    if (left - GUTTER < box.scrollLeft) box.scrollLeft = left - GUTTER;
    else if (right > box.scrollLeft + width) box.scrollLeft = Math.min(right - width, left - GUTTER);
  }

  function keys(event: KeyboardEvent) {
    if (event.target !== box || !total) return;
    const { row, column } = cursor;
    const control = event.ctrlKey || event.metaKey;
    const page = Math.max(1, Math.floor(viewport / ROW_HEIGHT) - 1);
    const extend = event.shiftKey;
    const key = event.key;
    if (control && key.toLowerCase() === "c") report(copy());
    else if (control && key === "End") report(goToEnd(result.columns.length - 1));
    else if (control && key === "Home") move(0, 0, extend);
    else if (key === "ArrowUp") move(row - 1, column, extend);
    else if (key === "ArrowDown") move(row + 1, column, extend);
    else if (key === "ArrowLeft") move(row, column - 1, extend);
    else if (key === "ArrowRight") move(row, column + 1, extend);
    else if (key === "PageUp") move(row - page, column, extend);
    else if (key === "PageDown") move(row + page, column, extend);
    else if (key === "Home") move(row, 0, extend);
    else if (key === "End") move(row, result.columns.length - 1, extend);
    else if (key === "Enter") report(open());
    else return;
    event.preventDefault();
  }

  const selection = $derived({
    top: Math.min(cursor.row, anchor.row),
    bottom: Math.max(cursor.row, anchor.row),
    left: Math.min(cursor.column, anchor.column),
    right: Math.max(cursor.column, anchor.column),
  });
  const isSelected = (row: number, column: number) =>
    row >= selection.top && row <= selection.bottom && column >= selection.left && column <= selection.right;

  async function fullValue(row: number, column: number): Promise<{ value: string | null; incomplete: boolean }> {
    const cell = result.row(row)?.[column] ?? null;
    if (cell === null || typeof cell === "string") return { value: cell, incomplete: false };
    if (!result.canOpenCells) return { value: cell.short, incomplete: true };
    const { value } = await api<{ value: string | null }>(
      "GET",
      `/tabs/${tab.id}/results/${result.resultId}/cell?row=${row}&column=${column}`,
    );
    return { value, incomplete: false };
  }

  async function open() {
    const column = result.columns[cursor.column];
    if (!column || !result.row(cursor.row)) return;
    opened = { column: column.name, typeName: column.typeName, ...(await fullValue(cursor.row, cursor.column)) };
  }

  async function copy() {
    const { top, bottom, left, right } = selection;
    if (top === bottom && left === right) {
      const { value, incomplete } = await fullValue(top, left);
      if (incomplete) app.notice = "Only the start of this value was available to copy.";
      return copyText(value ?? "");
    }
    if (bottom - top >= 10_000) {
      app.notice = "Copy up to 10,000 rows at a time, or export the result.";
      return;
    }
    const rows: Cell[][] = [];
    if (result.canPage) await result.pages.fetch(top, bottom);
    for (let row = top; row <= bottom; row++) rows.push((result.row(row) ?? []).slice(left, right + 1));
    if (rows.flat().some((cell) => cell !== null && typeof cell === "object")) {
      app.notice = "Long values were copied only in part. Copy them one at a time, or export the result.";
    }
    await copyText(toTsv(rows));
  }

  function press(event: PointerEvent, row: number, column: number) {
    if (event.button !== 0) return;
    move(row, column, event.shiftKey);
  }

  function resize(event: PointerEvent, column: number) {
    event.preventDefault();
    event.stopPropagation();
    const handle = event.currentTarget as HTMLElement;
    const start = event.clientX - widths[column]!;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = (e) => (widths[column] = Math.max(40, e.clientX - start));
    handle.onpointerup = () => (handle.onpointermove = handle.onpointerup = null);
  }

  function closeValue() {
    opened = null;
    box.focus();
  }
</script>

<div class="wrap">
  {#if result.expired}
    <div class="banner" role="status">
      <span>This result is closed, so no more rows can be loaded.</span>
      <button onclick={() => report(tab.run(result.sql))}>Run again</button>
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    bind:this={box}
    bind:clientHeight={height}
    bind:clientWidth={width}
    class="grid"
    role="grid"
    tabindex="0"
    aria-label="Rows"
    aria-rowcount={result.total === undefined ? -1 : result.total + 1}
    aria-colcount={result.columns.length + 1}
    aria-multiselectable="true"
    aria-activedescendant={total && result.columns.length ? `${uid}-${cursor.row}-${cursor.column}` : undefined}
    onscroll={scrolled}
    onkeydown={keys}
  >
    <div class="head" role="row" aria-rowindex={1} style:width="{lefts.at(-1)}px">
      <span class="number" role="columnheader" aria-label="Row number"></span>
      {#each visibleColumns as i (i)}
        <span
          class={["cell", { right: isNumeric(result.columns[i]!.typeName) }]}
          role="columnheader"
          aria-colindex={i + 2}
          style:left="{lefts[i]}px"
          style:width="{widths[i]}px"
          title="{result.columns[i]!.name} ({result.columns[i]!.typeName})"
        >
          <span class="name">{result.columns[i]!.name}</span>
          <span class="type">{result.columns[i]!.typeName}</span>
          <span class="resize" aria-hidden="true" onpointerdown={(event) => resize(event, i)}></span>
        </span>
      {/each}
    </div>
    <div class="track" style:height="{trackHeight(tracked)}px" style:width="{lefts.at(-1)}px">
      {#each visibleRows as r (r)}
        {@render line(r)}
      {/each}
    </div>
  </div>
</div>

{#snippet line(r: number)}
  <div
    class={["row", { odd: r % 2 }]}
    role="row"
    aria-rowindex={r + 2}
    style:top="{top + (r - first) * ROW_HEIGHT}px"
    style:width="{lefts.at(-1)}px"
  >
    <span class="number" role="rowheader">{r < total ? (r + 1).toLocaleString("en") : ""}</span>
    {#each visibleColumns as i (i)}
      <!-- The version makes rows appear when their page arrives. -->
      {@render value(r, i, (void result.version, result.row(r)?.[i]))}
    {/each}
  </div>
{/snippet}

{#snippet value(r: number, i: number, cell: Cell | undefined)}
  <!-- The grid itself handles keys for its cells. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
  <span
    id="{uid}-{r}-{i}"
    class={["cell", {
      right: isNumeric(result.columns[i]!.typeName),
      null: cell === null,
      loading: cell === undefined,
      selected: isSelected(r, i),
      active: cursor.row === r && cursor.column === i,
    }]}
    role="gridcell"
    aria-colindex={i + 2}
    aria-selected={isSelected(r, i)}
    style:left="{lefts[i]}px"
    style:width="{widths[i]}px"
    onpointerdown={(event) => press(event, r, i)}
    onpointerenter={(event) => event.buttons === 1 && move(r, i, true)}
    ondblclick={() => report(open())}>{cell === null ? "NULL" : cell === undefined ? "" : cellText(cell).slice(0, 300)}</span
  >
{/snippet}

{#if opened}<CellView {...opened} close={closeValue} />{/if}

<style>
  .wrap { display: grid; grid-template-rows: auto minmax(0, 1fr); height: 100%; min-height: 0; }
  .banner { display: flex; align-items: center; gap: 12px; padding: 6px 16px; border-bottom: 1px solid var(--border); background: var(--raised); }
  .grid { grid-row: 2; position: relative; overflow: auto; font: 13px/28px var(--mono); overflow-anchor: none; user-select: none; }
  /* The active cell shows the focus. */
  .grid:has(.active):focus-visible { outline: none; }
  .grid:focus-visible { outline-offset: -2px; }
  .head { position: sticky; top: 0; z-index: 2; height: 30px; min-width: 100%; border-bottom: 1px solid var(--border); background: var(--surface); line-height: 30px; }
  .track { position: relative; }
  .row { position: absolute; left: 0; height: 28px; contain: layout style; }
  .row.odd { background: color-mix(in srgb, var(--surface) 50%, transparent); }
  .number { position: sticky; left: 0; z-index: 1; display: inline-block; width: 64px; height: 100%; padding-right: 8px; border-right: 1px solid var(--border); background: var(--surface); color: var(--muted); font-size: 12px; text-align: right; vertical-align: top; }
  .cell { position: absolute; top: 0; height: 100%; padding: 0 8px; overflow: hidden; border-right: 1px solid color-mix(in srgb, var(--border) 45%, transparent); text-overflow: ellipsis; white-space: nowrap; }
  .right { text-align: right; }
  .null { color: var(--muted); font-style: italic; }
  .loading::before { content: ""; display: inline-block; width: 60%; height: 8px; border-radius: 4px; background: var(--raised); }
  .selected { background: var(--selected); }
  .active { outline: 1px solid var(--field); outline-offset: -1px; }
  .grid:focus .active { outline: 2px solid var(--accent); outline-offset: -2px; }
  .head .cell { font-family: var(--sans); }
  .name { font-weight: 600; }
  .type { margin-left: 4px; color: var(--muted); font-size: 12px; }
  .resize { position: absolute; top: 0; right: 0; width: 7px; height: 100%; cursor: col-resize; touch-action: none; }
  .resize:hover { background: var(--field); }
</style>
