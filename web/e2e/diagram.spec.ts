import type { Page } from "@playwright/test";
import { expect, test, type Backend } from "./fixtures";
import { button, menuItem, treeItem } from "./helpers";

const view = (page: Page) => page.getByRole("region", { name: "Diagram" });
const table = (page: Page, name: string) => view(page).getByRole("group", { name, exact: true });
const SHOP = `create table customers(id int primary key, email text unique);
  create table orders(id int primary key, customer_id int not null references customers, note text);
  create table profiles(customer_id int primary key references customers);
  create table loose(id int)`;

async function open(page: Page, backend: Backend, sql = SHOP) {
  await backend.sql(sql);
  await treeItem(page, "public").click({ button: "right" });
  await menuItem(page, "Open diagram").click();
}

test("tables, keys and how they relate are drawn", async ({ workspace: page, backend }) => {
  await open(page, backend);
  await expect(view(page).getByRole("group")).toHaveCount(4);
  await expect(table(page, "orders")).toContainText("customer_id");
  await expect(table(page, "orders").getByLabel("Foreign key")).toHaveCount(1);
  await expect(table(page, "customers").getByLabel("Primary key")).toHaveCount(1);
  await expect(view(page).getByLabel("orders.customer_id refers to customers.id, many to one")).toHaveCount(1);
  await expect(view(page).getByLabel("profiles.customer_id refers to customers.id, one to one")).toHaveCount(1);
});

test("the diagram zooms, fits, and remembers where tables were put", async ({ workspace: page, backend }) => {
  await open(page, backend);
  const zoom = view(page).getByRole("status", { name: "Zoom" });
  await button(page, "Fit to window").click();
  const fitted = await zoom.textContent();
  await button(page, "Zoom in").click();
  await expect(zoom).not.toHaveText(fitted!);
  await button(page, "Fit to window").click();
  await expect(zoom).toHaveText(fitted!);

  const before = (await table(page, "loose").boundingBox())!;
  const kept = page.waitForResponse((r) => r.request().method() === "PUT" && r.url().includes("/settings/diagram.") && r.ok());
  await page.mouse.move(before.x + 20, before.y + 10);
  await page.mouse.down();
  await page.mouse.move(before.x + 60, before.y + 50, { steps: 4 });
  await page.mouse.move(before.x + 100, before.y + 70, { steps: 4 });
  await page.mouse.up();
  await kept;
  const at = () => table(page, "loose").getAttribute("transform");
  const moved = await at();
  await page.reload();
  await treeItem(page, "public").click({ button: "right" });
  await menuItem(page, "Open diagram").click();
  await expect.poll(at).toBe(moved);
  await button(page, "Arrange again").click();
  await expect.poll(at).not.toBe(moved);
});

test("the tables to show can be chosen", async ({ workspace: page, backend }) => {
  await open(page, backend);
  await button(page, "Choose tables").click();
  const dialog = page.getByRole("dialog", { name: "Tables in the diagram" });
  await dialog.getByRole("button", { name: "None" }).click();
  await dialog.getByLabel("orders").check();
  await dialog.getByLabel("customers").check();
  await dialog.getByRole("button", { name: "Show 2 tables" }).click();
  await expect(view(page).getByRole("group")).toHaveCount(2);
  await expect(view(page).getByLabel(/many to one/)).toHaveCount(1);
});

test("a very large schema asks which tables first", async ({ workspace: page, backend }) => {
  await open(page, backend, "do $$ begin for i in 1..70 loop execute format('create table t_%s(id int)', i); end loop; end $$");
  const dialog = page.getByRole("dialog", { name: "Tables in the diagram" });
  await expect(dialog).toContainText("70 tables");
  await dialog.getByLabel("t_1", { exact: true }).check();
  await dialog.getByRole("button", { name: "Show 1 table" }).click();
  await expect(view(page).getByRole("group")).toHaveCount(1);
});

test("a schema without tables says so", async ({ workspace: page, backend }) => {
  await open(page, backend, "select 1");
  await expect(view(page)).toContainText("no tables");
});

test("a diagram never holds more than 60 tables", async ({ workspace: page, backend }) => {
  await backend.sql("do $$ begin for i in 1..62 loop execute format('create table t%s(a int)', i); end loop; end $$");
  await button(page, "Refresh all schemas").click();
  await treeItem(page, "public").click({ button: "right" });
  await menuItem(page, "Open diagram").click();
  // It asks by itself, because there are more.
  const dialog = page.getByRole("dialog", { name: "Tables in the diagram" });
  await dialog.getByRole("button", { name: "All" }).click();
  await dialog.getByRole("button", { name: "Show 60 tables" }).click();
  await expect(page.getByText("60 of 62 tables")).toBeVisible();
});
