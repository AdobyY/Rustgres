import { expect, test } from "vitest";
import { groupTables, type TableGroupNode } from "./table-groups";

const input = (...names: string[]) => names.map((name, oid) => ({ name, oid }));
const shape = (nodes: TableGroupNode<{ name: string; oid: number }>[]): unknown[] => nodes.map((node) =>
  node.kind === "prefix" ? [node.label, node.count, shape(node.children)] : [node.label, node.table.name]);

test("grouping is off by default and preserves full names", () => {
  const tables = input("auth_user", "auth_group", "plain");
  expect(groupTables(tables, "_", "none")).toEqual(tables.map((table) => ({ kind: "table", label: table.name, table })));
});

test("first separator groups table names but keeps remaining name", () => {
  expect(shape(groupTables(input("auth_group", "auth_user_history", "plain"), "_", "first"))).toEqual([
    ["auth", 2, [["group", "auth_group"], ["user_history", "auth_user_history"]]], ["plain", "plain"],
  ]);
});

test("nested folders preserve names, identity, counts and distinct names", () => {
  const tables = input("auth", "auth_user", "auth_user_groups", "auth_user_roles", "auth_group");
  expect(shape(groupTables(tables, "_", "all"))).toEqual([
    ["auth", 4, [["user", 2, [["groups", "auth_user_groups"], ["roles", "auth_user_roles"]]], ["user", "auth_user"], ["group", "auth_group"]]],
    ["auth", "auth"],
  ]);
});

test("literal multi-character separator and empty name segments never erase a name", () => {
  expect(shape(groupTables(input("__start", "a__b__c", "a____d", "end__", "x.y"), "__", "all"))).toEqual([
    ["a", 2, [["b", 1, [["c", "a__b__c"]]], ["__d", "a____d"]]], ["__start", "__start"], ["end__", "end__"], ["x.y", "x.y"],
  ]);
});

test("large groups retain every table once", () => {
  const tables = input(...Array.from({ length: 10_000 }, (_, i) => `product_${i}`));
  const groups = groupTables(tables, "_", "first");
  expect(groups).toHaveLength(1);
  const group = groups[0]!;
  if (group.kind !== "prefix") throw Error("Missing group");
  expect(group.count).toBe(10_000);
  expect(group.children.map((node) => node.kind === "table" && node.table)).toEqual(tables);
});
