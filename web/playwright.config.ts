import { defineConfig } from "@playwright/test";

// Start the servers first:
//   docker compose -f compose.test.yaml run --rm cargo build
//   docker compose -f compose.test.yaml up -d --force-recreate app
export default defineConfig({
  testDir: "e2e",
  workers: 4,
  fullyParallel: true,
  timeout: 20_000,
  expect: { timeout: 5_000 },
  reporter: [["line"]],
  use: { viewport: { width: 1280, height: 800 }, trace: "retain-on-failure", colorScheme: "dark" },
});
