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
  const stats = page.locator(".perf-stat-grid");
  await expect(stats).toContainText("Threads");
  await expect(stats).toContainText("1842");
  await expect(stats).toContainText("Handles");
  await expect(stats).toContainText("64210");
  const facts = page.locator(".perf-facts");
  await expect(facts).toContainText("Base speed");
  await expect(facts).toContainText("3.20 GHz");
  await expect(facts).toContainText("Sockets");
  await expect(facts).toContainText("Virtualization");
  await expect(facts).toContainText("Enabled");
  await expect(facts).toContainText("Hypervisor");
  await expect(facts).toContainText("No");
  await expect(facts).toContainText("L1 cache");
  await expect(facts).toContainText("512 KB");
  await expect(facts).toContainText("L2 cache");
  await expect(facts).toContainText("4.0 MB");
  await expect(facts).toContainText("L3 cache");
  await expect(facts).toContainText("16.0 MB");
});

test("switching tiles updates the detail pane", async ({ page }) => {
  await page.locator(".perf-tile", { hasText: "Memory" }).click();
  await expect(page.locator(".perf-tile.active")).toContainText("Memory");
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Memory");
  await expect(page.getByText("Swap used")).toBeVisible();
  const stats = page.locator(".perf-stat-grid");
  await expect(stats).toContainText("In use");
  await expect(stats).toContainText("Available");
  await expect(stats).toContainText("Committed");
  await expect(stats).toContainText("Cached");
  await expect(stats).toContainText("Paged pool");
  await expect(stats).toContainText("Non-paged pool");
  const facts = page.locator(".perf-facts");
  await expect(facts).toContainText("Speed");
  await expect(facts).toContainText("4000 MT/s");
  await expect(facts).toContainText("Slots used");
  await expect(facts).toContainText("2 / 4");
  await expect(facts).toContainText("Form factor");
  await expect(facts).toContainText("DIMM");
  await expect(facts).toContainText("Hardware reserved memory");
  await expect(facts).toContainText("189.0 MB");

  await page.locator(".perf-tile", { hasText: "Wi-Fi" }).click();
  await expect(page.locator(".perf-tile.active")).toContainText("Wi-Fi");
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Wi-Fi");
  const netFacts = page.locator(".perf-facts");
  await expect(netFacts).toContainText("Adapter name");
  await expect(netFacts).toContainText("WLAN");
  await expect(netFacts).toContainText("SSID");
  await expect(netFacts).toContainText("sumuxi");
  await expect(netFacts).toContainText("Connection type");
  await expect(netFacts).toContainText("802.11ax");
  await expect(netFacts).toContainText("IPv4 address");
  await expect(netFacts).toContainText("192.168.1.16");
  await expect(netFacts).toContainText("IPv6 address");
  await expect(netFacts).toContainText("fe80::86fe:fd02:f99e:5328");
  await expect(netFacts).toContainText("Signal strength");
  await expect(netFacts).toContainText("91%");
});

test("shows disk detail with Task Manager fields and compact charts", async ({ page }) => {
  const diskTile = page.locator(".perf-tile", { hasText: "Disk 0 (/)" });
  await expect(diskTile).toBeVisible();
  await diskTile.click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Disk 0 (/)");
  await expect(page.locator(".perf-detail-model")).toHaveText("Samsung SSD 980 PRO 500GB");
  await expect(page.locator(".disk-chart-stack .perf-chart")).toHaveCount(2);
  const metrics = page.locator(".disk-metrics");
  await expect(metrics).toContainText("Active time");
  await expect(metrics).toContainText("Average response time");
  await expect(metrics).toContainText("Read speed");
  await expect(metrics).toContainText("Write speed");
  const facts = page.locator(".disk-specs");
  await expect(facts).toContainText("Capacity");
  await expect(facts).toContainText("Formatted");
  await expect(facts).toContainText("System disk");
  await expect(facts).toContainText("Page file");
  await expect(facts).toContainText("Type");
  await expect(facts).toContainText("SSD (NVMe)");
  const overflow = await page
    .locator(".perf-detail")
    .evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(overflow).toBeLessThanOrEqual(1);
});

