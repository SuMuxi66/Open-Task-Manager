//! Windows GPU utilization, memory usage and adapter details.
//!
//! Names, total VRAM, LUIDs and DirectX feature level come from DXGI / Direct3D 12. Per-adapter
//! utilization and memory usage come from the same PDH counters Windows Task Manager uses, so
//! NVIDIA, AMD and Intel drivers all work without vendor-specific APIs:
//! - `\GPU Engine(*)\Utilization Percentage`: one instance per process and engine. Values are
//!   summed per engine, then the busiest engine is the adapter's utilization (0-100).
//! - `\GPU Adapter Memory(*)\Dedicated Usage` and `\Shared Usage`: bytes in use per adapter.
//!
//! Driver version/date, physical location and installed VRAM come from the display device's PnP
//! properties via SetupAPI. Temperature comes from the WDDM adapter performance query (the same
//! data Task Manager shows).

use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::ptr;

use windows::core::PCWSTR;
use windows::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, D3DKMT_CLOSEADAPTER,
    D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO, KMTQAITYPE_ADAPTERPERFDATA,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW, DIGCF_PRESENT,
    GUID_DEVCLASS_DISPLAY, HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_Driver, DEVPKEY_Device_DriverDate, DEVPKEY_Device_DriverVersion,
    DEVPKEY_Device_HardwareIds, DEVPKEY_Device_LocationInfo, DEVPROP_TYPE_FILETIME, DEVPROP_TYPE_STRING,
    DEVPROP_TYPE_STRING_LIST, DEVPROPTYPE,
};
use windows::Win32::Foundation::{DEVPROPKEY, LUID};
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_12_1,
    D3D_FEATURE_LEVEL_12_2,
};
use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
    PDH_HQUERY, PDH_MORE_DATA,
};
use winreg::enums::{HKEY_LOCAL_MACHINE, REG_BINARY, REG_DWORD, REG_QWORD, REG_SZ};
use winreg::RegKey;

use crate::GpuInfo;

struct Adapter {
    luid: u64,
    name: String,
    dxgi_dedicated: u64,
    shared_total: u64,
    directx_version: String,
    vendor_id: u32,
    device_id: u32,
}

/// PnP details for one display device, matched to a DXGI adapter when sampling.
struct DeviceDetails {
    description: String,
    vendor_id: Option<u32>,
    device_id: Option<u32>,
    driver_version: String,
    driver_date: String,
    location: String,
    /// Installed dedicated VRAM from the driver's registry key, including hardware-reserved memory.
    installed_memory: Option<u64>,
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
    devices: Vec<DeviceDetails>,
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
            devices: enumerate_devices(),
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

    /// Current utilization, memory and static details for each hardware adapter, in DXGI order.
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
        let active: Vec<&Adapter> =
            self.adapters.iter().filter(|adapter| reported_luids.contains(&adapter.luid)).collect();
        if active.is_empty() {
            return Vec::new();
        }

        // Match each active adapter to its PnP device details. Matching happens only after the
        // counter filter so duplicate DXGI adapters can't steal the real GPU's device entry.
        let mut device_used = vec![false; self.devices.len()];
        let details: Vec<Option<&DeviceDetails>> = active
            .iter()
            .map(|adapter| {
                self.devices.iter().enumerate().find_map(|(i, device)| {
                    if device_used[i] || !device_matches(device, adapter) {
                        return None;
                    }
                    device_used[i] = true;
                    Some(device)
                })
            })
            .collect();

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

