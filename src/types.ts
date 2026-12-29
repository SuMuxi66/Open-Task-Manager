export interface ProcessInfo {
  pid: number;
  name: string;
  cpu_usage: number;
  memory: number;
  disk_bytes_per_sec: number;
  status: string;
  user_name: string | null;
  publisher: string | null;
}

export interface CpuInfo {
  brand: string;
  /** Current clock speed in MHz. */
  frequency_mhz: number;
  physical_cores: number;
  logical_cores: number;
  /** System-wide thread count. */
  threads: number;
  /** System-wide open kernel handles. */
  handles: number;
  /** Nominal base clock in MHz; 0 when unavailable. */
  base_frequency_mhz: number;
  /** Physical processor packages; 0 when unavailable. */
  sockets: number;
  virtualization: boolean;
  hypervisor: boolean;
  /** Total L1/L2/L3 cache sizes in bytes; 0 when unavailable. */
  l1_cache_bytes: number;
  l2_cache_bytes: number;
  l3_cache_bytes: number;
}

export interface MemoryDetails {
  /** System-wide committed memory and commit limit (RAM + page file), in bytes. */
  committed: number;
  commit_limit: number;
  /** Standby plus modified page list bytes (Task Manager's Cached). */
  cached: number;
  paged_pool: number;
  nonpaged_pool: number;
  /** Installed physical memory, including hardware-reserved memory, in bytes. */
  installed: number;
  /** Installed minus usable memory, in bytes. */
  reserved: number;
  /** Configured memory speed in MT/s; 0 when unavailable. */
  speed_mts: number;
  slots_used: number;
  slots_total: number;
  /** e.g. "DIMM" or "SODIMM"; empty when unavailable. */
  form_factor: string;
}

export interface DiskInfo {
  name: string;
  mount_point: string;
  kind: string;
  /** Drive model, e.g. "SKHynix_HFS512GEJ9X115N". */
  model: string;
  /** Bus type, e.g. "NVMe" or "SATA"; empty when unavailable. */
  bus_type: string;
  is_system: boolean;
  has_page_file: boolean;
  total_bytes: number;
  available_bytes: number;
  active_percent: number;
  read_bytes_per_sec: number;
  write_bytes_per_sec: number;
  /** Average response time per I/O request in milliseconds. */
  response_time_ms: number;
}

export interface NetworkInterface {
  name: string;
  /** Hardware description, e.g. "Intel(R) Wi-Fi 6 AX201 160MHz". */
  description: string;
  /** Connection name shown by Windows, e.g. "WLAN". */
  adapter_name: string;
  is_wifi: boolean;
  is_up: boolean;
  /** "802.11ax", "Ethernet", etc.; empty when unavailable. */
  connection_type: string;
  ssid: string;
  ipv4: string;
  ipv6: string;
  signal_percent: number | null;
  rx_bytes_per_sec: number;
  tx_bytes_per_sec: number;
}

export interface GpuInfo {
  name: string;
  /** Busiest engine utilization, 0-100. */
  utilization: number;
  /** Dedicated video memory in use, in bytes. */
  memory_used: number;
  /** Installed dedicated video memory, including hardware-reserved memory, in bytes. */
  memory_total: number;
  /** Dedicated video memory reserved for hardware/firmware, in bytes. */
  reserved_memory: number;
  /** Shared system memory in use, in bytes. */
  shared_memory_used: number;
  /** Shared system memory the adapter can use, in bytes. */
  shared_memory_total: number;
  /** Graphics driver version, e.g. "32.0.16.2147"; empty when unavailable. */
  driver_version: string;
  /** Graphics driver date as YYYY-MM-DD; empty when unavailable. */
  driver_date: string;
  /** Direct3D feature level, e.g. "12 (FL 12.2)". */
  directx_version: string;
  /** Localized PCI location, e.g. "PCI bus 1, device 0, function 0". */
  location: string;
  /** Temperature in degrees Celsius, or null when the driver doesn't report one. */
  temperature_c: number | null;
}

export interface SystemStats {
  cpu_usage: number;
  /** Utilization of each logical processor, 0-100, in CPU order. */
  cpu_cores: number[];
  /** System-wide kernel (privileged) CPU percentage, 0-100. */
  cpu_kernel_percent: number;
  /** Kernel percentage per logical processor, 0-100, in CPU order. */
  cpu_kernel_cores: number[];
  total_memory: number;
  used_memory: number;
  total_swap: number;
  used_swap: number;
  memory_details: MemoryDetails;
  disk_bytes_per_sec: number;
  disk_read_bytes_per_sec: number;
  disk_write_bytes_per_sec: number;
  disk_active_percent: number;
  network_rx_bytes_per_sec: number;
  network_tx_bytes_per_sec: number;
  uptime_secs: number;
  process_count: number;
  cpu_info: CpuInfo;
  disks: DiskInfo[];
  network_interfaces: NetworkInterface[];
  /** Hardware GPUs. Empty on platforms without GPU monitoring. */
  gpus: GpuInfo[];
}

export interface AppHistoryEntry {
  name: string;
  cpu_seconds: number;
}

export interface Snapshot {
  processes: ProcessInfo[];
  stats: SystemStats;
  app_history: AppHistoryEntry[];
}

export interface ServiceInfo {
  name: string;
  description: string;
  /** "System" or "User" systemd manager (Linux). */
  scope: string;
  /** "Running", "Stopped" or "Failed". */
  status: string;
}

export interface StartupAppInfo {
  id: string;
  name: string;
  publisher: string;
  enabled: boolean;
}

export interface DiskNode {
  name: string;
  kind: "dir" | "file" | "other";
  size: number;
  files: number;
  children: DiskNode[];
}

export interface ExtensionStat {
  ext: string;
  size: number;
  files: number;
}

export interface DiskScan {
  path: string;
  root: DiskNode;
  extensions: ExtensionStat[];
  errors: number;
  cancelled: boolean;
}
