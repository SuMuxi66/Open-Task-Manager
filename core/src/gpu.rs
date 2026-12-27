//! Windows GPU utilization and memory usage.
//!
//! Names, total VRAM and LUIDs come from DXGI. Per-adapter utilization and memory usage come from
//! the same PDH counters Windows Task Manager uses, so NVIDIA, AMD and Intel drivers all work
//! without vendor-specific APIs:
//! - `\GPU Engine(*)\Utilization Percentage`: one instance per process and engine. Values are
//!   summed per engine, then the busiest engine is the adapter's utilization (0-100).
//! - `\GPU Adapter Memory(*)\Dedicated Usage` and `\Shared Usage`: bytes in use per adapter.

use std::collections::{HashMap, HashSet};
use std::ptr;

use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
    PDH_HQUERY, PDH_MORE_DATA,
};

use crate::GpuInfo;

struct Adapter {
    luid: u64,
    name: String,
    dedicated_total: u64,
    shared_total: u64,
}

struct Query(PDH_HQUERY);

impl Drop for Query {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle was returned by PdhOpenQueryW and is closed exactly once here.
            unsafe { PdhCloseQuery(self.0) };
        }
    }
}

// SAFETY: PDH query handles can be passed between threads; the owning `Monitor` is guarded by a
// mutex, so only one thread uses the handle at a time.
unsafe impl Send for Query {}

pub struct GpuMonitor {
    adapters: Vec<Adapter>,
    query: Query,
    engine_counter: PDH_HCOUNTER,
    dedicated_counter: PDH_HCOUNTER,
    shared_counter: PDH_HCOUNTER,
    counters_ready: bool,
}

// SAFETY: the raw counter handles belong to `query` and are only used while the owning `Monitor`
// is locked, which serializes access just like `Query`.
unsafe impl Send for GpuMonitor {}

impl GpuMonitor {
    /// Never fails: when DXGI or the GPU performance counters are unavailable, `sample` returns no
    /// GPUs and the performance page simply omits its GPU tiles.
    pub fn new() -> Self {
        let mut monitor = GpuMonitor {
            adapters: enumerate_adapters(),
            query: Query(ptr::null_mut()),
            engine_counter: ptr::null_mut(),
            dedicated_counter: ptr::null_mut(),
            shared_counter: ptr::null_mut(),
            counters_ready: false,
        };
        if monitor.adapters.is_empty() {
            return monitor;
        }
        // SAFETY: `query.0` is a valid out-pointer and stays owned by `monitor.query`.
        let opened = unsafe { PdhOpenQueryW(ptr::null(), 0, &mut monitor.query.0) };
        if opened != 0 {
            return monitor;
        }
        let Some(engine) = add_counter(monitor.query.0, r"\GPU Engine(*)\Utilization Percentage") else {
            return monitor;
        };
        let Some(dedicated) = add_counter(monitor.query.0, r"\GPU Adapter Memory(*)\Dedicated Usage") else {
            return monitor;
        };
        monitor.engine_counter = engine;
        monitor.dedicated_counter = dedicated;
        // Shared memory is optional; keep showing dedicated memory if this counter is missing.
        if let Some(shared) = add_counter(monitor.query.0, r"\GPU Adapter Memory(*)\Shared Usage") {
            monitor.shared_counter = shared;
        }
        // Prime the query so the first sample's rate counters have a previous reading to diff.
        // SAFETY: `query.0` is the open query handle.
        unsafe { PdhCollectQueryData(monitor.query.0) };
        monitor.counters_ready = true;
        monitor
    }

