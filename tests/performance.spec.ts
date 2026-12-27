import { test, expect } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Performance", exact: true }).click();
  await expect(page.locator(".perf-tile").first()).toBeVisible();
});

test("shows CPU detail by default", async ({ page }) => {
  await expect(page.locator(".perf-tile.active")).toContainText("CPU");
  await expect(page.locator(".perf-detail-header h2")).toHaveText("CPU");
  await expect(page.locator(".perf-detail-model")).toBeVisible();
});

test("switching tiles updates the detail pane", async ({ page }) => {
  await page.locator(".perf-tile", { hasText: "Memory" }).click();
  await expect(page.locator(".perf-tile.active")).toContainText("Memory");
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Memory");
  await expect(page.getByText("Swap used")).toBeVisible();

  await page.locator(".perf-tile", { hasText: "Network" }).click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Network");
  await expect(page.getByText("Interface")).toBeVisible();
});

test("the big chart renders an SVG line for the selected metric", async ({ page }) => {
  await expect(page.locator(".perf-chart").first().locator("path")).toHaveCount(2); // area fill + line
});

test("draws a history graph for each logical processor", async ({ page }) => {
  const graphs = page.locator(".perf-core-grid .perf-chart");
  await expect(graphs.first()).toBeVisible();
  await expect(graphs).toHaveCount(16); // the mock machine has 16
  await expect(page.locator(".perf-core-grid")).toContainText("CPU 0");
});

test("shows GPU utilization and memory detail", async ({ page }) => {
  const gpuTile = page.locator(".perf-tile", { hasText: "GPU 0" });
  await expect(gpuTile).toBeVisible();
  await gpuTile.click();
  await expect(page.locator(".perf-tile.active")).toContainText("GPU 0");
  await expect(page.locator(".perf-detail-header h2")).toHaveText("GPU 0");
  await expect(page.locator(".perf-detail-model")).toHaveText("NVIDIA GeForce RTX 3080");
  // Utilization chart and dedicated memory chart.
  await expect(page.locator(".perf-chart-stack .perf-chart")).toHaveCount(2);
  const stats = page.locator(".perf-stat-grid");
  await expect(stats).toContainText("Utilization");
  await expect(stats).toContainText("Dedicated GPU memory");
  await expect(stats).toContainText("Shared GPU memory");
});

test("translates the GPU detail pane to Simplified Chinese", async ({ page }) => {
  await page.evaluate(() => localStorage.setItem("otm-lang", "zh"));
  await page.reload();
  await page.getByRole("button", { name: "性能", exact: true }).click();
  await page.locator(".perf-tile", { hasText: "GPU 0" }).click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("GPU 0");
  await expect(page.locator(".perf-detail-header")).toContainText("NVIDIA GeForce RTX 3080");
  const stats = page.locator(".perf-stat-grid");
  await expect(stats).toContainText("利用率");
  await expect(stats).toContainText("专用 GPU 内存");
  await expect(stats).toContainText("共享 GPU 内存");
});
