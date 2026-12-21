import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { expect, login, test } from "./fixtures";

async function check(page: Page, screen: string) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  const found = violations
    .filter((v) => v.impact === "serious" || v.impact === "critical")
    .map((v) => `${v.id}: ${v.nodes.map((n) => `${n.target} ${n.any[0]?.message ?? ""}`).join("; ")}`);
  expect.soft(found, screen).toEqual([]);
}

for (const theme of ["dark", "light"] as const) {
  test(`no serious accessibility problems in the ${theme} theme`, async ({ page, backend }) => {
    await page.emulateMedia({ colorScheme: theme });
    await page.goto("/");
    await expect(page.getByLabel("Password")).toBeVisible();
    await check(page, "login");
    await login(page);
    await page.getByRole("button", { name: "Save and connect" }).click();
    await expect(page.getByLabel("Database")).toHaveAccessibleDescription("Enter the database.");
    await check(page, "connection form with errors");

    await backend.sql("create table t(id int primary key, name text); insert into t values (1, 'a'), (2, null), (3, 'c')");
    await backend.connect();
    await page.reload();
    const editor = page.getByRole("textbox", { name: "SQL" });
    await editor.fill("select 1 as n, null as nothing, 'text' as t -- note");
    await page.keyboard.press("Control+Enter");
    await expect(page.getByRole("gridcell").first()).toBeVisible();
    await check(page, "query result");
    await editor.fill("select nope");
    await page.keyboard.press("Control+Enter");
    await expect(page.getByRole("alert")).toBeVisible();
    await check(page, "query error");
    await editor.fill("select 1");
    await page.keyboard.press("Alt+Shift+E");
    await expect(page.getByRole("region", { name: "Plan" })).toBeVisible();
    await check(page, "plan");

    await page.keyboard.press("Control+p");
    await page.keyboard.type("t");
    await page.getByRole("option", { name: /^t\b/ }).first().click();
    await page.getByRole("gridcell", { name: "a", exact: true }).dblclick();
    await page.getByLabel("Edit value").fill("changed");
    await page.keyboard.press("Enter");
    await page.getByRole("gridcell", { name: "c", exact: true }).click();
    await page.getByRole("button", { name: "Delete row" }).click();
    await page.getByRole("button", { name: "Add row" }).click();
    await check(page, "staged changes");
    await page.getByRole("button", { name: "Review 3 changes" }).click();
    await expect(page.getByRole("region", { name: "Review" })).toBeVisible();
    await check(page, "review");
    await page.getByRole("tab", { name: "Details" }).click();
    await expect(page.getByText("CREATE TABLE")).toBeVisible();
    await check(page, "details");
    await page.keyboard.press("Control+k");
    await expect(page.getByRole("listbox")).toBeVisible();
    await check(page, "palette");
  });
}