    /// Current utilization and memory usage for each hardware adapter, in DXGI order.
    /// `system_memory` is the fallback shared-memory total (half of RAM) if DXGI doesn't say.
    pub fn sample(&mut self, system_memory: u64) -> Vec<GpuInfo> {
        if !self.counters_ready {
            return Vec::new();
        }
        // SAFETY: `query.0` is the open query handle; a failed collect just leaves stale or empty
        // counter data, which the readers below handle.
        unsafe { PdhCollectQueryData(self.query.0) };

        let engines = counter_values(self.engine_counter);
        let dedicated = counter_values(self.dedicated_counter);
        let shared = counter_values(self.shared_counter);

        // Some systems (virtual display drivers, GPU partitions) enumerate extra DXGI adapters
        // that have no performance counters. Keep the adapters PDH actually reports on, which are
        // the real GPUs Task Manager shows.
        let mut reported_luids = HashSet::new();
        for (name, _) in engines.iter().chain(dedicated.iter()).chain(shared.iter()) {
            if let Some((luid, _)) = parse_luid(name) {
                reported_luids.insert(luid);
            }
        }

        // Sum each engine's usage across processes (an engine is shared by all processes), then
        // the busiest engine is the adapter's overall utilization, matching Task Manager.
        let mut engine_totals: HashMap<(u64, &str), f64> = HashMap::new();
        for (name, value) in &engines {
            if let Some((luid, tail)) = parse_luid(name) {
                *engine_totals.entry((luid, tail)).or_insert(0.0) += value.max(0.0);
            }
        }
        let mut max_utilization: HashMap<u64, f64> = HashMap::new();
        for ((luid, _), value) in &engine_totals {
            let entry = max_utilization.entry(*luid).or_insert(0.0);
            *entry = entry.max(value.min(100.0));
        }

        let dedicated_used = memory_by_luid(&dedicated);
        let shared_used = memory_by_luid(&shared);
        let fallback_shared = system_memory / 2;

        self.adapters
            .iter()
            .filter(|adapter| reported_luids.contains(&adapter.luid))
            .map(|adapter| {
                let utilization = max_utilization.get(&adapter.luid).copied().unwrap_or(0.0).clamp(0.0, 100.0);
                let memory_used = dedicated_used.get(&adapter.luid).copied().unwrap_or(0.0);
                let shared_memory_used = shared_used.get(&adapter.luid).copied().unwrap_or(0.0);
                let shared_memory_total = if adapter.shared_total > 0 {
                    adapter.shared_total
                } else {
                    fallback_shared
                };
                GpuInfo {
                    name: adapter.name.clone(),
                    utilization: utilization as f32,
                    memory_used: bytes(memory_used).min(adapter.dedicated_total),
                    memory_total: adapter.dedicated_total,
                    shared_memory_used: bytes(shared_memory_used).min(shared_memory_total),
                    shared_memory_total,
                }
            })
            .collect()
    }
}

/// Turns a PDH byte count into a non-negative whole number of bytes.
fn bytes(value: f64) -> u64 {
    if value.is_finite() && value > 0.0 {
        value.round() as u64
    } else {
        0
    }
}

fn memory_by_luid(values: &[(String, f64)]) -> HashMap<u64, f64> {
    let mut totals = HashMap::new();
    for (name, value) in values {
        if let Some((luid, _)) = parse_luid(name) {
            let entry = totals.entry(luid).or_insert(0.0f64);
            *entry = entry.max(value.max(0.0));
        }
    }
    totals
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Adds an English counter path so the code works on localized Windows too.
fn add_counter(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let path = wide(path);
    let mut counter: PDH_HCOUNTER = ptr::null_mut();
    // SAFETY: `query` is open, `path` is NUL-terminated, and `counter` is a valid out-pointer.
    let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
    (status == 0 && !counter.is_null()).then_some(counter)
}

fn counter_values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    if counter.is_null() {
        return Vec::new();
    }
    let mut size = 0u32;
    let mut count = 0u32;
    // SAFETY: a null buffer with size 0 asks PDH how many bytes the wildcard instances need.
    let status =
        unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, ptr::null_mut()) };
    if status != PDH_MORE_DATA || size == 0 || count == 0 {
        return Vec::new();
    }
    // A u64 buffer keeps the allocation aligned for PDH_FMT_COUNTERVALUE_ITEM_W.
    let words = (size as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buffer = vec![0u64; words];
    // SAFETY: the buffer is at least `size` bytes and aligned for the item layout.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
        )
    };
    if status != 0 || count == 0 {
        return Vec::new();
    }
    // SAFETY: PDH wrote `count` items into `buffer`, which lives until this function returns.
    let items = unsafe {
        std::slice::from_raw_parts(buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), count as usize)
    };
    items
        .iter()
        .filter_map(|item| {
            let status = item.FmtValue.CStatus;
            if status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA {
                return None;
            }
            if item.szName.is_null() {
                return None;
            }
            // SAFETY: PDH owns the NUL-terminated UTF-16 instance name for as long as `buffer`.
            let name = unsafe { wide_ptr_to_string(item.szName) };
            // SAFETY: PDH_FMT_DOUBLE was requested, so the double member of the union is active.
            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
            value.is_finite().then_some((name, value))
        })
        .collect()
}

