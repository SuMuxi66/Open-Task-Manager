//! Windows hardware details for the CPU and memory pages: threads and handles, base clock,
//! sockets, virtualization support, processor caches, and SMBIOS memory module details.
//!
//! The dynamic numbers come from `GetPerformanceInfo` (system commit/pool/handle/thread totals)
//! and PDH `\Memory\*` counters (standby + modified page lists for Task Manager's "Cached").
//! Static hardware facts come from `GetLogicalProcessorInformationEx`, CPUID, and the SMBIOS
//! table returned by `GetSystemFirmwareTable`, so they work across vendors without WMI.

use std::mem::size_of;
use std::ptr;

use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetPhysicallyInstalledSystemMemory, GetSystemFirmwareTable,
    RelationCache, RelationProcessorPackage, LOGICAL_PROCESSOR_RELATIONSHIP,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX, RSMB,
};
use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA,
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

use crate::{CpuInfo, MemoryDetails};

const CACHED_COUNTERS: [&str; 4] = [
    r"\Memory\Standby Cache Core Bytes",
    r"\Memory\Standby Cache Normal Priority Bytes",
    r"\Memory\Standby Cache Reserve Bytes",
    r"\Memory\Modified Page List Bytes",
];

struct MemoryQuery {
    query: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
}

impl Drop for MemoryQuery {
    fn drop(&mut self) {
        if !self.query.is_null() {
            // SAFETY: the handle was returned by PdhOpenQueryW and is closed exactly once here.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

// SAFETY: the handles belong to the owning `Monitor`, which is guarded by a mutex, so only one
// thread uses the PDH query at a time.
unsafe impl Send for MemoryQuery {}

impl MemoryQuery {
    fn new() -> Self {
        let mut query: PDH_HQUERY = ptr::null_mut();
        let mut counters = Vec::new();
        // SAFETY: `query` is a valid out-pointer; each counter path is NUL-terminated and alive
        // for the call.
        unsafe {
            if PdhOpenQueryW(ptr::null(), 0, &mut query) != 0 {
                return Self { query, counters };
            }
            for path in CACHED_COUNTERS {
                let mut counter: PDH_HCOUNTER = ptr::null_mut();
                let path = wide(path);
                if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) == 0 && !counter.is_null() {
                    counters.push(counter);
                }
            }
            // Prime the query so the first sample already has data.
            PdhCollectQueryData(query);
        }
        Self { query, counters }
    }

    /// Standby (core + normal + reserve) plus modified page list bytes: Task Manager's "Cached".
    fn cached_bytes(&self) -> u64 {
        if self.query.is_null() || self.counters.len() < CACHED_COUNTERS.len() {
            return 0;
        }
        // SAFETY: `query` is an open PDH query and every counter belongs to it.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return 0;
        }
        let mut total = 0.0f64;
        for &counter in &self.counters {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            let mut value_type = 0u32;
            // SAFETY: `counter` is valid and `value` is a valid out-pointer for PDH_FMT_DOUBLE.
            let status = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, &mut value_type, &mut value) };
            if status != 0 || (value.CStatus != PDH_CSTATUS_VALID_DATA && value.CStatus != PDH_CSTATUS_NEW_DATA) {
                continue;
            }
            // SAFETY: PDH_FMT_DOUBLE was requested, so the double member is active.
            let bytes = unsafe { value.Anonymous.doubleValue };
            if bytes.is_finite() && bytes > 0.0 {
                total += bytes;
            }
        }
        total.round() as u64
    }
}

