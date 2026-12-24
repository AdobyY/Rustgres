import { expect, test } from "vitest";
import { DEFAULTS, readPreferences } from "./options";

test("nothing saved means the defaults", () => {
  expect(readPreferences(null)).toEqual(DEFAULTS);
  expect(readPreferences("not json")).toEqual(DEFAULTS);
  expect(readPreferences("[1]")).toEqual(DEFAULTS);
});

test("saved values replace the defaults, one by one", () => {
  const read = readPreferences('{"fontSize":16,"rowLimit":1000,"autocommit":false,"nullText":"∅"}');
  expect(read).toEqual({ ...DEFAULTS, fontSize: 16, rowLimit: 1000, autocommit: false, nullText: "∅" });
});

test("values that make no sense are ignored", () => {
  const text = JSON.stringify({
    density: "huge", fontSize: 400, tabSize: "2", rowLimit: -1, timeout: 1.5, pageSize: 0, wrap: "yes",
    nullText: "x".repeat(40), unknown: 1,
  });
  expect(readPreferences(text)).toEqual(DEFAULTS);
});

test("table grouping settings survive reload and reject invalid values", () => {
  expect(readPreferences('{"tableGrouping":"all","tableSeparator":"__"}')).toEqual({ ...DEFAULTS, tableGrouping: "all", tableSeparator: "__" });
  expect(readPreferences('{"tableGrouping":"unknown","tableSeparator":""}')).toEqual(DEFAULTS);
});