        active
            .iter()
            .zip(details)
            .map(|(adapter, device)| {
                let utilization = max_utilization.get(&adapter.luid).copied().unwrap_or(0.0).clamp(0.0, 100.0);
                let installed_total = device
                    .and_then(|d| d.installed_memory)
                    // Ignore bogus values (e.g. a 32-bit legacy cap) smaller than DXGI's report.
                    .filter(|&total| total >= adapter.dxgi_dedicated);
                let memory_total = installed_total.unwrap_or(adapter.dxgi_dedicated);
                let reserved_memory = installed_total.map_or(0, |total| total - adapter.dxgi_dedicated);
                let memory_used = bytes(dedicated_used.get(&adapter.luid).copied().unwrap_or(0.0));
                let shared_memory_used = bytes(shared_used.get(&adapter.luid).copied().unwrap_or(0.0));
                let shared_memory_total = if adapter.shared_total > 0 {
                    adapter.shared_total
                } else {
                    fallback_shared
                };
                GpuInfo {
                    name: adapter.name.clone(),
                    utilization: utilization as f32,
                    memory_used: memory_used.min(memory_total),
                    memory_total,
                    reserved_memory,
                    shared_memory_used: shared_memory_used.min(shared_memory_total),
                    shared_memory_total,
                    driver_version: device.map(|d| d.driver_version.clone()).unwrap_or_default(),
                    driver_date: device.map(|d| d.driver_date.clone()).unwrap_or_default(),
                    directx_version: adapter.directx_version.clone(),
                    location: device.map(|d| d.location.clone()).unwrap_or_default(),
                    temperature_c: adapter_temperature(adapter.luid),
                }
            })
            .collect()
    }
}

fn device_matches(device: &DeviceDetails, adapter: &Adapter) -> bool {
    device.description.eq_ignore_ascii_case(&adapter.name)
        || (device.vendor_id == Some(adapter.vendor_id) && device.device_id == Some(adapter.device_id))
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
    let words = (size as usize).div_ceil(size_of::<u64>());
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
    let items =
        unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), count as usize) };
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
    // Probing Direct3D feature levels spins up the driver (~200 ms), and virtual display setups
    // can enumerate the same physical GPU several times; probe each model once.
    let mut directx_versions: HashMap<(u32, u32), String> = HashMap::new();
    // SAFETY: standard DXGI/D3D12 calls; every returned result is checked before use.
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
            let dxgi_dedicated = desc.DedicatedVideoMemory as u64;
            if dxgi_dedicated == 0 {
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
                dxgi_dedicated,
                shared_total: desc.SharedSystemMemory as u64,
                directx_version: directx_versions
                    .entry((desc.VendorId, desc.DeviceId))
                    .or_insert_with(|| detect_directx_version(&adapter))
                    .clone(),
                vendor_id: desc.VendorId,
                device_id: desc.DeviceId,
            });
        }
    }
    adapters
}

/// Highest Direct3D 12 feature level the adapter supports, formatted like Task Manager.
fn detect_directx_version(adapter: &IDXGIAdapter1) -> String {
    let levels = [
        (D3D_FEATURE_LEVEL_12_2, "12.2"),
        (D3D_FEATURE_LEVEL_12_1, "12.1"),
        (D3D_FEATURE_LEVEL_12_0, "12.0"),
        (D3D_FEATURE_LEVEL_11_1, "11.1"),
        (D3D_FEATURE_LEVEL_11_0, "11.0"),
    ];
    for (level, label) in levels {
        // SAFETY: probing only; a null output pointer validates the feature level without
        // creating a device.
        let supported = unsafe { D3D12CreateDevice(adapter, level, ptr::null_mut::<Option<ID3D12Device>>()) };
        if supported.is_ok() {
            return format!("12 (FL {label})");
        }
    }
    "11".to_string()
}

/// Enumerates present display devices via SetupAPI to get driver, location and VRAM totals.
fn enumerate_devices() -> Vec<DeviceDetails> {
    let mut devices = Vec::new();
    // SAFETY: the returned device info set is destroyed with SetupDiDestroyDeviceInfoList below.
    let Ok(set) =
        (unsafe { SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_DISPLAY), PCWSTR::null(), None, DIGCF_PRESENT) })
    else {
        return devices;
    };
    let mut index = 0u32;
    loop {
        let mut info = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        // SAFETY: `set` is a valid device info set and `info` is initialized with its size.
        if unsafe { SetupDiEnumDeviceInfo(set, index, &mut info) }.is_err() {
            break;
        }
        index += 1;
        // SAFETY: property reads below only use the valid `set`/`info` pair.
        let Some(description) = device_string(set, &info, &DEVPKEY_Device_DeviceDesc) else {
            continue;
        };
        let driver_version = device_string(set, &info, &DEVPKEY_Device_DriverVersion).unwrap_or_default();
        let driver_date =
            device_filetime(set, &info, &DEVPKEY_Device_DriverDate).map(format_filetime).unwrap_or_default();
        let location = device_string(set, &info, &DEVPKEY_Device_LocationInfo).unwrap_or_default();
        let hardware_ids = device_string_list(set, &info, &DEVPKEY_Device_HardwareIds);
        let (vendor_id, device_id) = match pci_ids(&hardware_ids) {
            Some((vendor, device)) => (Some(vendor), Some(device)),
            None => (None, None),
        };
        let installed_memory = device_string(set, &info, &DEVPKEY_Device_Driver)
            .and_then(|driver_key| installed_memory_total(&driver_key));
        devices.push(DeviceDetails {
            description,
            vendor_id,
            device_id,
            driver_version,
            driver_date,
            location,
            installed_memory,
        });
    }
    // SAFETY: `set` came from SetupDiGetClassDevsW and is destroyed exactly once.
    let _ = unsafe { SetupDiDestroyDeviceInfoList(set) };
    devices
}