/// Wildcard PDH query for `\Processor(*)\% Privileged Time`: the `_Total` instance and one
/// instance per logical processor, which is what Task Manager overlays as "kernel time".
struct KernelQuery {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Drop for KernelQuery {
    fn drop(&mut self) {
        if !self.query.is_null() {
            // SAFETY: the handle was returned by PdhOpenQueryW and is closed exactly once here.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

// SAFETY: the handles belong to the owning `Monitor`, which is guarded by a mutex, so only one
// thread uses the PDH query at a time.
unsafe impl Send for KernelQuery {}

impl KernelQuery {
    fn new() -> Self {
        let mut query: PDH_HQUERY = ptr::null_mut();
        let mut counter: PDH_HCOUNTER = ptr::null_mut();
        // SAFETY: `query` and `counter` are valid out-pointers; the path is NUL-terminated and
        // alive for the call.
        unsafe {
            if PdhOpenQueryW(ptr::null(), 0, &mut query) == 0 {
                let path = wide(r"\Processor(*)\% Privileged Time");
                if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 || counter.is_null() {
                    counter = ptr::null_mut();
                }
                // Prime the query so the first sample already has a rate.
                PdhCollectQueryData(query);
            }
        }
        Self { query, counter }
    }

    /// Returns the system-wide kernel percentage and one value per logical processor.
    fn sample(&self, logical_cores: usize) -> (f64, Vec<f64>) {
        let mut per_core = vec![0.0; logical_cores];
        if self.query.is_null() || self.counter.is_null() {
            return (0.0, per_core);
        }
        // SAFETY: the query is open and the counter belongs to it.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return (0.0, per_core);
        }
        let mut size = 0u32;
        let mut count = 0u32;
        // SAFETY: a null buffer with zero size asks PDH for the required buffer size.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, ptr::null_mut())
        };
        if status != PDH_MORE_DATA || size == 0 || count == 0 {
            return (0.0, per_core);
        }
        // PDH_FMT_COUNTERVALUE_ITEM_W contains 16-byte-aligned pointers, so keep the buffer as
        // u64 words rather than bytes.
        let words = (size as usize).div_ceil(size_of::<u64>());
        let mut buffer = vec![0u64; words];
        // SAFETY: `buffer` is at least `size` bytes and `count`/`size` were reported by PDH.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                buffer.as_mut_ptr().cast(),
            )
        };
        if status != 0 || count == 0 {
            return (0.0, per_core);
        }
        let mut total = 0.0;
        // SAFETY: PDH filled `count` items into `buffer`.
        let items = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<windows_sys::Win32::System::Performance::PDH_FMT_COUNTERVALUE_ITEM_W>(),
                count as usize,
            )
        };
        for item in items {
            if item.FmtValue.CStatus != PDH_CSTATUS_VALID_DATA && item.FmtValue.CStatus != PDH_CSTATUS_NEW_DATA {
                continue;
            }
            // SAFETY: PDH_FMT_DOUBLE was requested, so the double member is active.
            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
            if !value.is_finite() {
                continue;
            }
            let value = value.clamp(0.0, 100.0);
            // PDH instance names are NUL-terminated wide strings.
            let name = wide_ptr_to_string(item.szName);
            if name.eq_ignore_ascii_case("_total") {
                total = value;
            } else if let Ok(index) = name.parse::<usize>() {
                if let Some(slot) = per_core.get_mut(index) {
                    *slot = value;
                }
            }
        }
        (total, per_core)
    }
}

/// Static hardware facts plus the reusable PDH queries for cached memory and kernel time.
pub struct SystemDetails {
    base_frequency_mhz: u64,
    sockets: u32,
    virtualization: bool,
    hypervisor: bool,
    l1_cache_bytes: u64,
    l2_cache_bytes: u64,
    l3_cache_bytes: u64,
    installed_memory: u64,
    memory_speed_mts: u32,
    memory_slots_used: u32,
    memory_slots_total: u32,
    memory_form_factor: String,
    memory_query: MemoryQuery,
    kernel_query: KernelQuery,
}

/// Per-snapshot values collected alongside the static hardware facts.
pub struct Counters {
    pub threads: u32,
    pub handles: u32,
    pub memory: MemoryDetails,
    /// System-wide kernel (privileged) CPU percentage, 0-100.
    pub cpu_kernel_percent: f64,
    /// Kernel percentage per logical processor, 0-100, in CPU order.
    pub cpu_kernel_cores: Vec<f64>,
}

