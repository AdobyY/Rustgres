import { Graph, layout } from "@dagrejs/dagre";

export interface Column {
  name: string;
  typeName: string;
  nullable: boolean;
  primary: boolean;
  foreign: boolean;
  unique: boolean;
}

export interface Table {
  oid: number;
  name: string;
  columns: Column[];
}

/** A foreign key. The table `from` refers to the table `to`. */
export interface Key {
  name: string;
  from: number;
  fromColumns: string[];
  to: number;
  toColumns: string[];
  /** Whether at most one row can refer to each row of the other table. */
  unique: boolean;
  /** Whether a row can refer to none. */
  optional: boolean;
}

export interface Place {
  x: number;
  y: number;
}
export type Places = Record<number, Place>;

export const WIDTH = 240;
export const HEAD = 32;
export const ROW = 22;
const GAP = 48;

export const heightOf = (table: Table) => HEAD + table.columns.length * ROW + 6;

/** Places tables so that those that belong together are near each other. */
export function arrange(tables: Table[], keys: Key[]): Places {
  const places: Places = {};
  const related = new Set(keys.filter((key) => key.from !== key.to).flatMap((key) => [key.from, key.to]));
  const linked = tables.filter((table) => related.has(table.oid));
  const graph = new Graph();
  graph.setGraph({ rankdir: "LR", nodesep: GAP, ranksep: 110 });
  graph.setDefaultEdgeLabel(() => ({}));
  for (const table of linked) graph.setNode(String(table.oid), { width: WIDTH, height: heightOf(table) });
  for (const key of keys) if (key.from !== key.to) graph.setEdge(String(key.from), String(key.to));
  if (linked.length) layout(graph);
  for (const table of linked) {
    const { x, y } = graph.node(String(table.oid)) as Place;
    places[table.oid] = { x: Math.round(x - WIDTH / 2), y: Math.round(y - heightOf(table) / 2) };
  }

  // Tables without keys would make one endless column, so they go in rows below the others.
  const box = bounds(linked, places);
  const across = Math.max(4, Math.floor(box.width / (WIDTH + GAP)));
  let y = linked.length ? box.y + box.height + GAP * 1.5 : 0;
  const loose = tables.filter((table) => !related.has(table.oid));
  for (let i = 0; i < loose.length; i += across) {
    const row = loose.slice(i, i + across);
    row.forEach((table, column) => (places[table.oid] = { x: box.x + column * (WIDTH + GAP), y }));
    y += Math.max(...row.map(heightOf)) + GAP;
  }
  return places;
}

export interface Box extends Place {
  width: number;
  height: number;
}

/** The smallest box around all tables. */
export function bounds(tables: Table[], places: Places): Box {
  const placed = tables.filter((table) => places[table.oid]);
  if (!placed.length) return { x: 0, y: 0, width: 0, height: 0 };
  const x = Math.min(...placed.map((table) => places[table.oid]!.x));
  const y = Math.min(...placed.map((table) => places[table.oid]!.y));
  const right = Math.max(...placed.map((table) => places[table.oid]!.x + WIDTH));
  const bottom = Math.max(...placed.map((table) => places[table.oid]!.y + heightOf(table)));
  return { x, y, width: right - x, height: bottom - y };
}

export const SCALE = { least: 0.1, most: 2.5 };
const MARGIN = 40;

/** Shows all of a box in the middle of the window, at its real size when there is room. */
export function fit(box: Box, width: number, height: number) {
  const wanted = Math.min((width - MARGIN * 2) / (box.width || 1), (height - MARGIN * 2) / (box.height || 1), 1);
  const scale = Math.max(SCALE.least, wanted);
  return { scale, x: (width - box.width * scale) / 2 - box.x * scale, y: (height - box.height * scale) / 2 - box.y * scale };
}

/** Where a line meets a table: `side` is -1 on the left and 1 on the right. */
interface End extends Place {
  side: 1 | -1;
}

/** The line of a foreign key, or nothing when one of its tables is not shown. */
export function connect(key: Key, tables: Table[], places: Places): { start: End; end: End; path: string } | undefined {
  const [from, to] = [key.from, key.to].map((oid) => tables.find((table) => table.oid === oid));
  if (!from || !to || !places[key.from] || !places[key.to]) return;
  const [a, b] = [places[key.from]!, places[key.to]!];
  const row = (table: Table, name: string | undefined) => Math.max(0, table.columns.findIndex((column) => column.name === name));
  const at = (place: Place, table: Table, column: string | undefined, side: 1 | -1): End => ({
    x: side === 1 ? place.x + WIDTH : place.x, y: place.y + HEAD + ROW * (row(table, column) + 0.5), side,
  });
  // Lines leave on the sides that face each other. Tables above one another both use the right.
  const over = a.x < b.x + WIDTH && b.x < a.x + WIDTH;
  const start = at(a, from, key.fromColumns[0], over || a.x < b.x ? 1 : -1);
  const end = at(b, to, key.toColumns[0], over || b.x < a.x ? 1 : -1);
  const bend = over ? 50 : Math.max(30, Math.abs(end.x - start.x) / 2);
  const path = `M${start.x} ${start.y}C${start.x + start.side * bend} ${start.y} ${end.x + end.side * bend} ${end.y} ${end.x} ${end.y}`;
  return { start, end, path };
}

export interface Saved {
  places: Places;
  /** The tables chosen. Empty means all. */
  tables: number[];
}

export function readSaved(text: string | null): Saved {
  try {
    const saved = JSON.parse(text ?? "{}") ?? {};
    const places = Object.entries((saved.places ?? {}) as Places).filter(([, p]) => Number.isFinite(p?.x) && Number.isFinite(p?.y));
    const tables = Array.isArray(saved.tables) ? saved.tables.filter(Number.isInteger) : [];
    return { places: Object.fromEntries(places), tables };
  } catch {
    return { places: {}, tables: [] };
  }
}
