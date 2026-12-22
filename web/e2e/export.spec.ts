import { readFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";

const status = (page: Page) => page.getByRole("status", { name: "Tab status" });

async function run(page: Page, sql: string) {
  await page.getByRole("textbox", { name: "SQL" }).fill(sql);
  await page.keyboard.press("Control+Shift+Enter");
  await expect(status(page)).toContainText(" ms");
}

async function save(page: Page, format: string) {
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: `Export ${format}` }).click();
  const download = await waiting;
  return { name: download.suggestedFilename(), text: await readFile(await download.path(), "utf8") };
}

test("a large result is exported whole", async ({ workspace: page }) => {
  await run(page, "select g as id, 'row ' || g as label from generate_series(1, 200000) g");
  const file = await save(page, "CSV");
  expect(file.name).toBe("query1.csv");
  expect(file.text.split("\r\n")).toHaveLength(200_002);
  await expect(status(page)).not.toContainText("Exporting");
  await page.getByRole("button", { name: "Go to end" }).click();
  await expect(page.getByRole("gridcell", { name: "row 200000" })).toBeVisible();
});

test("small and direct results are exported too", async ({ workspace: page }) => {
  await run(page, "select 1 as a, null as b, true as c, 'é' as d");
  expect(JSON.parse((await save(page, "JSON")).text)).toEqual([{ a: 1, b: null, c: true, d: "é" }]);
  await run(page, "create table t(a int); insert into t values (1), (2) returning a");
  expect((await save(page, "CSV")).text).toBe("a\r\n1\r\n2\r\n");
});

test("an incomplete export asks first", async ({ workspace: page }) => {
  await run(page, "select generate_series(1, 2000) as n; select 1");
  await page.getByRole("tab", { name: "Result 1" }).click();
  await page.getByRole("button", { name: "Export CSV" }).click();
  await expect(page.getByRole("dialog")).toContainText("first 500 rows");
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export anyway" }).click();
  expect((await readFile(await (await waiting).path(), "utf8")).split("\r\n")).toHaveLength(502);
});

test("a running export shows and can be cancelled", async ({ workspace: page }) => {
  await run(page, "select g, case when g > 1500 then pg_sleep(20) end from generate_series(1, 3000) g");
  await page.getByRole("button", { name: "Export CSV" }).click();
  await expect(status(page)).toContainText("Exporting");
  await page.waitForTimeout(300);
  await page.keyboard.press("Escape");
  await expect(status(page)).not.toContainText("Exporting");
  await expect(page.getByRole("alert")).toContainText("statement was cancelled");
});