test("shows Wi-Fi throughput chart and adapter details", async ({ page }) => {
  await page.locator(".perf-tile", { hasText: "Wi-Fi" }).click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Wi-Fi");
  await expect(page.locator(".perf-detail-model")).toHaveText("Intel(R) Wi-Fi 6 AX201 160MHz");
  // Receive area + line and dashed send line.
  await expect(page.locator(".perf-detail .perf-chart path")).toHaveCount(3);
  const metrics = page.locator(".net-metrics");
  await expect(metrics).toContainText("Send");
  await expect(metrics).toContainText("Receive");
  await expect(metrics).toContainText(/Kbps|Mbps/);
  const facts = page.locator(".net-specs");
  await expect(facts).toContainText("Adapter name");
  await expect(facts).toContainText("WLAN");
  await expect(facts).toContainText("SSID");
  await expect(facts).toContainText("sumuxi");
  await expect(facts).toContainText("Connection type");
  await expect(facts).toContainText("802.11ax");
  await expect(facts).toContainText("IPv4 address");
  await expect(facts).toContainText("192.168.1.16");
  await expect(facts).toContainText("Signal strength");
  await expect(facts.locator(".signal-bars")).toBeVisible();
  const overflow = await page
    .locator(".perf-detail")
    .evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(overflow).toBeLessThanOrEqual(1);
});

