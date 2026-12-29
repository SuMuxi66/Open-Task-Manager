import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import type { DiskInfo, NetworkInterface, SystemStats } from "./types";
import {
  formatCapacity,
  formatDiskRate,
  formatGB,
  formatHz,
  formatNetRate,
  formatSize,
  formatUptime,
} from "./format";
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

export interface DiskHistory {
  /** Active time percentage series. */
  active: number[];
  /** Read throughput in bytes/sec. */
  read: number[];
  /** Write throughput in bytes/sec. */
  write: number[];
}

export interface NetHistory {
  /** Receive throughput in bytes/sec. */
  rx: number[];
  /** Send throughput in bytes/sec. */
  tx: number[];
}

export interface PerfHistory {
  cpu: number[];
  /** System-wide kernel (privileged) CPU utilization series. */
  cpuKernel: number[];
  memory: number[];
  /** One series per logical processor. */
  cores: number[][];
  /** Kernel utilization series per logical processor. */
  coreKernels: number[][];
  /** Utilization and dedicated memory series per GPU, in adapter order. */
  gpus: GpuHistory[];
  /** Per-disk active/read/write series, in `stats.disks` order. */
  disks: DiskHistory[];
  /** Per-interface receive/send series, in `stats.network_interfaces` order. */
  nets: NetHistory[];
}

type MetricKey = "cpu" | "memory" | `disk:${number}` | `net:${number}` | `gpu:${number}`;

const CPU_COLOR = "#0ea5e9";
const KERNEL_COLOR = "#0369a1";
const MEMORY_COLOR = "#8b5cf6";
const DISK_COLOR = "#22c55e";
const NET_COLOR = "#ec4899";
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

