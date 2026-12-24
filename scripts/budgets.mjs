// Measures the image against its budgets and fails when one is exceeded.
// Needs Playwright: cd web && npm ci && npx playwright install chromium
// Usage: node scripts/budgets.mjs [--no-build]
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const LIMITS = {
  "Image size, compressed": [20, "MB"],
  Startup: [1000, "ms"],
  "First page load, compressed": [300, "KB"],
  "Idle memory": [30, "MB"],
  "Memory while reading 1,000,000 rows": [60, "MB"],
  "Memory while importing 1,000,000 rows": [60, "MB"],
};
const ROWS = 1_000_000;
const PAGE = 500;
/** The largest part of a file that the server takes. */
const PART = 8 * 1024 * 1024;
const IMAGE = "rustgres:budget";
const APP = "rustgres-budget-app";
const DB = "rustgres-budget-db";
const NETWORK = "rustgres-budget";
const PASSWORD = "budget";

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const docker = (...args) =>
  execFileSync("docker", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
const quietly = (...args) => {
  try {
    docker(...args);
  } catch {
    // It did not exist.
  }
};
const cleanUp = () => {
  quietly("rm", "-fv", APP, DB);
  quietly("network", "rm", NETWORK);
};

function imageSize() {
  const dir = mkdtempSync(join(tmpdir(), "rustgres-"));
  try {
    docker("save", "-o", join(dir, "image.tar"), IMAGE);
    execFileSync("tar", ["-xf", "image.tar"], { cwd: dir });
    const [{ Layers }] = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
    const sizes = Layers.map((layer) => {
      const bytes = readFileSync(join(dir, layer));
      const compressed = (bytes[0] === 0x1f && bytes[1] === 0x8b) || bytes.readUInt32LE(0) === 0xfd2fb528;
      return compressed ? bytes.length : gzipSync(bytes).length;
    });
    return sizes.reduce((a, b) => a + b, 0) / 1e6;
  } finally {
    rmSync(dir, { recursive: true });
  }
}

/** The container's memory in MB, as `docker stats` reports it. */
function memory() {
  const [, value, unit] = docker("stats", "--no-stream", "--format", "{{.MemUsage}}", APP).match(
    /^([\d.]+)\s*(\w+)/,
  );
  return (value * { B: 1, KiB: 2 ** 10, MiB: 2 ** 20, GiB: 2 ** 30 }[unit]) / 1e6;
}

/** The most memory the server process has ever held, in MB. */
function peakMemory() {
  const status = docker("run", "--rm", "--pid", `container:${APP}`, "postgres:19-alpine", "cat", "/proc/1/status");
  return (status.match(/VmHWM:\s+(\d+) kB/)[1] * 1024) / 1e6;
}

/** Everything the browser receives until the editor accepts input, in KB. */
async function pageLoad(url) {
  const { chromium } = createRequire(new URL("../web/package.json", import.meta.url))("@playwright/test");
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    const network = await page.context().newCDPSession(page);
    let bytes = 0;
    network.on("Network.loadingFinished", (event) => (bytes += event.encodedDataLength));
    await network.send("Network.enable");
    await page.goto(url);
    await page.getByLabel("Password").fill(PASSWORD);
    await page.keyboard.press("Enter");
    const editor = page.getByRole("textbox", { name: "SQL" });
    await editor.fill("select 1");
    await page.waitForLoadState("networkidle");
    return bytes / 1e3;
  } finally {
    await browser.close();
  }
}

// Shows the reason on the page of a CI run, which needs no login to read.
const report = (message) => process.env.GITHUB_ACTIONS && console.log(`::error title=Budgets::${message}`);

