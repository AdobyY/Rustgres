import { expect, test } from "vitest";
import { arrange, bounds, connect, fit, HEAD, readSaved, ROW, WIDTH, type Key, type Table } from "./diagram";

const table = (oid: number, ...names: string[]): Table => ({
  oid, name: `t${oid}`,
  columns: names.map((name) => ({ name, typeName: "integer", nullable: false, primary: false, foreign: false, unique: false })),
});
const key = (from: number, to: number): Key => ({
  name: "k", from, fromColumns: ["ref"], to, toColumns: ["id"], unique: false, optional: false,
});
const tables = [table(1, "id"), table(2, "id", "ref"), table(3, "id")];

test("tables are placed apart, related or not", () => {
  const places = arrange(tables, [key(2, 1)]);
  const boxes = tables.map((t) => ({ ...places[t.oid]!, height: HEAD + t.columns.length * ROW }));
  for (const [i, a] of boxes.entries()) {
    for (const b of boxes.slice(i + 1)) {
      const apart = a.x + WIDTH <= b.x || b.x + WIDTH <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
      expect(apart).toBe(true);
    }
  }
});

test("a table that refers to itself is no problem", () => {
  expect(Object.keys(arrange(tables, [key(2, 2)]))).toHaveLength(3);
});

test("a line joins the columns on the sides that face each other", () => {
  const places = { 1: { x: 0, y: 0 }, 2: { x: 500, y: 0 } };
  const line = connect(key(2, 1), tables, places)!;
  expect(line.start).toEqual({ x: 500, y: HEAD + ROW * 1.5, side: -1 });
  expect(line.end).toEqual({ x: WIDTH, y: HEAD + ROW * 0.5, side: 1 });
  expect(connect(key(2, 9), tables, places)).toBeUndefined();
});

test("fitting shows everything, and never enlarges", () => {
  const box = bounds(tables, { 1: { x: 0, y: 0 }, 2: { x: 2000, y: 0 }, 3: { x: 0, y: 900 } });
  const view = fit(box, 800, 600);
  expect(view.scale).toBeLessThan(1);
  expect(box.width * view.scale).toBeLessThanOrEqual(800);
  expect(box.height * view.scale).toBeLessThanOrEqual(600);
  expect(fit({ x: 0, y: 0, width: 10, height: 10 }, 800, 600).scale).toBe(1);
});

test("what was saved is checked", () => {
  expect(readSaved(null)).toEqual({ places: {}, tables: [] });
  expect(readSaved("{")).toEqual({ places: {}, tables: [] });
  expect(readSaved('{"places":{"1":{"x":5,"y":6},"2":{"x":"a","y":1}},"tables":[1,"b"]}')).toEqual({
    places: { 1: { x: 5, y: 6 } }, tables: [1],
  });
});
