import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { expect, login, test } from "./fixtures";
import { button, menuItem, run, treeItem } from "./helpers";

// Colours are measured once nothing fades in any more.
test.use({ contextOptions: { reducedMotion: "reduce" } });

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

  test(`the other screens have none either in the ${theme} theme`, async ({ page, backend }) => {
    test.setTimeout(60_000);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
    await backend.sql("create table a(id int primary key); create table b(id int primary key, a int references a)");
    await backend.connect();
    await login(page);
    await expect(treeItem(page, "public")).toBeVisible();
    await run(page, "select 1 as n, true as b");
    await run(page, "select 1 as n, true as b");
    await button(page, "Filter").click();
    await page.getByRole("gridcell").first().click({ button: "right" });
    await expect(page.getByRole("menu")).toBeVisible();
    await check(page, "results with filters and a menu");
    await page.keyboard.press("Escape");
    await run(page, "select nope");
    await page.getByRole("tab", { name: "History" }).click();
    await expect(page.getByRole("list", { name: "Recent statements" }).getByRole("listitem")).toHaveCount(3);
    await button(page, "Open the full history").click();
    await expect(page.getByRole("region", { name: "History" }).getByRole("listitem")).toHaveCount(3);
    await check(page, "history");
    await button(page, "Clear history").click();
    await check(page, "question");
    await button(page, "Cancel").click();

    await page.getByRole("tab", { name: "query1" }).click();
    await page.keyboard.press("Control+s");
    await expect(page.getByRole("dialog")).toBeVisible();
    await check(page, "save dialog");
    await page.getByRole("dialog").getByRole("button", { name: "Save", exact: true }).click();
    await page.getByRole("tab", { name: "Saved" }).click();
    await expect(page.getByRole("region", { name: "Saved queries" }).getByRole("listitem")).toHaveCount(1);
    await page.keyboard.press("Control+k");
    await page.keyboard.type("query statistics");
    await page.keyboard.press("Enter");
    await page.getByRole("region", { name: "Statistics" }).getByRole("row", { name: /true as b/ }).getByRole("button").click();
    await expect(page.getByRole("region", { name: "Runs" }).getByRole("listitem")).toHaveCount(2);
    await check(page, "saved queries and statistics");

    await page.getByRole("tab", { name: "Explorer" }).click();
    await treeItem(page, "public").click({ button: "right" });
    await menuItem(page, "Open diagram").click();
    await expect(page.getByRole("region", { name: "Diagram" }).getByRole("group")).toHaveCount(2);
    await check(page, "diagram");
    await button(page, "Choose tables").click();
    await check(page, "tables of the diagram");
    await page.keyboard.press("Escape");

    await page.keyboard.press("Control+,");
    const settings = page.getByRole("dialog", { name: "Settings" });
    for (const name of ["General", "Editor", "Execution", "Results", "Connections", "Shortcuts"]) {
      await settings.getByRole("tab", { name }).click();
      await check(page, `settings: ${name}`);
    }
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+k");
    await page.keyboard.type("manage connections");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { name: "Connections" })).toBeVisible();
    await check(page, "connections");
  });
}