impl SystemDetails {
    pub fn new() -> Self {
        let (sockets, l1, l2, l3) = logical_processor_details();
        let modules = smbios_memory();
        let installed_memory = modules
            .as_ref()
            .map(|m| m.installed)
            .filter(|&bytes| bytes > 0)
            .unwrap_or_else(physically_installed_memory);
        let memory_speed_mts = modules.as_ref().map(|m| m.speed_mts).unwrap_or(0);
        let memory_slots_used = modules.as_ref().map(|m| m.slots_used).unwrap_or(0);
        let memory_slots_total = modules.as_ref().map(|m| m.slots_total).unwrap_or(0);
        let memory_form_factor = modules.map(|m| m.form_factor).unwrap_or_default();
        let hypervisor = hypervisor_present();
        Self {
            base_frequency_mhz: base_frequency_mhz(),
            sockets,
            // With a hypervisor running (VBS / Hyper-V), firmware virtualization flags are
            // masked from user mode, but virtualization is clearly enabled.
            virtualization: virtualization_firmware_enabled() || hypervisor,
            hypervisor,
            l1_cache_bytes: l1,
            l2_cache_bytes: l2,
            l3_cache_bytes: l3,
            installed_memory,
            memory_speed_mts,
            memory_slots_used,
            memory_slots_total,
            memory_form_factor,
            memory_query: MemoryQuery::new(),
            kernel_query: KernelQuery::new(),
        }
    }

    pub fn apply_cpu_details(&self, cpu: &mut CpuInfo, threads: u32, handles: u32) {
        cpu.threads = threads;
        cpu.handles = handles;
        cpu.base_frequency_mhz = self.base_frequency_mhz;
        cpu.sockets = self.sockets;
        cpu.virtualization = self.virtualization;
        cpu.hypervisor = self.hypervisor;
        cpu.l1_cache_bytes = self.l1_cache_bytes;
        cpu.l2_cache_bytes = self.l2_cache_bytes;
        cpu.l3_cache_bytes = self.l3_cache_bytes;
    }

    pub fn sample(&self, system_memory: u64, logical_cores: usize) -> Counters {
        let (cpu_kernel_percent, cpu_kernel_cores) = self.kernel_query.sample(logical_cores);
        let mut perf = PERFORMANCE_INFORMATION {
            cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
            ..Default::default()
        };
        // SAFETY: `perf.cb` is initialized to the struct size as required by GetPerformanceInfo.
        let perf_ok = unsafe { GetPerformanceInfo(&mut perf, perf.cb) }.is_ok();
        let page_size = if perf.PageSize > 0 { perf.PageSize as u64 } else { 4096 };
        let pages = |pages: usize| -> u64 { pages as u64 * page_size };
        let (threads, handles, committed, commit_limit, paged_pool, nonpaged_pool) = if perf_ok {
            (
                perf.ThreadCount,
                perf.HandleCount,
                pages(perf.CommitTotal),
                pages(perf.CommitLimit),
                pages(perf.KernelPaged),
                pages(perf.KernelNonpaged),
            )
        } else {
            (0, 0, 0, 0, 0, 0)
        };
        let reserved = self.installed_memory.saturating_sub(system_memory);
        Counters {
            threads,
            handles,
            memory: MemoryDetails {
                committed,
                commit_limit,
                cached: self.memory_query.cached_bytes(),
                paged_pool,
                nonpaged_pool,
                installed: self.installed_memory,
                reserved,
                speed_mts: self.memory_speed_mts,
                slots_used: self.memory_slots_used,
                slots_total: self.memory_slots_total,
                form_factor: self.memory_form_factor.clone(),
            },
            cpu_kernel_percent,
            cpu_kernel_cores,
        }
    }
}

/// Nominal processor speed in MHz that Windows reports for the package.
fn base_frequency_mhz() -> u64 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|key| key.get_value::<u32, _>("~MHz"))
        .map(u64::from)
        .unwrap_or(0)
}

fn virtualization_firmware_enabled() -> bool {
    // SAFETY: IsProcessorFeaturePresent takes a plain enum and touches no pointers.
    unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED).as_bool() }
}