/** Rounds the top of a transfer-rate chart to a readable 1/2/5 x 10^n value. */
function niceChartMax(values: number[], min: number): number {
  const peak = Math.max(0, ...values);
  if (peak <= 0) return min;
  const raw = Math.max(peak * 1.2, min);
  const exponent = Math.floor(Math.log10(raw));
  const fraction = raw / 10 ** exponent;
  const nice = fraction <= 1 ? 1 : fraction <= 2 ? 2 : fraction <= 5 ? 5 : 10;
  return nice * 10 ** exponent;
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

function GridLines({ width, height, columns = false }: { width: number; height: number; columns?: boolean }) {
  const rows = [0.25, 0.5, 0.75];
  return (
    <>
      {rows.map((g) => (
        <line key={`y${g}`} x1={0} x2={width} y1={height * g} y2={height * g} className="perf-grid-line" />
      ))}
      {columns &&
        [0.2, 0.4, 0.6, 0.8].map((g) => (
          <line key={`x${g}`} x1={width * g} x2={width * g} y1={0} y2={height} className="perf-grid-line" />
        ))}
    </>
  );
}

function ChartFrame({
  topLabel,
  maxLabel,
  seconds,
  children,
}: {
  topLabel: string;
  maxLabel: string;
  seconds: number;
  children: ReactNode;
}) {
  return (
    <div className="perf-chart-wrap">
      <div className="perf-chart-axis-top">
        <span>{topLabel}</span>
        <span>{maxLabel}</span>
      </div>
      {children}
      <div className="perf-chart-axis-bottom">
        <span>{t("{seconds} seconds", { seconds })}</span>
        <span>0</span>
      </div>
    </div>
  );
}

function BigChart({
  data,
  max,
  color,
  topLabel,
  maxLabel,
  seconds,
}: {
  data: number[];
  max: number;
  color: string;
  topLabel: string;
  maxLabel: string;
  seconds: number;
}) {
  const width = 900;
  const height = 260;
  const line = pathFor(data, width, height, max);
  const area = line ? `${line} L${width},${height} L0,${height} Z` : "";

  return (
    <ChartFrame topLabel={topLabel} maxLabel={maxLabel} seconds={seconds}>
      <svg viewBox={`0 0 ${width} ${height}`} className="perf-chart" preserveAspectRatio="none">
        <GridLines width={width} height={height} />
        {area && <path d={area} fill={color} fillOpacity={0.15} stroke="none" />}
        {line && <path d={line} fill="none" stroke={color} strokeWidth={2} />}
      </svg>
    </ChartFrame>
  );
}

interface ChartSeries {
  data: number[];
  color: string;
  fill?: boolean;
  fillOpacity?: number;
  dashed?: boolean;
  strokeWidth?: number;
  className?: string;
}

/** One chart with multiple overlaid series; used for disk read/write and Wi-Fi send/receive. */
function DualChart({
  series,
  max,
  topLabel,
  maxLabel,
  seconds,
}: {
  series: ChartSeries[];
  max: number;
  topLabel: string;
  maxLabel: string;
  seconds: number;
}) {
  const width = 900;
  const height = 260;
  return (
    <ChartFrame topLabel={topLabel} maxLabel={maxLabel} seconds={seconds}>
      <svg viewBox={`0 0 ${width} ${height}`} className="perf-chart" preserveAspectRatio="none">
        <GridLines width={width} height={height} />
        {series.map((item, i) => {
          const line = pathFor(item.data, width, height, max);
          const area = item.fill && line ? `${line} L${width},${height} L0,${height} Z` : "";
          return (
            <g key={i} className={item.className}>
              {area && <path d={area} fill={item.color} fillOpacity={item.fillOpacity ?? 0.15} stroke="none" />}
              {line && (
                <path
                  d={line}
                  fill="none"
                  stroke={item.color}
                  strokeWidth={item.strokeWidth ?? 2}
                  strokeDasharray={item.dashed ? "5 4" : undefined}
                />
              )}
            </g>
          );
        })}
      </svg>
    </ChartFrame>
  );
}

function CoreChart({
  index,
  usage,
  data,
  kernel,
  showKernel,
  color,
}: {
  index: number;
  usage: number;
  data: number[];
  kernel?: number[];
  showKernel?: boolean;
  color: string;
}) {
  const width = 180;
  const height = 100;
  const line = pathFor(data, width, height, 100);
  const area = line ? `${line} L${width},${height} L0,${height} Z` : "";
  const kernelLine = showKernel && kernel ? pathFor(kernel, width, height, 100) : "";
  const kernelArea = kernelLine ? `${kernelLine} L${width},${height} L0,${height} Z` : "";

  return (
    <div className="perf-core-chart" title={`CPU ${index} · ${usage.toFixed(0)}%`}>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="perf-chart"
        preserveAspectRatio="none"
        role="img"
        aria-label={`CPU ${index} · ${usage.toFixed(0)}%`}
      >
        <GridLines width={width} height={height} columns />
        {area && <path d={area} fill={color} fillOpacity={0.18} stroke="none" />}
        {line && <path d={line} fill="none" stroke={color} strokeWidth={1.5} />}
        {kernelArea && (
          <path d={kernelArea} className="perf-kernel-area" fill={KERNEL_COLOR} fillOpacity={0.48} stroke="none" />
        )}
        {kernelLine && (
          <path d={kernelLine} className="perf-kernel-line" fill="none" stroke={KERNEL_COLOR} strokeWidth={1.2} />
        )}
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

function Fact({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="perf-fact">
      <span className="perf-fact-label">{label}</span>
      <span className="perf-fact-value">{value}</span>
    </div>
  );
}

function SignalBars({ percent }: { percent: number }) {
  const clamped = Math.max(0, Math.min(100, percent));
  const active = Math.ceil((clamped / 100) * 5);
  return (
    <span className="signal-bars" role="img" aria-label={`${Math.round(clamped)}%`}>
      {[1, 2, 3, 4, 5].map((level) => (
        <span
          key={level}
          className={`signal-bar ${level <= active ? "active" : ""}`}
          style={{ height: `${4 + level * 3}px` }}
        />
      ))}
      <span className="signal-text">{Math.round(clamped)}%</span>
    </span>
  );
}

function formatCache(bytes: number): string {
  return bytes > 0 ? formatSize(bytes) : "—";
}

function diskLabel(disk: DiskInfo): string {
  if (/^[A-Za-z]:/.test(disk.mount_point)) return disk.mount_point.slice(0, 2).toUpperCase();
  return disk.mount_point || disk.name;
}

function networkTitle(net: NetworkInterface, fallback: string): string {
  if (net.is_wifi) return "Wi-Fi";
  return net.adapter_name || fallback;
}

type CpuGraphMode = "logical" | "overall";
type PerfSubmenu = "graph" | "view" | null;

function PerfContextMenu({
  x,
  y,
  activeKey,
  cpuGraphMode,
  showKernelTimes,
  graphSummary,
  tiles,
  onGraphMode,
  onToggleKernel,
  onToggleSummary,
  onSelect,
  onCopy,
  onClose,
}: {
  x: number;
  y: number;
  activeKey: MetricKey;
  cpuGraphMode: CpuGraphMode;
  showKernelTimes: boolean;
  graphSummary: boolean;
  tiles: Array<{ key: MetricKey; title: string }>;
  onGraphMode: (mode: CpuGraphMode) => void;
  onToggleKernel: () => void;
  onToggleSummary: () => void;
  onSelect: (key: MetricKey) => void;
  onCopy: () => void;
  onClose: () => void;
}) {
  const t = useT();
  const [submenu, setSubmenu] = useState<PerfSubmenu>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) onClose();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "c") {
        event.preventDefault();
        onCopy();
      }
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose, onCopy]);

  const left = Math.max(8, Math.min(x, window.innerWidth - 430));
  const top = Math.max(8, Math.min(y, window.innerHeight - 280));

  return (
    <div
      ref={menuRef}
      className="context-menu perf-context-menu"
      role="menu"
      aria-label={t("Performance graph menu")}
      style={{ left, top }}
      onContextMenu={(event) => event.preventDefault()}
    >
      {activeKey === "cpu" && (
        <div className="perf-menu-group" onMouseEnter={() => setSubmenu("graph")}>
          <button
            type="button"
            role="menuitem"
            aria-haspopup="menu"
            aria-expanded={submenu === "graph"}
            className="context-menu-item perf-menu-parent"
            onClick={() => setSubmenu((current) => (current === "graph" ? null : "graph"))}
          >
            <span className="perf-menu-label">{t("Change graph to (H)")}</span>
            <span className="perf-menu-arrow" aria-hidden="true">
              ›
            </span>
          </button>
          {submenu === "graph" && (
            <div className="perf-context-submenu" role="menu" aria-label={t("Change graph to (H)")}>
              <button
                type="button"
                role="menuitemradio"
                aria-checked={cpuGraphMode === "overall"}
                className="context-menu-item perf-menu-check"
                onClick={() => {
                  onGraphMode("overall");
                  onClose();
                }}
              >
                <span className="perf-menu-checkmark" aria-hidden="true">
                  {cpuGraphMode === "overall" ? "✓" : ""}
                </span>
                <span>{t("Overall utilization")}</span>
              </button>
              <button
                type="button"
                role="menuitemradio"
                aria-checked={cpuGraphMode === "logical"}
                className="context-menu-item perf-menu-check"
                onClick={() => {
                  onGraphMode("logical");
                  onClose();
                }}
              >
                <span className="perf-menu-checkmark" aria-hidden="true">
                  {cpuGraphMode === "logical" ? "✓" : ""}
                </span>
                <span>{t("Logical processors")}</span>
              </button>
            </div>
          )}
        </div>
      )}

      {activeKey === "cpu" && (
        <button
          type="button"
          role="menuitemcheckbox"
          aria-checked={showKernelTimes}
          className="context-menu-item perf-menu-check"
          onMouseEnter={() => setSubmenu(null)}
          onClick={() => {
            onToggleKernel();
            onClose();
          }}
        >
          <span className="perf-menu-checkmark" aria-hidden="true">
            {showKernelTimes ? "✓" : ""}
          </span>
          <span>{t("Show kernel times (K)")}</span>
        </button>
      )}

      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={graphSummary}
        className="context-menu-item perf-menu-check"
        onMouseEnter={() => setSubmenu(null)}
        onClick={() => {
          onToggleSummary();
          onClose();
        }}
      >
        <span className="perf-menu-checkmark" aria-hidden="true">
          {graphSummary ? "✓" : ""}
        </span>
        <span>{t("Graph summary view (W)")}</span>
      </button>

      <div className="perf-menu-group" onMouseEnter={() => setSubmenu("view")}>
        <button
          type="button"
          role="menuitem"
          aria-haspopup="menu"
          aria-expanded={submenu === "view"}
          className="context-menu-item perf-menu-parent"
          onClick={() => setSubmenu((current) => (current === "view" ? null : "view"))}
        >
          <span className="perf-menu-label">{t("View (V)")}</span>
          <span className="perf-menu-arrow" aria-hidden="true">
            ›
          </span>
        </button>
        {submenu === "view" && (
          <div className="perf-context-submenu" role="menu" aria-label={t("View (V)")}>
            {tiles.map((tile) => (
              <button
                key={tile.key}
                type="button"
                role="menuitemradio"
                aria-checked={activeKey === tile.key}
                className="context-menu-item perf-menu-check"
                onClick={() => {
                  onSelect(tile.key);
                  onClose();
                }}
              >
                <span className="perf-menu-checkmark" aria-hidden="true">
                  {activeKey === tile.key ? "✓" : ""}
                </span>
                <span>{tile.title}</span>
              </button>
            ))}
          </div>
        )}
      </div>

      <button
        type="button"
        role="menuitem"
        className="context-menu-item perf-menu-copy"
        onMouseEnter={() => setSubmenu(null)}
        onClick={onCopy}
      >
        <span className="perf-menu-label">{t("Copy (C)")}</span>
        <span className="perf-menu-shortcut">Ctrl+C</span>
      </button>
    </div>
  );
}

