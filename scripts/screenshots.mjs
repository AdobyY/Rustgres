// Takes the pictures of the README and the site, with made-up data. Needs the servers of the browser tests:
//   cd web && npm run build
//   docker compose -f compose.test.yaml up -d --wait pg19
//   docker compose -f compose.test.yaml run --rm cargo build
//   docker compose -f compose.test.yaml up -d --force-recreate app
// Usage: node scripts/screenshots.mjs [folder]
// It empties the first of those test servers.
import { createRequire } from "node:module";
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const { chromium, request } = createRequire(new URL("../web/package.json", import.meta.url))("@playwright/test");
const URL_ = "http://127.0.0.1:58432";
const out = process.argv[2] ?? "docs/images";
mkdirSync(out, { recursive: true });

const QUERY = `-- Who has spent the most since the summer?
SELECT
  c.name,
  c.city,
  count(*) AS orders,
  sum(o.total) AS spent,
  max(o.placed_at)::date AS last_order
FROM
  customers c
  JOIN orders o ON o.customer_id = c.id
WHERE
  o.status = 'delivered'
GROUP BY
  c.id
ORDER BY
  spent DESC;
`;

const api = await request.newContext({ baseURL: URL_ });
const send = async (method, path, data) => {
  const reply = await api[method](`/api${path}`, { data });
  if (!reply.ok()) throw new Error(`${method} ${path}: ${await reply.text()}`);
  return reply;
};
const run = async (connectionId, script) => {
  const text = await (await send("post", "/tabs/sample/run", { connectionId, script })).text();
  if (text.includes('"type":"failed"')) throw new Error(text.slice(0, 2000));
};
const server = { host: "pg19", port: 5432, user: "postgres", password: "test", sslMode: "disable", caCert: null, readOnly: false, color: null };

async function seed() {
  await send("post", "/login", { password: "test" });
  for (const tab of await (await api.get("/api/tabs")).json()) await send("delete", `/tabs/${tab.id}`);
  for (const c of await (await api.get("/api/connections")).json()) if (c.id !== "env") await send("delete", `/connections/${c.id}`);
  for (const q of await (await api.get("/api/saved")).json()) await send("delete", `/saved/${q.id}`);
  await send("delete", "/history?pinned=true");
  for (const name of ["layout", "preferences"]) await send("put", `/settings/${name}`, { value: "{}" });

  const admin = (await (await send("post", "/connections", { ...server, name: "admin", database: "postgres" })).json()).id;
  await run(admin, "DROP DATABASE IF EXISTS shop WITH (FORCE)");
  await run(admin, "CREATE DATABASE shop");
  await send("delete", `/connections/${admin}`);
  const id = (await (await send("post", "/connections", { ...server, name: "Oat & Sage", database: "shop", color: "green" })).json()).id;
  await run(id, readFileSync(new URL("sample.sql", import.meta.url), "utf8"));
  await send("post", "/connections", { ...server, name: "Staging", database: "shop", color: "amber", readOnly: true });
  await send("delete", "/history?pinned=true");
  await send("post", "/tabs/sample/disconnect");
  for (const [name, folder, sql, favorite] of [
    ["Best customers", "Sales", QUERY, true],
    ["Revenue by day", "Sales", "SELECT * FROM analytics.daily_sales ORDER BY day DESC", false],
    ["Low stock", "Warehouse", "SELECT name, stock FROM products WHERE stock < 20 ORDER BY stock", false],
    ["Orders without a shipment", "Warehouse", "SELECT o.id FROM orders o LEFT JOIN shipments s ON s.order_id = o.id WHERE s.order_id IS NULL", false],
  ]) await send("post", "/saved", { name, folder, sql, favorite, connectionId: null });
  return id;
}

await seed();
const browser = await chromium.launch();

async function open(theme, size = { width: 1440, height: 900 }) {
  await send("put", "/settings/theme", { value: theme });
  await send("put", "/settings/layout", { value: "{}" });
  const page = await browser.newPage({ viewport: size, deviceScaleFactor: 2, reducedMotion: "reduce" });
  await page.goto(URL_);
  await page.getByLabel("Password").fill("test");
  await page.getByRole("button", { name: "Log in" }).click();
  await page.getByRole("treeitem", { name: "orders", exact: true }).waitFor();
  return page;
}
const shot = (page, name) => page.screenshot({ path: join(out, `${name}.png`) });
const editor = (page) => page.getByRole("textbox", { name: "SQL" });
async function execute(page, sql) {
  await editor(page).press("Control+a");
  await editor(page).fill(sql);
  const reply = page.waitForResponse((r) => r.url().endsWith("/run"));
  await page.keyboard.press("Control+Shift+Enter");
  await (await reply).finished();
  await page.waitForTimeout(200);
}
const item = (page, name) => page.getByRole("treeitem", { name, exact: true });
const menu = async (page, on, choice) => {
  await on.click({ button: "right" });
  if (choice) await page.getByRole("menuitem", { name: choice, exact: true }).click();
};
async function command(page, name) {
  await page.keyboard.press("Control+k");
  await page.keyboard.type(name);
  await page.keyboard.press("Enter");
}

for (const theme of ["light", "dark"]) {
  const page = await open(theme);
  if (theme === "light") {
    for (const sql of [
      "SELECT count(*) FROM orders WHERE status = 'pending'", "SELECT * FROM analytics.daily_sales ORDER BY day DESC",
      "SELECT name, stock FROM products WHERE stock < 20 ORDER BY stock", "SELECT totl FROM orders", "SELECT order_total(42)",
      QUERY, QUERY, QUERY,
    ]) await execute(page, sql);
  } else await execute(page, QUERY);
  await editor(page).press("Control+Home");
  await page.getByRole("gridcell").nth(8).click();
  await shot(page, `query-${theme}`);
  await menu(page, item(page, "orders"));
  await shot(page, `menu-${theme}`);
  await page.keyboard.press("Escape");
  await menu(page, item(page, "public"), "Open diagram");
  await page.getByRole("group", { name: "orders", exact: true }).hover();
  await shot(page, `diagram-${theme}`);
  await command(page, "Open the full history");
  await page.getByRole("region", { name: "History" }).getByRole("listitem").first().waitFor();
  await shot(page, `history-${theme}`);
  await command(page, "Query statistics");
  await page.getByRole("region", { name: "Statistics" }).getByRole("row", { name: /Who has spent/ }).getByRole("button").click();
  await page.getByRole("region", { name: "Runs" }).getByRole("listitem").first().waitFor();
  await page.getByRole("tab", { name: "Saved" }).click();
  await shot(page, `statistics-${theme}`);
  await page.keyboard.press("Control+,");
  await page.getByRole("dialog", { name: "Settings" }).getByRole("tab", { name: "Editor" }).click();
  await shot(page, `settings-${theme}`);
  await page.keyboard.press("Escape");
  await page.getByRole("tab", { name: "Explorer" }).click();
  await item(page, "products").click();
  await page.getByRole("gridcell").nth(8).dblclick();
  await page.getByLabel("Edit value").fill("Sage notebook, lined");
  await page.keyboard.press("Enter");
  await page.getByRole("gridcell").nth(38).click();
  await page.getByRole("button", { name: "Delete row" }).click();
  await shot(page, `edit-${theme}`);
  await page.getByRole("button", { name: "Review 2 changes" }).click();
  await shot(page, `review-${theme}`);
  await page.close();
}
await browser.close();
await api.dispose();
