import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { button, editor } from "./helpers";

const options = (page: Page) => page.getByRole("listbox").getByRole("option");

test("completion shows types, views and functions of the database", async ({ workspace: page, backend }) => {
  await backend.sql(`create table orders(id int, total numeric(12,2)); create view order_totals as select 1 as n;
    create function order_tax(amount numeric) returns numeric language sql as 'select amount'`);
  await button(page, "Refresh all schemas").click();
  await expect(page.getByRole("treeitem", { name: "orders", exact: true })).toBeVisible();
  await editor(page).fill("select * from ");
  await page.keyboard.type("ord");
  await expect(options(page).filter({ hasText: /^orders/ })).toContainText("table");
  await expect(options(page).filter({ hasText: /^order_totals/ })).toContainText("view");
  await expect(options(page).filter({ hasText: /^order_tax/ })).toContainText("(amount numeric) → numeric");
  await page.keyboard.press("Escape");

  await editor(page).fill("");
  await page.keyboard.type("select date_tr");
  await options(page).filter({ hasText: /^date_trunc/ }).click();
  await page.keyboard.type("'day'");
  await expect(editor(page)).toHaveText("select date_trunc('day')");

  await editor(page).fill("select * from orders o where o.");
  await page.keyboard.type("t");
  await expect(options(page).filter({ hasText: /^total/ })).toContainText("numeric(12,2)");
});

test("completion follows a table created here", async ({ workspace: page }) => {
  await editor(page).fill("create table brand_new(only_here int)");
  await page.keyboard.press("Control+Enter");
  await expect(page.getByRole("treeitem", { name: "brand_new" })).toBeVisible();
  await editor(page).fill("select * from ");
  await page.keyboard.type("brand");
  await expect(options(page).filter({ hasText: /^brand_new/ })).toBeVisible();
});

test("the formatter lays out the statement at the cursor, and can be undone", async ({ workspace: page }) => {
  await editor(page).fill("select   a,b from t;\nselect 2 , 3");
  await page.keyboard.press("Control+Home");
  await button(page, "Format").click();
  const lines = () => page.locator(".cm-line").allTextContents();
  await expect.poll(lines).toEqual(["SELECT", "  a,", "  b", "FROM", "  t;", "select 2 , 3"]);
  await editor(page).press("Control+z");
  await expect.poll(lines).toEqual(["select   a,b from t;", "select 2 , 3"]);
});

test("the formatter works on a selection, by shortcut", async ({ workspace: page }) => {
  await editor(page).fill("select 1;select 2");
  await page.keyboard.press("Control+a");
  await page.keyboard.press("Control+Shift+F");
  await expect(editor(page)).toHaveText(/SELECT\s*1;\s*SELECT\s*2/);
});

test("text that cannot be formatted is left alone, with the reason", async ({ workspace: page }) => {
  await editor(page).fill("select (1");
  await button(page, "Format").click();
  await expect(page.getByRole("alert")).toContainText("could not be formatted");
  await expect(editor(page)).toHaveText("select (1");
});