export default function PerformancePane({
  stats,
  history,
  pollMs = POLL_MS,
}: {
  stats: SystemStats | null;
  history: PerfHistory;
  pollMs?: number;
}) {
  const t = useT();
  const [selected, setSelected] = useState<MetricKey>("cpu");
  const [cpuGraphMode, setCpuGraphMode] = useState<CpuGraphMode>("logical");
  const [showKernelTimes, setShowKernelTimes] = useState(false);
  const [graphSummary, setGraphSummary] = useState(false);
  const [menuPos, setMenuPos] = useState<{ x: number; y: number } | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const detailRef = useRef<HTMLDivElement>(null);
  const historySeconds = (HISTORY_LEN * pollMs) / 1000;

  const closeMenu = useCallback(() => setMenuPos(null), []);
  const copyDetail = useCallback(async () => {
    setMenuPos(null);
    const text = detailRef.current?.innerText.trim() ?? "";
    if (!text) return;
    let copied = false;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      // WebView clipboard permissions can be unavailable; fall back to execCommand.
      const area = document.createElement("textarea");
      area.value = text;
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body.appendChild(area);
      area.select();
      try {
        copied = document.execCommand("copy");
      } catch {
        copied = false;
      }
      area.remove();
    }
    if (copied) setToast(t("Copied to clipboard"));
  }, [t]);

  useEffect(() => {
    if (!toast) return;
    const id = window.setTimeout(() => setToast(null), 1600);
    return () => window.clearTimeout(id);
  }, [toast]);

  const memPercent = stats ? (stats.used_memory / stats.total_memory) * 100 : 0;
  const disks = stats?.disks ?? [];
  const networks = stats?.network_interfaces ?? [];

  const diskTypeLabel = (disk: DiskInfo): string => {
    const kind = disk.kind ? t(disk.kind) : "";
    if (kind && disk.bus_type) return `${kind} (${disk.bus_type})`;
    return kind || disk.bus_type || "—";
  };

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
      color: CPU_COLOR,
    },
    {
      key: "memory",
      title: t("Memory"),
      subtitle: stats
        ? `${formatGB(stats.used_memory)}/${formatGB(stats.total_memory)} (${memPercent.toFixed(0)}%)`
        : "…",
      data: history.memory,
      max: 100,
      color: MEMORY_COLOR,
    },
  ];

  disks.forEach((disk, i) => {
    tiles.push({
      key: `disk:${i}`,
      title: `${t("Disk")} ${i} (${diskLabel(disk)})`,
      subtitle: `${diskTypeLabel(disk)}  ${disk.active_percent.toFixed(0)}%`,
      data: history.disks[i]?.active ?? [],
      max: 100,
      color: DISK_COLOR,
    });
  });

  networks.forEach((net, i) => {
    const netHistory = history.nets[i];
    const historyRx = netHistory?.rx ?? [];
    const historyTx = netHistory?.tx ?? [];
    const combined = historyRx.map((rx, j) => rx + (historyTx[j] ?? 0));
    const totalRate = net.rx_bytes_per_sec + net.tx_bytes_per_sec;
    tiles.push({
      key: `net:${i}`,
      title: networkTitle(net, t("Network")),
      subtitle: `${net.adapter_name || net.name}  ${formatNetRate(totalRate)}`,
      data: combined,
      max: niceChartMax([...combined, totalRate], 10_000),
      color: NET_COLOR,
    });
  });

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
  const diskIndex = activeKey.startsWith("disk:") ? Number(activeKey.slice("disk:".length)) : null;
  const selectedDisk = diskIndex !== null ? stats?.disks[diskIndex] : undefined;
  const selectedDiskHistory = diskIndex !== null ? history.disks[diskIndex] : undefined;
  const netIndex = activeKey.startsWith("net:") ? Number(activeKey.slice("net:".length)) : null;
  const selectedNet = netIndex !== null ? stats?.network_interfaces[netIndex] : undefined;
  const selectedNetHistory = netIndex !== null ? history.nets[netIndex] : undefined;
  const memDetails = stats?.memory_details;

  const maxDiskRate = selectedDisk
    ? niceChartMax(
        [
          ...(selectedDiskHistory?.read ?? []),
          ...(selectedDiskHistory?.write ?? []),
          selectedDisk.read_bytes_per_sec,
          selectedDisk.write_bytes_per_sec,
        ],
        100 * 1024,
      )
    : 100 * 1024;
  const maxNetRate = selectedNet
    ? niceChartMax(
        [
          ...(selectedNetHistory?.rx ?? []),
          ...(selectedNetHistory?.tx ?? []),
          selectedNet.rx_bytes_per_sec,
          selectedNet.tx_bytes_per_sec,
        ],
        10_000,
      )
    : 10_000;

  return (
    <div className={`perf-pane ${graphSummary ? "summary-view" : ""}`}>
      {!graphSummary && (
        <div className="panel-header">
          <h1>{t("Performance")}</h1>
        </div>
      )}

      <div className="perf-layout">
        {!graphSummary && (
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
        )}

        <div
          ref={detailRef}
          className="perf-detail"
          onContextMenu={(event) => {
            event.preventDefault();
            setMenuPos({ x: event.clientX, y: event.clientY });
          }}
          onDoubleClick={(event) => {
            const target = event.target as HTMLElement;
            if (target.closest(".perf-chart-wrap, .perf-core-chart, .perf-core-grid")) {
              setGraphSummary((value) => !value);
            }
          }}
          title={graphSummary ? t("Right-click or double-click to exit graph summary view") : undefined}
        >
          {!graphSummary && (
            <div className="perf-detail-header">
              <h2>{activeTile.title}</h2>
              {activeKey === "cpu" && stats && <span className="perf-detail-model">{stats.cpu_info.brand}</span>}
              {selectedDisk && (
                <span className="perf-detail-model">{selectedDisk.model || selectedDisk.bus_type}</span>
              )}
              {selectedNet && (
                <span className="perf-detail-model">{selectedNet.description || selectedNet.adapter_name}</span>
              )}
              {selectedGpu && <span className="perf-detail-model">{selectedGpu.name}</span>}
            </div>
          )}

          {activeKey === "cpu" && (
            <>
              {cpuGraphMode === "logical" && (
                <div className="perf-core-caption">
                  {t("{seconds} seconds utilization %", { seconds: historySeconds })}
                </div>
              )}
              {/* Compact per-core graphs first, like Windows Task Manager; summary below. */}
              {cpuGraphMode === "logical" ? (
                <div className="perf-core-grid">
                  {(stats?.cpu_cores ?? []).map((usage, i) => (
                    <CoreChart
                      key={i}
                      index={i}
                      usage={usage}
                      data={history.cores[i] ?? []}
                      kernel={history.coreKernels[i]}
                      showKernel={showKernelTimes}
                      color={CPU_COLOR}
                    />
                  ))}
                </div>
              ) : (
                <DualChart
                  series={[
                    { data: history.cpu, color: CPU_COLOR, fill: true, strokeWidth: 2 },
                    ...(showKernelTimes
                      ? [
                          {
                            data: history.cpuKernel,
                            color: KERNEL_COLOR,
                            fill: true,
                            fillOpacity: 0.42,
                            strokeWidth: 1.5,
                            className: "perf-kernel-series",
                          },
                        ]
                      : []),
                  ]}
                  max={100}
                  topLabel={`${t("Utilization")}${stats ? ` ${stats.cpu_usage.toFixed(0)}%` : ""}`}
                  maxLabel="100%"
                  seconds={historySeconds}
                />
              )}
              {!graphSummary && (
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
                    <div className="perf-facts detail-specs cpu-specs">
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
              )}
            </>
          )}

          {activeKey === "memory" && (
            <>
              <BigChart
                data={history.memory}
                max={100}
                color={MEMORY_COLOR}
                topLabel={t("% Utilization")}
                maxLabel="100%"
                seconds={historySeconds}
              />
              {!graphSummary && (
                <>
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
            </>
          )}

          {selectedDisk && (
            <>
              <div className="perf-chart-stack disk-chart-stack">
                <BigChart
                  data={selectedDiskHistory?.active ?? []}
                  max={100}
                  color={DISK_COLOR}
                  topLabel={`${t("Active time")} ${selectedDisk.active_percent.toFixed(0)}%`}
                  maxLabel="100%"
                  seconds={historySeconds}
                />
                <DualChart
                  series={[
                    { data: selectedDiskHistory?.read ?? [], color: DISK_COLOR, fill: true },
                    { data: selectedDiskHistory?.write ?? [], color: DISK_COLOR, dashed: true },
                  ]}
                  max={maxDiskRate}
                  topLabel={t("Disk transfer rate")}
                  maxLabel={formatDiskRate(maxDiskRate)}
                  seconds={historySeconds}
                />
              </div>
              {!graphSummary && (
                <div className="disk-summary">
                  <div className="disk-metrics">
                    <StatBlock
                      label={t("Active time")}
                      value={`${selectedDisk.active_percent.toFixed(0)}%`}
                    />
                    <StatBlock
                      label={t("Average response time")}
                      value={`${selectedDisk.response_time_ms.toFixed(1)} ms`}
                    />
                    <div className="disk-rate read">
                      <StatBlock label={t("Read speed")} value={formatDiskRate(selectedDisk.read_bytes_per_sec)} />
                    </div>
                    <div className="disk-rate write">
                      <StatBlock label={t("Write speed")} value={formatDiskRate(selectedDisk.write_bytes_per_sec)} />
                    </div>
                  </div>
                  <div className="perf-facts detail-specs disk-specs">
                    <Fact label={t("Capacity")} value={formatCapacity(selectedDisk.total_bytes)} />
                    <Fact label={t("Formatted")} value={formatCapacity(selectedDisk.total_bytes)} />
                    <Fact label={t("System disk")} value={t(selectedDisk.is_system ? "Yes" : "No")} />
                    <Fact label={t("Page file")} value={t(selectedDisk.has_page_file ? "Yes" : "No")} />
                    <Fact label={t("Type")} value={diskTypeLabel(selectedDisk)} />
                  </div>
                </div>
              )}
            </>
          )}

          {selectedNet && (
            <>
              <DualChart
                series={[
                  { data: selectedNetHistory?.rx ?? [], color: NET_COLOR, fill: true },
                  { data: selectedNetHistory?.tx ?? [], color: NET_COLOR, dashed: true },
                ]}
                max={maxNetRate}
                topLabel={t("Throughput")}
                maxLabel={formatNetRate(maxNetRate)}
                seconds={historySeconds}
              />
              {!graphSummary && (
                <div className="net-summary">
                  <div className="net-metrics">
                    <div className="net-rate tx">
                      <StatBlock label={t("Send")} value={formatNetRate(selectedNet.tx_bytes_per_sec)} />
                    </div>
                    <div className="net-rate rx">
                      <StatBlock label={t("Receive")} value={formatNetRate(selectedNet.rx_bytes_per_sec)} />
                    </div>
                  </div>
                  <div className="perf-facts detail-specs net-specs">
                    <Fact label={t("Adapter name")} value={selectedNet.adapter_name || selectedNet.name || "—"} />
                    {selectedNet.is_wifi && <Fact label="SSID" value={selectedNet.ssid || "—"} />}
                    <Fact
                      label={t("Connection type")}
                      value={selectedNet.connection_type ? t(selectedNet.connection_type) : "—"}
                    />
                    <Fact label={t("IPv4 address")} value={selectedNet.ipv4 || "—"} />
                    <Fact label={t("IPv6 address")} value={selectedNet.ipv6 || "—"} />
                    {selectedNet.is_wifi && (
                      <Fact
                        label={t("Signal strength")}
                        value={
                          selectedNet.signal_percent != null ? (
                            <SignalBars percent={selectedNet.signal_percent} />
                          ) : (
                            "—"
                          )
                        }
                      />
                    )}
                  </div>
                </div>
              )}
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
                  seconds={historySeconds}
                />
                <BigChart
                  data={selectedGpuHistory?.memory ?? []}
                  max={selectedGpu.memory_total}
                  color={GPU_COLOR}
                  topLabel={t("Dedicated GPU memory")}
                  maxLabel={formatGB(selectedGpu.memory_total)}
                  seconds={historySeconds}
                />
              </div>
              {!graphSummary && (
                <>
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
            </>
          )}
        </div>
      </div>
      {menuPos && (
        <PerfContextMenu
          x={menuPos.x}
          y={menuPos.y}
          activeKey={activeKey}
          cpuGraphMode={cpuGraphMode}
          showKernelTimes={showKernelTimes}
          graphSummary={graphSummary}
          tiles={tiles}
          onGraphMode={setCpuGraphMode}
          onToggleKernel={() => setShowKernelTimes((value) => !value)}
          onToggleSummary={() => setGraphSummary((value) => !value)}
          onSelect={setSelected}
          onCopy={copyDetail}
          onClose={closeMenu}
        />
      )}
      {toast && (
        <div className="perf-toast" role="status">
          {toast}
        </div>
      )}
    </div>
  );
}