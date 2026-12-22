import type { Page } from "@playwright/test";
import { expect, login, test } from "./fixtures";
import { button, cell, editor, run } from "./helpers";

const view = (page: Page) => page.getByRole("region", { name: "History" });
const entries = (page: Page) => view(page).getByRole("listitem");
const entry = (page: Page, text: string) => entries(page).filter({ hasText: text });

async function openHistory(page: Page) {
  await page.getByRole("tab", { name: "History" }).first().click();
  await button(page, "Open the full history").click();
  await expect(view(page)).toBeVisible();
}

test("every statement is kept with how it went", async ({ workspace: page }) => {
  await run(page, "select generate_series(1, 3) as n");
  await run(page, "select nope");
  await openHistory(page);
  await expect(entries(page)).toHaveCount(2);
  await expect(entry(page, "generate_series")).toContainText("3 rows");
  await expect(entry(page, "generate_series")).toContainText(/\d+ ms/);
  await expect(entry(page, "generate_series")).toContainText("shop");
  await expect(entry(page, "generate_series")).toContainText("Succeeded");
  await expect(entry(page, "nope")).toContainText("Failed");
  await expect(entry(page, "nope")).toContainText('column "nope" does not exist');
  // It is on the server, so another browser finds it too.
  await page.reload();
  await page.getByRole("tab", { name: "History" }).first().click();
  await expect(page.getByRole("list", { name: "Recent statements" }).getByRole("listitem")).toHaveCount(2);
});

test("entries are searched and filtered", async ({ page, backend }) => {
  await backend.connect({ name: "east" });
  await backend.connect({ name: "west" });
  await login(page);
  await run(page, "select 'apple'");
  await run(page, "select 'pear', nope");
  await page.getByRole("combobox", { name: "Connection", exact: true }).selectOption({ index: 1 });
  await run(page, "select 'western apple'");
  await openHistory(page);
  await expect(entries(page)).toHaveCount(1);
  await view(page).getByRole("combobox", { name: "Connection" }).selectOption({ label: "All connections" });
  await expect(entries(page)).toHaveCount(3);
  await view(page).getByRole("searchbox", { name: "Search history" }).fill("apple");
  await expect(entries(page)).toHaveCount(2);
  await view(page).getByRole("searchbox", { name: "Search history" }).fill("");
  await view(page).getByRole("button", { name: "Failed" }).click();
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText("pear");
  await view(page).getByRole("button", { name: "Cancelled" }).click();
  await expect(view(page)).toContainText("Nothing matches");
});

test("an entry is opened, run again and copied", async ({ workspace: page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await run(page, "select 'again'");
  await openHistory(page);
  await entry(page, "again").getByRole("button", { name: "Copy" }).click();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe("select 'again'");
  await entry(page, "again").getByRole("button", { name: "Open in a new tab" }).click();
  await expect(editor(page)).toHaveText("select 'again'");
  await expect(page.getByRole("gridcell")).toHaveCount(0);
  await page.getByRole("tab", { name: "History" }).last().click();
  await page.getByRole("tablist", { name: "Open tabs" });
  await entry(page, "again").first().getByRole("button", { name: "Run again" }).click();
  await expect(cell(page, "again")).toBeVisible();
});

test("pinned entries stay when the history is cleared", async ({ workspace: page }) => {
  await run(page, "select 'keep'");
  await run(page, "select 'drop'");
  await openHistory(page);
  await entry(page, "keep").getByRole("button", { name: "Pin" }).click();
  await expect(entry(page, "keep").getByRole("button", { name: "Unpin" })).toBeVisible();
  await view(page).getByRole("button", { name: "Clear history" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("cannot be undone");
  await dialog.getByRole("button", { name: "Clear history" }).click();
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText("keep");
  await view(page).getByRole("button", { name: "Clear history" }).click();
  await dialog.getByLabel("Also delete pinned statements").check();
  await dialog.getByRole("button", { name: "Clear history" }).click();
  await expect(view(page)).toContainText("No statements yet");
});

test("passwords are not kept", async ({ workspace: page }) => {
  await run(page, "begin; create role nobody_e2e password 'hunter2'; rollback");
  await openHistory(page);
  await expect(entry(page, "create role")).toContainText("password '***'");
  await expect(view(page)).not.toContainText("hunter2");
});

test("the list in the sidebar follows new runs", async ({ workspace: page }) => {
  await page.getByRole("tab", { name: "History" }).click();
  const list = page.getByRole("list", { name: "Recent statements" });
  await expect(page.getByText("No statements yet")).toBeVisible();
  await run(page, "select 'fresh'");
  await expect(list.getByRole("listitem")).toHaveCount(1);
  await list.getByRole("button", { name: /fresh/ }).click();
  await expect(page.getByRole("tab", { name: "query2" })).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toHaveText("select 'fresh'");
});

test("a statement whose password was left out is opened, not run", async ({ workspace: page, backend }) => {
  await backend.sql("create table logins(name text, password text); insert into logins values ('ada', 'x')");
  await run(page, "update logins set password = 'secret' where name = 'ada'");
  await openHistory(page);
  await entry(page, "update logins").getByRole("button", { name: "Run again" }).click();
  await expect(editor(page)).toContainText("password = '***'");
  await expect(page.getByText("A password was left out of this statement")).toBeVisible();
  expect(await backend.sql("select password from logins")).toEqual([["secret"]]);
});

test("errors are searched too", async ({ workspace: page }) => {
  await run(page, "select nope");
  await run(page, "select 1");
  await openHistory(page);
  await view(page).getByRole("searchbox", { name: "Search history" }).fill("does not exist");
  await expect(entries(page)).toHaveCount(1);
});