/// CPUID leaf 1, ECX bit 31 is set when a hypervisor is present.
fn hypervisor_present() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        // CPUID leaf 1 exists on every x86_64 processor.
        (std::arch::x86_64::__cpuid(1).ecx & (1 << 31)) != 0
    }
    #[cfg(target_arch = "x86")]
    {
        // CPUID leaf 1 exists on every x86 processor.
        (std::arch::x86::__cpuid(1).ecx & (1 << 31)) != 0
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "x86")))]
    {
        false
    }
}

/// Physical packages (sockets) and total L1/L2/L3 cache sizes.
fn logical_processor_details() -> (u32, u64, u64, u64) {
    let mut sockets = 0u32;
    let mut caches = [0u64; 3];
    if let Some((buffer, length)) = lpi_buffer(RelationProcessorPackage) {
        for_each_lpi(&buffer, length, |info| {
            if info.Relationship == RelationProcessorPackage {
                sockets += 1;
            }
        });
    }
    if let Some((buffer, length)) = lpi_buffer(RelationCache) {
        for_each_lpi(&buffer, length, |info| {
            if info.Relationship == RelationCache {
                // SAFETY: RelationCache means the Cache member of the union is active.
                let cache = unsafe { info.Anonymous.Cache };
                let level = cache.Level as usize;
                if (1..=3).contains(&level) {
                    caches[level - 1] = caches[level - 1].saturating_add(cache.CacheSize as u64);
                }
            }
        });
    }
    (sockets, caches[0], caches[1], caches[2])
}

fn lpi_buffer(relationship: LOGICAL_PROCESSOR_RELATIONSHIP) -> Option<(Vec<u64>, u32)> {
    let mut length = 0u32;
    // SAFETY: a null buffer asks for the required byte length.
    let _ = unsafe { GetLogicalProcessorInformationEx(relationship, None, &mut length) };
    if length == 0 {
        return None;
    }
    // u64 storage keeps the buffer aligned for the returned structures; the extra padding lets
    // `for_each_lpi` read the fixed-size header of the final (possibly smaller) entry safely.
    let padded = length as usize + size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
    let mut buffer = vec![0u64; padded.div_ceil(size_of::<u64>())];
    // SAFETY: `buffer` is at least `length` bytes and aligned for the structures.
    unsafe { GetLogicalProcessorInformationEx(relationship, Some(buffer.as_mut_ptr().cast()), &mut length) }.ok()?;
    Some((buffer, length))
}

fn for_each_lpi<F: FnMut(SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)>(buffer: &[u64], length: u32, mut f: F) {
    let base = buffer.as_ptr().cast::<u8>();
    let total = length as usize;
    let mut offset = 0usize;
    while offset + 8 <= total {
        // SAFETY: the header is copied from within the buffer; `Size` is the second u32.
        let size = unsafe { ptr::read_unaligned(base.add(offset).cast::<u32>().add(1)) } as usize;
        if size < 8 || offset + size > total {
            break;
        }
        // SAFETY: the buffer has extra padding for the full fixed-size header, and `offset + size`
        // stays within the buffer.
        let info = unsafe { ptr::read_unaligned(base.add(offset).cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()) };
        f(info);
        offset += size;
    }
}

#[derive(Default)]
struct MemoryModules {
    installed: u64,
    speed_mts: u32,
    slots_used: u32,
    slots_total: u32,
    form_factor: String,
}

