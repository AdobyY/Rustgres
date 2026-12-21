import { expect, login, PASSWORD, server, test } from "./fixtures";

test("a wrong password is explained beside the field", async ({ page, backend }) => {
  void backend;
  await page.goto("/");
  await expect(page.getByLabel("Password")).toBeFocused();
  await page.keyboard.type("wrong");
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Password")).toHaveAccessibleDescription("That password is not right.");
  await page.getByLabel("Password").fill(PASSWORD);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Connect to Postgres" })).toBeVisible();
});

test("a pasted address fills the form, which tests and saves", async ({ page, backend }) => {
  await login(page);
  await expect(page.getByRole("button")).toHaveText(["Test", "Save and connect"]);
  await page.getByLabel("Address").fill(
    `postgres://${server.user}:${server.password}@${server.host}:${server.port}/${backend.database}?sslmode=disable`,
  );
  await expect(page.getByLabel("Host")).toHaveValue(server.host);
  await expect(page.getByLabel("Database")).toHaveValue(backend.database);
  await expect(page.getByLabel("Password")).toHaveValue(server.password);
  await expect(page.getByLabel("SSL mode")).toHaveValue("disable");
  await page.getByRole("button", { name: "Test" }).click();
  await expect(page.getByRole("status")).toContainText("Connected to Postgres 19");
  await page.getByRole("button", { name: "Save and connect" }).click();
  await expect(page.getByRole("combobox", { name: "Connection" })).toContainText(backend.database);
});

test("problems are shown and nothing is saved", async ({ page, backend }) => {
  await login(page);
  await page.getByRole("button", { name: "Save and connect" }).click();
  await expect(page.getByLabel("Database")).toHaveAccessibleDescription("Enter the database.");
  await expect(page.getByLabel("Database")).toBeFocused();
  await page.getByLabel("Database").fill("x");
  await page.getByLabel("User").fill("postgres");
  await page.getByLabel("Host").fill(server.host);
  await page.getByLabel("Port").fill(String(server.port));
  await page.getByLabel("Password").fill("wrong");
  await page.getByRole("button", { name: "Save and connect" }).click();
  await expect(page.getByRole("alert")).toContainText("password authentication failed");
  expect(await (await backend.api.get("/api/connections")).json()).toEqual([]);
});

test("localhost refusal explains containers and offers the fix", async ({ page, backend }) => {
  void backend;
  await login(page);
  await page.getByLabel("Host").fill("localhost");
  await page.getByLabel("Port").fill("1");
  await page.getByLabel("Database").fill("x");
  await page.getByLabel("User").fill("x");
  await page.getByRole("button", { name: "Test" }).click();
  await expect(page.getByRole("alert")).toContainText("means the Rustgres container itself");
  await page.getByRole("button", { name: "Use host.docker.internal" }).click();
  await expect(page.getByLabel("Host")).toHaveValue("host.docker.internal");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("the form works by keyboard alone", async ({ page, backend }) => {
  await login(page);
  await expect(page.getByLabel("Address")).toBeFocused();
  const type = async (label: string, text: string) => {
    for (let i = 0; i < 20; i++) {
      if (await page.getByLabel(label, { exact: true }).evaluate((e) => e === document.activeElement)) break;
      await page.keyboard.press("Tab");
    }
    await page.keyboard.press("Control+a");
    await page.keyboard.type(text);
  };
  await type("Host", server.host);
  await type("Port", String(server.port));
  await type("Database", backend.database);
  await type("User", server.user);
  await type("Password", server.password);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("combobox", { name: "Connection" })).toBeVisible();
});

test("the theme follows the system until one is chosen", async ({ workspace: page }) => {
  const theme = () => page.evaluate(() => document.documentElement.dataset.theme);
  expect(await theme()).toBe("dark");
  await page.emulateMedia({ colorScheme: "light" });
  await expect.poll(theme).toBe("light");
  await page.getByRole("button", { name: "Theme: system" }).click();
  await page.getByRole("button", { name: "Theme: dark" }).click();
  await expect(page.getByRole("button", { name: "Theme: light" })).toBeVisible();
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await theme()).toBe("light");
  await page.reload();
  await expect(page.getByRole("button", { name: "Theme: light" })).toBeVisible();
  expect(await theme()).toBe("light");
});

test("read-only and colour choices are saved and can be edited", async ({ page, backend }) => {
  await backend.connect({ readOnly: true, color: "red" });
  await login(page);
  await page.getByRole("button", { name: "Edit connection" }).click();
  await expect(page.getByLabel("Read-only")).toBeChecked();
  await expect(page.getByText("not a security boundary")).toBeVisible();
  await expect(page.getByRole("radio", { name: "Red" })).toBeChecked();
  await page.getByLabel("Name").fill("production");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("combobox", { name: "Connection" })).toContainText("production");
});