const results = {};
cleanUp();
try {
  if (!process.argv.includes("--no-build")) {
    execFileSync("docker", ["build", "-q", "-t", IMAGE, "."], { stdio: "inherit" });
  }
  results["Image size, compressed"] = imageSize();

  docker("network", "create", NETWORK);
  docker("run", "-d", "--name", DB, "--network", NETWORK, "-e", "POSTGRES_PASSWORD=test", "postgres:19-alpine");
  docker("create", "--name", APP, "--network", NETWORK, "-p", "127.0.0.1::8432",
    "-e", `RUSTGRES_PASSWORD=${PASSWORD}`, "-e", `DATABASE_URL=postgres://postgres:test@${DB}/postgres`, IMAGE);

  docker("start", APP);
  const started = new Date(docker("inspect", "-f", "{{.State.StartedAt}}", APP)).getTime();
  const url = `http://${docker("port", APP, "8432").split("\n")[0]}`;
  while (!(await fetch(`${url}/healthz`).then((r) => r.ok, () => false))) await sleep(10);
  // The server's own message, so that the time the docker commands take is left out.
  const ready = docker("logs", "-t", APP).match(/^(\S+) Rustgres is ready/m)[1];
  results.Startup = new Date(ready).getTime() - started;

  const json = (body) => ({ method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const login = await fetch(`${url}/api/login`, json({ password: PASSWORD }));
  const cookie = login.headers.get("set-cookie").split(";")[0];
  const call = async (path, options = {}) => {
    const response = await fetch(url + path, { ...options, headers: { ...options.headers, cookie } });
    const text = await response.text();
    if (!response.ok) throw new Error(`${path}: ${text}`);
    return text;
  };
  const events = (text) => text.trimEnd().split("\n").map((line) => JSON.parse(line));
  const run = async (script) => {
    const found = events(await call("/api/tabs/budget/run", json({ connectionId: "env", script })));
    const failed = found.find((e) => e.type === "failed");
    if (failed) throw new Error(failed.error.message);
    return found;
  };

  for (let attempt = 0; ; attempt++) {
    try {
      await run("select 1");
      break;
    } catch (e) {
      if (attempt === 60) throw e;
      await sleep(500);
    }
  }
  results["First page load, compressed"] = await pageLoad(url);
  await sleep(30_000);
  results["Idle memory"] = memory();

  const opened = await run(`select g, md5(g::text), repeat('x', 200) from generate_series(1, ${ROWS}) g`);
  const base = `/api/tabs/budget/results/${opened.find((e) => e.type === "columns").resultId}`;
  const begin = Date.now();
  for (let offset = 0; offset < ROWS; offset += PAGE) {
    const rows = events(await call(`${base}/rows?offset=${offset}`)).filter(Array.isArray);
    if (rows.length !== PAGE || rows[0][0] !== String(offset + 1)) throw new Error(`Wrong page at ${offset}`);
  }
  const perPage = (Date.now() - begin) / (ROWS / PAGE);
  const { count } = JSON.parse(await call(`${base}/count`));
  if (count !== ROWS) throw new Error(`Wrong count ${count}`);
  results["Memory while reading 1,000,000 rows"] = Math.max(memory(), peakMemory());
  console.log(`Average time per ${PAGE}-row page: ${perPage.toFixed(1)} ms`);

  await run("create table imported (id bigint, hash text, note varchar(200))");
  const columns = ["id", "hash", "note"];
  const wanted = { schema: "public", table: "imported", format: { type: "csv" }, seen: columns };
  wanted.columns = columns.map((name) => ({ from: name, to: name }));
  const { id } = JSON.parse(await call("/api/connections/env/imports", json(wanted)));
  const importing = Date.now();
  let number = 0;
  const send = (body) => call(`/api/imports/${id}/chunks/${number++}`, { method: "PUT", body });
  let part = `${columns.join(",")}\n`;
  for (let row = 1; row <= ROWS; row++) {
    part += `${row},${"0123456789abcdef".repeat(2)},"${"x".repeat(200)}"\n`;
    if (part.length > PART - 1000) {
      await send(part);
      part = "";
    }
  }
  await send(part);
  const { inserted } = JSON.parse(await call(`/api/imports/${id}/finish`, json({ parts: number })));
  if (inserted !== ROWS) throw new Error(`Imported ${inserted} rows`);
  // The highest value so far, so this step must stay the last one.
  results["Memory while importing 1,000,000 rows"] = Math.max(memory(), peakMemory());
  console.log(`Time to import ${ROWS} rows: ${((Date.now() - importing) / 1000).toFixed(1)} s`);
} catch (e) {
  report(String(e.message).replaceAll("\n", "%0A"));
  throw e;
} finally {
  cleanUp();
}

let failed = false;
for (const [name, [limit, unit]] of Object.entries(LIMITS)) {
  const value = results[name];
  const ok = value <= limit;
  failed ||= !ok;
  const line = `${name}: ${value.toFixed(1)} ${unit} (limit ${limit} ${unit})`;
  console.log(`${ok ? "ok  " : "OVER"} ${line}`);
  if (!ok) report(line);
}
process.exit(failed ? 1 : 0);
