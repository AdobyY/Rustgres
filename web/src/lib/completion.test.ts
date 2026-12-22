import { expect, test } from "vitest";
import { columnsIn, functionOptions, namespace, type Known } from "./completion";

const sales: Known = {
  tables: [
    { name: "orders", kind: "table", columns: [{ name: "id", typeName: "bigint" }, { name: "Total due", typeName: "numeric(12,2)" }] },
    { name: "recent", kind: "view", columns: [{ name: "id", typeName: "bigint" }] },
  ],
  functions: [{ name: "tax_of", arguments: "amount numeric", returns: "numeric" }, { name: "tidy", arguments: "", returns: null }],
};

test("tables and columns say what they are, and are quoted where needed", () => {
  const tree = namespace({ sales }, ["sales", "empty"]) as Record<string, any>;
  expect(tree.empty).toEqual({});
  expect(tree.sales.orders.self).toMatchObject({ label: "orders", type: "table" });
  expect(tree.sales.recent.self).toMatchObject({ type: "view" });
  expect(tree.sales.orders.children).toEqual([
    { label: "id", apply: "id", type: "column", detail: "bigint" },
    { label: "Total due", apply: '"Total due"', type: "column", detail: "numeric(12,2)" },
  ]);
});

test("columns are offered for the tables a text mentions", () => {
  const found = columnsIn({ sales }, "select  from orders o");
  expect(found.map((option) => [option.label, option.detail])).toEqual([["id", "bigint · orders"], ["Total due", "numeric(12,2) · orders"]]);
  expect(columnsIn({ sales }, "select 1")).toEqual([]);
});

test("functions of the database come with those of Postgres", () => {
  const options = functionOptions({ sales, public: { tables: [], functions: [{ name: "slug", arguments: "text", returns: "text" }] } }, "public");
  const find = (label: string) => options.find((option) => option.label === label);
  expect(find("sales.tax_of")).toMatchObject({ type: "function", detail: "(amount numeric) → numeric" });
  expect(find("slug")).toMatchObject({ detail: "(text) → text" });
  expect(find("coalesce")).toBeDefined();
  expect(find("date_trunc")?.detail).toContain("(");
});