/// Reads PnP property `key` from a device as raw bytes and type.
fn device_property(set: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<(DEVPROPTYPE, Vec<u8>)> {
    let mut kind = DEVPROPTYPE::default();
    let mut size = 0u32;
    // SAFETY: a null buffer asks SetupAPI for the required byte count.
    let _ = unsafe {
        SetupDiGetDevicePropertyW(set, info, key as *const DEVPROPKEY, &mut kind, None, Some(&mut size), 0)
    };
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: `buffer` is sized from the first call; SetupAPI writes at most `size` bytes.
    unsafe {
        SetupDiGetDevicePropertyW(
            set,
            info,
            key as *const DEVPROPKEY,
            &mut kind,
            Some(&mut buffer),
            Some(&mut size),
            0,
        )
    }
    .ok()?;
    buffer.truncate(size as usize);
    Some((kind, buffer))
}

fn device_string(set: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
    let (kind, bytes) = device_property(set, info, key)?;
    (kind == DEVPROP_TYPE_STRING).then(|| utf16_string(&bytes)).flatten()
}

fn device_string_list(set: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Vec<String> {
    let Some((kind, bytes)) = device_property(set, info, key) else {
        return Vec::new();
    };
    if kind != DEVPROP_TYPE_STRING_LIST {
        return Vec::new();
    }
    utf16_string_list(&bytes)
}

fn device_filetime(set: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<u64> {
    let (kind, bytes) = device_property(set, info, key)?;
    if kind != DEVPROP_TYPE_FILETIME || bytes.len() < 8 {
        return None;
    }
    Some(u64::from_le_bytes(bytes[..8].try_into().ok()?))
}

fn utf16_string(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 {
        return None;
    }
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..len]).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn utf16_string_list(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    units
        .split(|&c| c == 0)
        .filter(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Pulls the PCI vendor and device IDs out of hardware IDs like `PCI\VEN_10DE&DEV_2216&...`.
fn pci_ids(ids: &[String]) -> Option<(u32, u32)> {
    ids.iter().find_map(|id| {
        let upper = id.to_ascii_uppercase();
        let ven = upper.split("VEN_").nth(1)?.split(['&', '\\']).next()?;
        let dev = upper.split("DEV_").nth(1)?.split(['&', '\\']).next()?;
        Some((u32::from_str_radix(ven, 16).ok()?, u32::from_str_radix(dev, 16).ok()?))
    })
}

/// Installed dedicated VRAM from the driver key's `HardwareInformation.qwMemorySize`.
fn installed_memory_total(driver_key: &str) -> Option<u64> {
    let path = format!(r"SYSTEM\CurrentControlSet\Control\Class\{driver_key}");
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(&path).ok()?;
    let raw = key.get_raw_value("HardwareInformation.qwMemorySize").ok()?;
    match raw.vtype {
        REG_QWORD if raw.bytes.len() == 8 => Some(u64::from_le_bytes(raw.bytes[..8].try_into().ok()?)),
        REG_DWORD if raw.bytes.len() == 4 => Some(u32::from_le_bytes(raw.bytes[..4].try_into().ok()?) as u64),
        REG_BINARY if raw.bytes.len() == 8 => Some(u64::from_le_bytes(raw.bytes[..8].try_into().ok()?)),
        REG_SZ => utf16_string(raw.bytes.as_ref()).and_then(|text| text.parse().ok()),
        _ => None,
    }
}

/// Converts a Windows FILETIME (100 ns since 1601-01-01 UTC) to a `YYYY-MM-DD` date.
fn format_filetime(filetime: u64) -> String {
    const SECS_TO_UNIX_EPOCH: u64 = 11_644_473_600;
    let secs = filetime / 10_000_000;
    if secs < SECS_TO_UNIX_EPOCH {
        return String::new();
    }
    let days = ((secs - SECS_TO_UNIX_EPOCH) / 86_400) as i64;
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}")
}

/// D3DKMT thunk layout for `KMTQAITYPE_ADAPTERPERFDATA` (starts with a physical adapter index,
/// unlike the driver-facing `DXGK_ADAPTER_PERFDATA`).
#[repr(C)]
#[derive(Default)]
struct AdapterPerfData {
    physical_adapter_index: u32,
    memory_frequency: u64,
    max_memory_frequency: u64,
    max_memory_frequency_oc: u64,
    memory_bandwidth: u64,
    pcie_bandwidth: u64,
    fan_rpm: u32,
    power: u32,
    temperature: u32,
    power_state_override: u8,
}

const _: () = assert!(size_of::<AdapterPerfData>() == 64);

/// Reads the adapter temperature in degrees Celsius from WDDM's adapter performance data.
fn adapter_temperature(luid: u64) -> Option<f32> {
    let mut open = D3DKMT_OPENADAPTERFROMLUID {
        AdapterLuid: LUID { LowPart: luid as u32, HighPart: (luid >> 32) as i32 },
        hAdapter: 0,
    };
    // SAFETY: `open` has the expected layout; the call only reads AdapterLuid and writes hAdapter.
    let status = unsafe { D3DKMTOpenAdapterFromLuid(&mut open) };
    if status.0 < 0 {
        return None;
    }
    let mut perf = AdapterPerfData::default();
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: open.hAdapter,
        Type: KMTQAITYPE_ADAPTERPERFDATA,
        pPrivateDriverData: (&mut perf as *mut AdapterPerfData).cast(),
        PrivateDriverDataSize: size_of::<AdapterPerfData>() as u32,
    };
    // SAFETY: `perf` is a correctly sized D3DKMT adapter performance buffer owned by this frame.
    let status = unsafe { D3DKMTQueryAdapterInfo(&mut query) };
    let close = D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter };
    // SAFETY: `open.hAdapter` was opened successfully and is closed exactly once here.
    let _ = unsafe { D3DKMTCloseAdapter(&close) };
    if status.0 < 0 {
        return None;
    }
    // Temperature is reported in tenths of a degree Celsius; 0 means the driver didn't report one.
    (perf.temperature > 0 && perf.temperature < 2000).then_some(perf.temperature as f32 / 10.0)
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
        assert_eq!(parse_luid("luid_0x00000000_0x00012d9c_phys_0"), Some((0x12d9c, "phys_0")));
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

    #[test]
    fn formats_driver_filetime_dates() {
        assert_eq!(format_filetime(134_402_976_000_000_000), "2026-11-28");
        assert_eq!(format_filetime(0), "");
    }

    #[test]
    fn parses_pci_hardware_ids() {
        let ids = vec![
            r"PCI\VEN_10DE&DEV_2216&SUBSYS_88221043&REV_A1".to_string(),
            r"PCI\VEN_10DE&DEV_2216".to_string(),
        ];
        assert_eq!(pci_ids(&ids), Some((0x10de, 0x2216)));
        assert_eq!(pci_ids(&[r"ROOT\DISPLAY\0000".to_string()]), None);
    }

    #[test]
    fn decodes_utf16_property_strings() {
        let bytes: Vec<u8> = "显卡"
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        assert_eq!(utf16_string(&bytes).as_deref(), Some("显卡"));
        let list: Vec<u8> = "a"
            .encode_utf16()
            .chain([0])
            .chain("bc".encode_utf16())
            .chain([0, 0])
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        assert_eq!(utf16_string_list(&list), vec!["a".to_string(), "bc".to_string()]);
    }
}