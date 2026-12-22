import { defineConfig } from "@playwright/test";

// Start the servers first:
//   docker compose -f compose.test.yaml run --rm cargo build
//   docker compose -f compose.test.yaml up -d --force-recreate app
// CI machines are slower and shared, so they get more time. There, failures also
// appear on the page of the run, which needs no login to read.
const ci = !!process.env.CI;

export default defineConfig({
  testDir: "e2e",
  workers: 4,
  fullyParallel: true,
  timeout: ci ? 60_000 : 20_000,
  expect: { timeout: ci ? 15_000 : 5_000 },
  reporter: ci ? [["line"], ["github"]] : [["line"]],
  use: { viewport: { width: 1280, height: 800 }, trace: "retain-on-failure", colorScheme: "dark" },
});
