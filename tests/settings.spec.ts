import { test, expect } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
});

test("applies appearance settings immediately and remembers them", async ({ page }) => {
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-accent", "blue");
  await expect(html).toHaveAttribute("data-density", "standard");
  expect(await html.evaluate((el) => el.hasAttribute("data-theme"))).toBe(false);

  await page.getByRole("radio", { name: "Dark", exact: true }).click();
  await expect(html).toHaveAttribute("data-theme", "dark");
  const darkBlue = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--accent").trim()
  );
  expect(darkBlue).toBe("#4cc2ff");

  await page.getByRole("radio", { name: "Green", exact: true }).click();
  await expect(html).toHaveAttribute("data-accent", "green");
  const darkGreen = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--accent").trim()
  );
  expect(darkGreen).toBe("#4ade80");

  await page.getByRole("radio", { name: "Light", exact: true }).click();
  await expect(html).toHaveAttribute("data-theme", "light");
  const lightGreen = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--accent").trim()
  );
  expect(lightGreen).toBe("#16a34a");

  await page.getByRole("radio", { name: "Compact", exact: true }).click();
  await expect(html).toHaveAttribute("data-density", "compact");
  const navPadding = await page
    .locator(".nav-item")
    .first()
    .evaluate((el) => getComputedStyle(el).paddingTop);
  expect(navPadding).toBe("6px");

  await page.reload();
  await expect(html).toHaveAttribute("data-theme", "light");
  await expect(html).toHaveAttribute("data-accent", "green");
  await expect(html).toHaveAttribute("data-density", "compact");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("radio", { name: "Light", exact: true })).toBeChecked();
  await expect(page.getByRole("radio", { name: "Green", exact: true })).toBeChecked();
  await expect(page.getByRole("radio", { name: "Compact", exact: true })).toBeChecked();

  await page.getByRole("radio", { name: "Follow system", exact: true }).click();
  expect(await html.evaluate((el) => el.hasAttribute("data-theme"))).toBe(false);
});

test("default page and refresh interval take effect after reload", async ({ page }) => {
  await page.getByRole("radio", { name: "Performance", exact: true }).click();
  await page.getByRole("radio", { name: "5 seconds", exact: true }).click();

  await page.reload();
  await expect(page.locator(".nav-item.active")).toHaveText(/Performance/);
  await expect(page.locator(".panel-header h1")).toHaveText("Performance");
  await expect(page.locator(".perf-tile").first()).toBeVisible();
  await page.locator(".perf-tile", { hasText: "Memory" }).click();
  await expect(page.locator(".perf-chart-axis-bottom")).toContainText("300 seconds");

  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page.getByRole("radio", { name: "Performance", exact: true })).toBeChecked();
  await expect(page.getByRole("radio", { name: "5 seconds", exact: true })).toBeChecked();
  await page.getByRole("radio", { name: "Details", exact: true }).click();

  await page.reload();
  await expect(page.locator(".nav-item.active")).toHaveText(/Details/);
  await expect(page.locator(".panel-header h1")).toHaveText("Details");
});

test("translates the new settings into Simplified Chinese", async ({ page }) => {
  await page.getByRole("radio", { name: "简体中文" }).click();
  await expect(page.getByText("主题", { exact: true })).toBeVisible();
  await expect(page.getByText("强调色", { exact: true })).toBeVisible();
  await expect(page.getByText("界面密度", { exact: true })).toBeVisible();
  await expect(page.getByText("默认启动页", { exact: true })).toBeVisible();
  await expect(page.getByText("刷新间隔", { exact: true })).toBeVisible();

  await page.getByRole("radio", { name: "深色", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.getByRole("radio", { name: "橙色", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("data-accent", "orange");
  await page.getByRole("radio", { name: "紧凑", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("data-density", "compact");
});