/// Parses populated DIMMs out of the raw SMBIOS table (Type 17 Memory Device structures).
fn smbios_memory() -> Option<MemoryModules> {
    // SAFETY: a null buffer asks for the required firmware table size.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
    if size < 8 {
        return None;
    }
    let mut raw = vec![0u8; size as usize];
    // SAFETY: `raw` is sized from the previous call.
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut raw)) } as usize;
    if written < 8 {
        return None;
    }
    let table_len = u32::from_le_bytes(raw[4..8].try_into().ok()?) as usize;
    let table_end = (8 + table_len).min(written);
    let mut offset = 8usize;
    let mut modules = MemoryModules::default();
    let mut found = false;
    while offset + 4 <= table_end {
        let structure_type = raw[offset];
        let length = raw[offset + 1] as usize;
        if length < 4 || offset + length > table_end {
            break;
        }
        if structure_type == 127 {
            break;
        }
        if structure_type == 17 {
            found = true;
            modules.slots_total += 1;
            let data = &raw[offset..offset + length];
            let field16 = |o: usize| -> u16 {
                if o + 1 < data.len() {
                    u16::from_le_bytes([data[o], data[o + 1]])
                } else {
                    0
                }
            };
            let size_code = field16(0x0C);
            let extended = if data.len() >= 0x20 {
                u32::from_le_bytes([data[0x1C], data[0x1D], data[0x1E], data[0x1F]])
            } else {
                0
            };
            let size_mb = memory_size_mb(size_code, extended);
            if size_mb > 0 {
                modules.slots_used += 1;
                modules.installed = modules.installed.saturating_add(size_mb.saturating_mul(1024 * 1024));
                let configured = field16(0x20);
                let rated = field16(0x15);
                let speed = if configured != 0 && configured != 0xFFFF { configured } else { rated };
                if modules.speed_mts == 0 && speed != 0 && speed != 0xFFFF {
                    modules.speed_mts = speed as u32;
                }
                if modules.form_factor.is_empty() && data.len() > 0x0E {
                    modules.form_factor = form_factor_name(data[0x0E]).to_string();
                }
            }
        }
        // Skip the string set: each string is NUL-terminated and the set ends with an extra NUL.
        let mut p = offset + length;
        let had_string = p < table_end && raw[p] != 0;
        while p < table_end && raw[p] != 0 {
            while p < table_end && raw[p] != 0 {
                p += 1;
            }
            p += 1;
        }
        offset = if had_string { p + 1 } else { p + 2 };
    }
    (found && modules.slots_total > 0).then_some(modules)
}

/// Converts an SMBIOS Type 17 Size field (or its Extended Size) to megabytes.
fn memory_size_mb(size_code: u16, extended_mb: u32) -> u64 {
    match size_code {
        0 | 0xFFFF => 0,
        0x7FFF => extended_mb as u64,
        // Bit 15 set means the size is in KB; otherwise it is in MB.
        code if code & 0x8000 != 0 => u64::from(code & 0x7FFF).div_ceil(1024),
        code => u64::from(code),
    }
}

fn form_factor_name(code: u8) -> &'static str {
    match code {
        0x03 => "SIMM",
        0x04 => "SIP",
        0x05 => "Chip",
        0x06 => "DIP",
        0x07 => "ZIP",
        0x08 => "Proprietary Card",
        0x09 => "DIMM",
        0x0A => "TSOP",
        0x0B => "Row of chips",
        0x0C => "RIMM",
        0x0D => "SODIMM",
        0x0E => "SRIMM",
        0x0F => "FB-DIMM",
        0x10 => "Die",
        _ => "",
    }
}

/// Fallback for when SMBIOS can't be read: Windows' own installed-memory total.
fn physically_installed_memory() -> u64 {
    let mut kilobytes = 0u64;
    // SAFETY: `kilobytes` is a valid out-pointer.
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kilobytes) }.is_ok() {
        kilobytes.saturating_mul(1024)
    } else {
        0
    }
}

/// Reads a NUL-terminated UTF-16 string returned by Windows.
fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the caller guarantees `ptr` points to a NUL-terminated wide string.
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: the loop found the terminator within `len` elements.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_smbios_memory_sizes() {
        assert_eq!(memory_size_mb(0, 0), 0);
        assert_eq!(memory_size_mb(16384, 0), 16384);
        assert_eq!(memory_size_mb(0x4000, 0), 16384);
        assert_eq!(memory_size_mb(0x7FFF, 32768), 32768);
        assert_eq!(memory_size_mb(0xFFFF, 0), 0);
        assert_eq!(memory_size_mb(0x8000 | 2048, 0), 2);
    }

    #[test]
    fn names_smbios_form_factors() {
        assert_eq!(form_factor_name(0x09), "DIMM");
        assert_eq!(form_factor_name(0x0D), "SODIMM");
        assert_eq!(form_factor_name(0x0F), "FB-DIMM");
        assert_eq!(form_factor_name(0x02), "");
    }
}