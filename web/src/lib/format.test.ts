import { expect, test } from "vitest";
import { formatSql } from "./format";

const style = { tabSize: 2, keywordCase: "upper" as const };

test("queries are laid out as asked", async () => {
  expect(await formatSql("select a,b from t where x=1 and y is null", style)).toBe(
    "SELECT\n  a,\n  b\nFROM\n  t\nWHERE\n  x = 1\n  AND y IS NULL",
  );
  expect(await formatSql("Select a from t", { tabSize: 4, keywordCase: "lower" })).toBe("select\n    a\nfrom\n    t");
  expect(await formatSql("Select a From t", { tabSize: 2, keywordCase: "preserve" })).toContain("Select");
});

test("what only Postgres has survives", async () => {
  const text = await formatSql(
    "select data->>'a', x::int, $$it's; here$$, '{1}'::int[] from t where data @> '{\"a\":1}' -- note", style,
  );
  for (const part of ["data ->> 'a'", "x::int", "$$it's; here$$", "@> '{\"a\":1}'", "-- note"]) expect(text).toContain(part);
});

test("a final semicolon stays and strings keep their case", async () => {
  expect(await formatSql("select 'Select From';", style)).toBe("SELECT\n  'Select From';");
});

test("text that cannot be read is refused", async () => {
  await expect(formatSql("select (a from t", style)).rejects.toThrow(/line 1/i);
});
