import { useState } from "react";
import type { SystemStats } from "./types";
import { formatGB, formatHz, formatRate, formatSize, formatUptime } from "./format";
import { t, useT } from "./i18n";

export const HISTORY_LEN = 60;
/** How often a snapshot is taken, and so how far apart two points on a graph are. */
export const POLL_MS = 1500;

export interface GpuHistory {
  /** Busiest engine utilization, 0-100. */
  usage: number[];
  /** Dedicated video memory in use, in bytes. */
  memory: number[];
}

export interface PerfHistory {
  cpu: number[];
  memory: number[];
  disk: number[];
  network: number[];
  /** One series per logical processor. */
  cores: number[][];
  /** Utilization and dedicated memory series per GPU, in adapter order. */
  gpus: GpuHistory[];
}

type BaseMetric = "cpu" | "memory" | "disk" | "network";
type MetricKey = BaseMetric | `gpu:${number}`;

const GPU_COLOR = "#14b8a6";

function pathFor(data: number[], width: number, height: number, max: number): string {
  if (data.length === 0) return "";
  const padded = data.length < HISTORY_LEN ? Array(HISTORY_LEN - data.length).fill(data[0] ?? 0).concat(data) : data;
  const step = width / (HISTORY_LEN - 1);
  const safeMax = max <= 0 ? 1 : max;
  return padded
    .map((v, i) => {
      const x = i * step;
      const y = height - (Math.min(v, safeMax) / safeMax) * height;
      return `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

function Sparkline({ data, max, color }: { data: number[]; max: number; color: string }) {
  const width = 90;
  const height = 36;
  const line = pathFor(data, width, height, max);
  const area = line ? `${line} L${width},${height} L0,${height} Z` : "";
  return (
    <svg width={width} height={height} className="sparkline">
      {area && <path d={area} fill={color} fillOpacity={0.18} stroke="none" />}
      {line && <path d={line} fill="none" stroke={color} strokeWidth={1.4} />}
    </svg>
  );
}

function BigChart({
  data,
  max,
  color,
  topLabel,
  maxLabel,
}: {
  data: number[];
  max: number;
  color: string;
  topLabel: string;
  maxLabel: string;
}) {
  const width = 900;
  const height = 260;
  const line = pathFor(data, width, height, max);
  const area = line ? `${line} L${width},${height} L0,${height} Z` : "";
  const gridLines = [0.25, 0.5, 0.75];

  return (
    <div className="perf-chart-wrap">
      <div className="perf-chart-axis-top">
        <span>{topLabel}</span>
        <span>{maxLabel}</span>
      </div>
      <svg viewBox={`0 0 ${width} ${height}`} className="perf-chart" preserveAspectRatio="none">
        {gridLines.map((g) => (
          <line
            key={g}
            x1={0}
            x2={width}
            y1={height * g}
            y2={height * g}
            className="perf-grid-line"
          />
        ))}
        {area && <path d={area} fill={color} fillOpacity={0.15} stroke="none" />}
        {line && <path d={line} fill="none" stroke={color} strokeWidth={2} />}
      </svg>
      <div className="perf-chart-axis-bottom">
        <span>{t("{seconds} seconds", { seconds: (HISTORY_LEN * POLL_MS) / 1000 })}</span>
        <span>0</span>
      </div>
    </div>
  );
}

function CoreChart({
  index,
  usage,
  data,
  color,
}: {
  index: number;
  usage: number;
  data: number[];
  color: string;
}) {
  const width = 180;
  const height = 100;
  const line = pathFor(data, width, height, 100);
  const area = line ? `${line} L${width},${height} L0,${height} Z` : "";
  const gridRows = [0.25, 0.5, 0.75];
  const gridCols = [0.2, 0.4, 0.6, 0.8];

  return (
    <div className="perf-core-chart" title={`CPU ${index} · ${usage.toFixed(0)}%`}>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="perf-chart"
        preserveAspectRatio="none"
        role="img"
        aria-label={`CPU ${index} · ${usage.toFixed(0)}%`}
      >
        {gridRows.map((g) => (
          <line key={`y${g}`} x1={0} x2={width} y1={height * g} y2={height * g} className="perf-grid-line" />
        ))}
        {gridCols.map((g) => (
          <line key={`x${g}`} y1={0} y2={height} x1={width * g} x2={width * g} className="perf-grid-line" />
        ))}
        {area && <path d={area} fill={color} fillOpacity={0.18} stroke="none" />}
        {line && <path d={line} fill="none" stroke={color} strokeWidth={1.5} />}
      </svg>
      <span className="perf-core-label">CPU {index}</span>
    </div>
  );
}

function StatBlock({ label, value }: { label: string; value: string }) {
  return (
    <div className="perf-stat">
      <span className="perf-stat-label">{label}</span>
      <span className="perf-stat-value">{value}</span>
    </div>
  );
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="perf-fact">
      <span className="perf-fact-label">{label}</span>
      <span className="perf-fact-value">{value}</span>
    </div>
  );
}

function formatCache(bytes: number): string {
  return bytes > 0 ? formatSize(bytes) : "—";
}

export default function PerformancePane({
  stats,
  history,
}: {
  stats: SystemStats | null;
  history: PerfHistory;
}) {
  const t = useT();
  const [selected, setSelected] = useState<MetricKey>("cpu");

  const memPercent = stats ? (stats.used_memory / stats.total_memory) * 100 : 0;
  const primaryDisk = stats?.disks[0];
  const primaryNet = stats?.network_interfaces[0];
  const maxNetwork = Math.max(1024 * 1024, ...history.network);
  const maxDisk = Math.max(1024 * 1024, ...history.disk);

  const tiles: Array<{
    key: MetricKey;
    title: string;
    subtitle: string;
    data: number[];
    max: number;
    color: string;
  }> = [
    {
      key: "cpu",
      title: "CPU",
      subtitle: stats ? `${stats.cpu_usage.toFixed(0)}%  ${formatHz(stats.cpu_info.frequency_mhz)}` : "…",
      data: history.cpu,
      max: 100,
      color: "#0ea5e9",
    },
    {
      key: "memory",
      title: t("Memory"),
      subtitle: stats
        ? `${formatGB(stats.used_memory)}/${formatGB(stats.total_memory)} (${memPercent.toFixed(0)}%)`
        : "…",
      data: history.memory,
      max: 100,
      color: "#8b5cf6",
    },
    {
      key: "disk",
      title: primaryDisk ? primaryDisk.name || t("Disk") : t("Disk"),
      subtitle: stats
        ? `${primaryDisk ? t(primaryDisk.kind) : ""}  ${stats.disk_active_percent.toFixed(0)}%`
        : "…",
      data: history.disk,
      max: maxDisk,
      color: "#22c55e",
    },
    {
      key: "network",
      title: t("Network"),
      subtitle: stats
        ? `${primaryNet?.name ?? ""} ${formatRate(stats.network_rx_bytes_per_sec + stats.network_tx_bytes_per_sec)}`
        : "…",
      data: history.network,
      max: maxNetwork,
      color: "#f59e0b",
    },
  ];

  (stats?.gpus ?? []).forEach((gpu, i) => {
    tiles.push({
      key: `gpu:${i}`,
      title: `GPU ${i}`,
      subtitle: `${gpu.utilization.toFixed(0)}%  ${formatGB(gpu.memory_used)}/${formatGB(gpu.memory_total)}`,
      data: history.gpus[i]?.usage ?? [],
      max: 100,
      color: GPU_COLOR,
    });
  });

  const activeTile = tiles.find((tile) => tile.key === selected) ?? tiles[0];
  const activeKey = activeTile.key;
  const gpuIndex = activeKey.startsWith("gpu:") ? Number(activeKey.slice("gpu:".length)) : null;
  const selectedGpu = gpuIndex !== null ? stats?.gpus[gpuIndex] : undefined;
  const selectedGpuHistory = gpuIndex !== null ? history.gpus[gpuIndex] : undefined;
  const memDetails = stats?.memory_details;

  return (
    <div className="perf-pane">
      <div className="panel-header">
        <h1>{t("Performance")}</h1>
      </div>

      <div className="perf-layout">
        <div className="perf-tile-list">
          {tiles.map((tile) => (
            <button
              key={tile.key}
              className={`perf-tile ${activeKey === tile.key ? "active" : ""}`}
              onClick={() => setSelected(tile.key)}
            >
              <Sparkline data={tile.data} max={tile.max} color={tile.color} />
              <div className="perf-tile-text">
                <span className="perf-tile-title">{tile.title}</span>
                <span className="perf-tile-subtitle">{tile.subtitle}</span>
              </div>
            </button>
          ))}
        </div>

        <div className="perf-detail">
          <div className="perf-detail-header">
            <h2>{activeTile.title}</h2>
            {activeKey === "cpu" && stats && <span className="perf-detail-model">{stats.cpu_info.brand}</span>}
            {selectedGpu && <span className="perf-detail-model">{selectedGpu.name}</span>}
          </div>

          {activeKey === "cpu" && (
            <>
              {/* Compact per-core graphs first, like Windows Task Manager; summary below. */}
              <div className="perf-core-grid">
                {(stats?.cpu_cores ?? []).map((usage, i) => (
                  <CoreChart key={i} index={i} usage={usage} data={history.cores[i] ?? []} color="#0ea5e9" />
                ))}
              </div>
              <div className="cpu-summary">
                <div className="perf-stat-grid cpu-metrics">
                  <StatBlock label={t("Utilization")} value={stats ? `${stats.cpu_usage.toFixed(0)}%` : "…"} />
                  <StatBlock label={t("Speed")} value={stats ? formatHz(stats.cpu_info.frequency_mhz) : "…"} />
                  <StatBlock label={t("Processes")} value={stats ? String(stats.process_count) : "…"} />
                  <StatBlock label={t("Threads")} value={stats ? String(stats.cpu_info.threads) : "…"} />
                  <StatBlock label={t("Handles")} value={stats ? String(stats.cpu_info.handles) : "…"} />
                  <StatBlock label={t("Up time")} value={stats ? formatUptime(stats.uptime_secs) : "…"} />
                </div>
                {stats && (
                  <div className="perf-facts cpu-specs">
                    <Fact
                      label={t("Base speed")}
                      value={
                        stats.cpu_info.base_frequency_mhz > 0 ? formatHz(stats.cpu_info.base_frequency_mhz) : "—"
                      }
                    />
                    <Fact
                      label={t("Sockets")}
                      value={stats.cpu_info.sockets > 0 ? String(stats.cpu_info.sockets) : "—"}
                    />
                    <Fact label={t("Cores")} value={String(stats.cpu_info.physical_cores)} />
                    <Fact label={t("Logical processors")} value={String(stats.cpu_info.logical_cores)} />
                    <Fact
                      label={t("Virtualization")}
                      value={t(stats.cpu_info.virtualization ? "Enabled" : "Disabled")}
                    />
                    <Fact label={t("Hypervisor")} value={t(stats.cpu_info.hypervisor ? "Yes" : "No")} />
                    <Fact label={t("L1 cache")} value={formatCache(stats.cpu_info.l1_cache_bytes)} />
                    <Fact label={t("L2 cache")} value={formatCache(stats.cpu_info.l2_cache_bytes)} />
                    <Fact label={t("L3 cache")} value={formatCache(stats.cpu_info.l3_cache_bytes)} />
                  </div>
                )}
              </div>
            </>
          )}

          {activeKey === "memory" && (
            <>
              <BigChart data={history.memory} max={100} color="#8b5cf6" topLabel={t("% Utilization")} maxLabel="100%" />
              <div className="perf-stat-grid perf-memory-stats">
                <StatBlock label={t("In use")} value={stats ? formatGB(stats.used_memory) : "…"} />
                <StatBlock
                  label={t("Available")}
                  value={stats ? formatGB(stats.total_memory - stats.used_memory) : "…"}
                />
                <StatBlock
                  label={t("Committed")}
                  value={
                    memDetails && memDetails.committed > 0 && memDetails.commit_limit > 0
                      ? `${formatGB(memDetails.committed)}/${formatGB(memDetails.commit_limit)}`
                      : "…"
                  }
                />
                <StatBlock
                  label={t("Cached")}
                  value={memDetails && memDetails.cached > 0 ? formatGB(memDetails.cached) : "—"}
                />
                <StatBlock
                  label={t("Paged pool")}
                  value={memDetails && memDetails.paged_pool > 0 ? formatGB(memDetails.paged_pool) : "—"}
                />
                <StatBlock
                  label={t("Non-paged pool")}
                  value={memDetails && memDetails.nonpaged_pool > 0 ? formatGB(memDetails.nonpaged_pool) : "—"}
                />
                <StatBlock label={t("Total")} value={stats ? formatGB(stats.total_memory) : "…"} />
                <StatBlock label={t("Swap used")} value={stats ? formatGB(stats.used_swap) : "…"} />
                <StatBlock label={t("Swap total")} value={stats ? formatGB(stats.total_swap) : "…"} />
                <StatBlock label={t("Utilization")} value={stats ? `${memPercent.toFixed(0)}%` : "…"} />
              </div>
              {memDetails && (
                <div className="perf-facts">
                  <Fact
                    label={t("Speed")}
                    value={memDetails.speed_mts > 0 ? `${memDetails.speed_mts} MT/s` : "—"}
                  />
                  <Fact
                    label={t("Slots used")}
                    value={
                      memDetails.slots_total > 0
                        ? `${memDetails.slots_used} / ${memDetails.slots_total}`
                        : "—"
                    }
                  />
                  <Fact label={t("Form factor")} value={memDetails.form_factor || "—"} />
                  <Fact
                    label={t("Hardware reserved memory")}
                    value={memDetails.installed > 0 ? formatSize(memDetails.reserved) : "—"}
                  />
                </div>
              )}
            </>
          )}

          {activeKey === "disk" && (
            <>
              <BigChart
                data={history.disk}
                max={maxDisk}
                color="#22c55e"
                topLabel={t("Activity")}
                maxLabel={formatRate(maxDisk)}
              />
              <div className="perf-stat-grid">
                <StatBlock
                  label={t("Active time")}
                  value={stats ? `${stats.disk_active_percent.toFixed(0)}%` : "…"}
                />
                <StatBlock label={t("Throughput")} value={stats ? formatRate(stats.disk_bytes_per_sec) : "…"} />
                <StatBlock label={t("Read")} value={stats ? formatRate(stats.disk_read_bytes_per_sec) : "…"} />
                <StatBlock label={t("Write")} value={stats ? formatRate(stats.disk_write_bytes_per_sec) : "…"} />
                <StatBlock label={t("Type")} value={primaryDisk ? t(primaryDisk.kind) : "…"} />
                <StatBlock label={t("Mount point")} value={primaryDisk?.mount_point ?? "…"} />
                <StatBlock label={t("Capacity")} value={primaryDisk ? formatGB(primaryDisk.total_bytes) : "…"} />
                <StatBlock
                  label={t("Available")}
                  value={primaryDisk ? formatGB(primaryDisk.available_bytes) : "…"}
                />
              </div>
            </>
          )}

          {activeKey === "network" && (
            <>
              <BigChart
                data={history.network}
                max={maxNetwork}
                color="#f59e0b"
                topLabel={t("Throughput")}
                maxLabel={formatRate(maxNetwork)}
              />
              <div className="perf-stat-grid">
                <StatBlock
                  label={t("Send")}
                  value={stats ? formatRate(stats.network_tx_bytes_per_sec) : "…"}
                />
                <StatBlock
                  label={t("Receive")}
                  value={stats ? formatRate(stats.network_rx_bytes_per_sec) : "…"}
                />
                <StatBlock label={t("Interface")} value={primaryNet?.name ?? "…"} />
              </div>
            </>
          )}

          {selectedGpu && gpuIndex !== null && (
            <>
              <div className="perf-chart-stack">
                <BigChart
                  data={selectedGpuHistory?.usage ?? []}
                  max={100}
                  color={GPU_COLOR}
                  topLabel={`${t("Utilization")} ${selectedGpu.utilization.toFixed(0)}%`}
                  maxLabel="100%"
                />
                <BigChart
                  data={selectedGpuHistory?.memory ?? []}
                  max={selectedGpu.memory_total}
                  color={GPU_COLOR}
                  topLabel={t("Dedicated GPU memory")}
                  maxLabel={formatGB(selectedGpu.memory_total)}
                />
              </div>
              <div className="perf-stat-grid perf-gpu-stats">
                <StatBlock label={t("Utilization")} value={`${selectedGpu.utilization.toFixed(0)}%`} />
                <StatBlock
                  label={t("Dedicated GPU memory")}
                  value={`${formatGB(selectedGpu.memory_used)}/${formatGB(selectedGpu.memory_total)}`}
                />
                <StatBlock
                  label={t("GPU memory")}
                  value={`${formatGB(selectedGpu.memory_used + selectedGpu.shared_memory_used)}/${formatGB(
                    selectedGpu.memory_total + selectedGpu.shared_memory_total
                  )}`}
                />
                <StatBlock
                  label={t("Shared GPU memory")}
                  value={`${formatGB(selectedGpu.shared_memory_used)}/${formatGB(selectedGpu.shared_memory_total)}`}
                />
                <StatBlock
                  label={t("Temperature")}
                  value={selectedGpu.temperature_c != null ? `${Math.round(selectedGpu.temperature_c)} °C` : "—"}
                />
              </div>
              <div className="perf-facts">
                <Fact label={t("Driver version")} value={selectedGpu.driver_version || "—"} />
                <Fact label={t("Driver date")} value={selectedGpu.driver_date || "—"} />
                <Fact label={t("DirectX version")} value={selectedGpu.directx_version || "—"} />
                <Fact label={t("Physical location")} value={selectedGpu.location || "—"} />
                <Fact
                  label={t("Hardware reserved memory")}
                  value={selectedGpu.reserved_memory > 0 ? formatSize(selectedGpu.reserved_memory) : "—"}
                />
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