test("translates the disk and Wi-Fi detail panes to Simplified Chinese", async ({ page }) => {
  await page.evaluate(() => localStorage.setItem("otm-lang", "zh"));
  await page.reload();
  await page.getByRole("button", { name: "性能", exact: true }).click();
  await page.locator(".perf-tile", { hasText: "磁盘 0 (/)" }).click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("磁盘 0 (/)");
  const diskMetrics = page.locator(".disk-metrics");
  await expect(diskMetrics).toContainText("活动时间");
  await expect(diskMetrics).toContainText("平均响应时间");
  await expect(diskMetrics).toContainText("读取速度");
  await expect(diskMetrics).toContainText("写入速度");
  const diskFacts = page.locator(".disk-specs");
  await expect(diskFacts).toContainText("容量");
  await expect(diskFacts).toContainText("已格式化");
  await expect(diskFacts).toContainText("系统磁盘");
  await expect(diskFacts).toContainText("页面文件");
  await expect(diskFacts).toContainText("类型");
  await expect(diskFacts).toContainText("SSD (NVMe)");
  await page.locator(".perf-tile", { hasText: "Wi-Fi" }).click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("Wi-Fi");
  const netFacts = page.locator(".net-specs");
  await expect(netFacts).toContainText("适配器名称");
  await expect(netFacts).toContainText("WLAN");
  await expect(netFacts).toContainText("SSID");
  await expect(netFacts).toContainText("sumuxi");
  await expect(netFacts).toContainText("连接类型");
  await expect(netFacts).toContainText("802.11ax");
  await expect(netFacts).toContainText("IPv4 地址");
  await expect(netFacts).toContainText("192.168.1.16");
  await expect(netFacts).toContainText("IPv6 地址");
  await expect(netFacts).toContainText("信号强度");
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

test("CPU details stay compact like Task Manager", async ({ page }) => {
  const chart = await page.locator(".perf-core-chart").first().boundingBox();
  expect(chart).not.toBeNull();
  expect(chart!.height).toBeLessThanOrEqual(70);
  const overflow = await page
    .locator(".perf-detail")
    .evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(overflow).toBeLessThanOrEqual(1);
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
  await expect(stats).toContainText("GPU memory");
  await expect(stats).toContainText("Shared GPU memory");
  await expect(stats).toContainText("Temperature");
  await expect(stats).toContainText("°C");
  const facts = page.locator(".perf-facts");
  await expect(facts).toContainText("Driver version");
  await expect(facts).toContainText("32.0.16.2147");
  await expect(facts).toContainText("Driver date");
  await expect(facts).toContainText("2026-11-28");
  await expect(facts).toContainText("DirectX version");
  await expect(facts).toContainText("12 (FL 12.2)");
  await expect(facts).toContainText("Physical location");
  await expect(facts).toContainText("PCI bus 1, device 0, function 0");
  await expect(facts).toContainText("Hardware reserved memory");
  await expect(facts).toContainText("189.0 MB");
});

test("translates the GPU detail pane to Simplified Chinese", async ({ page }) => {
  await page.evaluate(() => localStorage.setItem("otm-lang", "zh"));
  await page.reload();
  await page.getByRole("button", { name: "性能", exact: true }).click();
  // CPU details in Chinese, including the expanded facts list.
  const cpuFacts = page.locator(".perf-facts");
  await expect(cpuFacts).toContainText("基准速度");
  await expect(cpuFacts).toContainText("3.20 GHz");
  await expect(cpuFacts).toContainText("插槽");
  await expect(cpuFacts).toContainText("虚拟化");
  await expect(cpuFacts).toContainText("已启用");
  await expect(cpuFacts).toContainText("虚拟机监控程序");
  await expect(cpuFacts).toContainText("否");
  await expect(cpuFacts).toContainText("L1 缓存");
  await expect(cpuFacts).toContainText("512 KB");
  await expect(cpuFacts).toContainText("L2 缓存");
  await expect(cpuFacts).toContainText("L3 缓存");
  await expect(page.locator(".perf-stat-grid")).toContainText("线程");
  await expect(page.locator(".perf-stat-grid")).toContainText("句柄");
  // Memory details in Chinese.
  await page.locator(".perf-tile", { hasText: "内存" }).click();
  const memStats = page.locator(".perf-stat-grid");
  await expect(memStats).toContainText("已提交");
  await expect(memStats).toContainText("已缓存");
  await expect(memStats).toContainText("分页池");
  await expect(memStats).toContainText("非分页池");
  const memFacts = page.locator(".perf-facts");
  await expect(memFacts).toContainText("速度");
  await expect(memFacts).toContainText("4000 MT/s");
  await expect(memFacts).toContainText("已使用的插槽");
  await expect(memFacts).toContainText("2 / 4");
  await expect(memFacts).toContainText("外形规格");
  await expect(memFacts).toContainText("DIMM");
  await expect(memFacts).toContainText("为硬件保留的内存");
  await expect(memFacts).toContainText("189.0 MB");
  await page.locator(".perf-tile", { hasText: "GPU 0" }).click();
  await expect(page.locator(".perf-detail-header h2")).toHaveText("GPU 0");
  await expect(page.locator(".perf-detail-header")).toContainText("NVIDIA GeForce RTX 3080");
  const stats = page.locator(".perf-stat-grid");
  await expect(stats).toContainText("利用率");
  await expect(stats).toContainText("专用 GPU 内存");
  await expect(stats).toContainText("GPU 内存");
  await expect(stats).toContainText("共享 GPU 内存");
  await expect(stats).toContainText("温度");
  await expect(stats).toContainText("°C");
  const facts = page.locator(".perf-facts");
  await expect(facts).toContainText("驱动程序版本");
  await expect(facts).toContainText("32.0.16.2147");
  await expect(facts).toContainText("驱动程序日期");
  await expect(facts).toContainText("2026-11-28");
  await expect(facts).toContainText("DirectX 版本");
  await expect(facts).toContainText("12 (FL 12.2)");
  await expect(facts).toContainText("物理位置");
  await expect(facts).toContainText("PCI bus 1, device 0, function 0");
  await expect(facts).toContainText("为硬件保留的内存");
  await expect(facts).toContainText("189.0 MB");
});
