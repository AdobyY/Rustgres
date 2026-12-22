// Draws the PNG icons and the logo preview from the SVG files in docs/brand.
// Needs Playwright: cd web && npm ci && npx playwright install chromium
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("..", import.meta.url);
const { chromium } = createRequire(new URL("web/", root))("@playwright/test");
const read = (path) => readFileSync(new URL(path, root), "utf8");
const icon = read("docs/brand/rustgres-app-icon.svg");
// These are cut to a shape by the system, so the colour goes to the edges and the drawing stays inside.
const full = icon.replace('rx="16"', "");

const browser = await chromium.launch();
async function draw(svg, width, height, path, background = "transparent") {
  const page = await browser.newPage({ viewport: { width, height } });
  await page.setContent(`<body style="margin:0;background:${background}">${svg}`);
  await page.addStyleTag({ content: "svg{display:block;width:100vw;height:100vh}" });
  await page.screenshot({ path: fileURLToPath(new URL(path, root)), omitBackground: background === "transparent" });
  await page.close();
}
await draw(icon, 192, 192, "web/public/icon-192.png");
await draw(icon, 512, 512, "web/public/icon-512.png");
await draw(full, 512, 512, "web/public/icon-maskable-512.png");
await draw(full, 180, 180, "web/public/apple-touch-icon.png");
await draw(full, 180, 180, "site/apple-touch-icon.png");
await draw(read("docs/brand/rustgres-logo.svg"), 924, 352, "docs/brand/rustgres-logo-preview.png", "#fdfcfa");
await browser.close();
