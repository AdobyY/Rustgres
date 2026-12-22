import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { button, editor, run } from "./helpers";

const view = (page: Page) => page.getByRole("region", { name: "Statistics" });

async function command(page: Page, name: string) {
  await page.keyboard.press("Control+k");
  await page.keyboard.type(name);
  await page.keyboard.press("Enter");
}

test("statistics come from the runs that were kept", async ({ workspace: page }) => {
  await run(page, "select generate_series(1, 5) as n");
  await run(page, "select generate_series(1, 5) as n");
  await run(page, "select nope");
  await command(page, "Query statistics");
  await expect(view(page)).toContainText("history");
  const query = view(page).getByRole("row", { name: /generate_series/ });
  await expect(query.getByRole("cell")).toHaveText([/generate_series/, "2", "100%", /ms/, /ms/, /ms/, "5"]);
  await expect(view(page).getByRole("row", { name: /nope/ }).getByRole("cell").nth(2)).toHaveText("0%");
  await query.getByRole("button").first().click();
  const details = view(page).getByRole("region", { name: "Runs" });
  await expect(details.getByRole("listitem")).toHaveCount(2);
  await button(page, "Open in a new tab").click();
  await expect(editor(page)).toHaveText("select generate_series(1, 5) as n");
});

test("nothing run means nothing to show", async ({ workspace: page }) => {
  await command(page, "Query statistics");
  await expect(view(page)).toContainText("No statements yet");
});

test("a plan leads to the statement's own runs", async ({ workspace: page }) => {
  await run(page, "select 1 as one");
  await button(page, "Explain").click();
  await page.getByRole("menuitem", { name: "Explain", exact: true }).click();
  await expect(page.getByRole("region", { name: "Plan" })).toContainText("Result");
  await button(page, "Statistics").click();
  await expect(view(page).getByRole("region", { name: "Runs" }).getByRole("listitem")).toHaveCount(1);
});