/// Reads a NUL-terminated UTF-16 string owned by PDH.
unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

fn enumerate_adapters() -> Vec<Adapter> {
    let mut adapters = Vec::new();
    // SAFETY: standard DXGI calls; every returned result is checked before use.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return adapters;
        };
        let mut index = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            // Basic Render Driver and virtual display adapters aren't real GPUs.
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let dedicated_total = desc.DedicatedVideoMemory as u64;
            if dedicated_total == 0 {
                continue;
            }
            let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
            if name.is_empty() {
                continue;
            }
            // PDH names LUIDs as high part then low part; store the combined value to match.
            let luid = ((desc.AdapterLuid.HighPart as u32 as u64) << 32) | desc.AdapterLuid.LowPart as u64;
            adapters.push(Adapter {
                luid,
                name,
                dedicated_total,
                shared_total: desc.SharedSystemMemory as u64,
            });
        }
    }
    adapters
}

/// Extracts the adapter LUID and instance suffix from a PDH GPU counter instance name, e.g.
/// `pid_4242_luid_0x00000000_0x00012d9c_phys_0_eng_0_engtype_3d` → `(0x12d9c, "phys_0_eng_...")`.
fn parse_luid(name: &str) -> Option<(u64, &str)> {
    let (_, rest) = name.split_once("luid_")?;
    let (high, rest) = rest.split_once('_')?;
    let (low, tail) = rest.split_once('_')?;
    let high = parse_hex_u32(high)?;
    let low = parse_hex_u32(low)?;
    Some((((high as u64) << 32) | low as u64, tail))
}

fn parse_hex_u32(text: &str) -> Option<u32> {
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"))?;
    u32::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_engine_instance_names() {
        assert_eq!(
            parse_luid("pid_11572_luid_0x00000000_0x00012d9c_phys_0_eng_0_engtype_3d"),
            Some((0x12d9c, "phys_0_eng_0_engtype_3d"))
        );
        assert_eq!(
            parse_luid("pid_4_luid_0x00000001_0x0000abcd_phys_1_eng_4_engtype_copy"),
            Some(((1u64 << 32) | 0xabcd, "phys_1_eng_4_engtype_copy"))
        );
    }

    #[test]
    fn parses_adapter_memory_instance_names() {
        assert_eq!(
            parse_luid("luid_0x00000000_0x00012d9c_phys_0"),
            Some((0x12d9c, "phys_0"))
        );
    }

    #[test]
    fn ignores_unrelated_instance_names() {
        assert_eq!(parse_luid("pid_1234"), None);
        assert_eq!(parse_luid("luid_0xZZZZ_0x0001_phys_0"), None);
        assert_eq!(parse_luid("luid_0x00000000"), None);
    }

    #[test]
    fn groups_utilization_by_engine_and_takes_the_busiest() {
        let engines = vec![
            ("pid_1_luid_0x00000000_0x00000010_phys_0_eng_0_engtype_3d".to_string(), 40.0),
            ("pid_2_luid_0x00000000_0x00000010_phys_0_eng_0_engtype_3d".to_string(), 35.0),
            ("pid_1_luid_0x00000000_0x00000010_phys_0_eng_4_engtype_copy".to_string(), 20.0),
            ("pid_2_luid_0x00000000_0x00000020_phys_0_eng_0_engtype_3d".to_string(), 12.0),
        ];
        let mut totals: HashMap<(u64, &str), f64> = HashMap::new();
        for (name, value) in &engines {
            if let Some((luid, tail)) = parse_luid(name) {
                *totals.entry((luid, tail)).or_insert(0.0) += value;
            }
        }
        let mut busiest: HashMap<u64, f64> = HashMap::new();
        for ((luid, _), value) in &totals {
            let entry = busiest.entry(*luid).or_insert(0.0);
            *entry = entry.max(value.min(100.0));
        }
        assert_eq!(busiest.get(&0x10), Some(&75.0));
        assert_eq!(busiest.get(&0x20), Some(&12.0));
    }
}