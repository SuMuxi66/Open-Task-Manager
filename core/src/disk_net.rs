//! Windows details for the disk and network performance pages.
//!
//! Disks: model, bus type, system-disk/page-file flags, and the same PDH `\PhysicalDisk(*)`
//! counters Windows Task Manager uses for active time, response time and read/write rates.
//! Network adapters: friendly name, description, IPv4/IPv6 addresses (IP Helper), and Wi-Fi
//! SSID, radio type and signal quality (Native Wifi API). Hyper-V/WSL and other virtual adapters
//! are hidden when a real connected adapter exists, matching Task Manager's perf tile list.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::NetworkManagement::WiFi::{
    wlan_interface_state_connected, wlan_intf_opcode_current_connection, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO,
    WLAN_OPCODE_VALUE_TYPE,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, StorageDeviceProperty, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY,
};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
    PDH_HQUERY, PDH_MORE_DATA,
};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

use crate::{DiskInfo, NetworkInterface};

const IF_TYPE_ETHERNET_CSMACD: u32 = 6;
const IF_TYPE_IEEE80211: u32 = 71;

// STORAGE_BUS_TYPE values from winioctl.h.
const BUS_TYPE_SCSI: i32 = 1;
const BUS_TYPE_ATA: i32 = 3;
const BUS_TYPE_FIBRE: i32 = 6;
const BUS_TYPE_USB: i32 = 7;
const BUS_TYPE_RAID: i32 = 8;
const BUS_TYPE_ISCSI: i32 = 9;
const BUS_TYPE_SAS: i32 = 10;
const BUS_TYPE_SATA: i32 = 11;
const BUS_TYPE_MMC: i32 = 13;
const BUS_TYPE_SPACES: i32 = 16;
const BUS_TYPE_NVME: i32 = 17;
const BUS_TYPE_UFS: i32 = 19;

// DOT11_PHY_TYPE values from wlanapi.h.
const DOT11_PHY_TYPE_FHSS: i32 = 1;
const DOT11_PHY_TYPE_DSSS: i32 = 2;
const DOT11_PHY_TYPE_IRBASEBAND: i32 = 3;
const DOT11_PHY_TYPE_OFDM: i32 = 4;
const DOT11_PHY_TYPE_HRDSSS: i32 = 5;
const DOT11_PHY_TYPE_ERP: i32 = 6;
const DOT11_PHY_TYPE_HT: i32 = 7;
const DOT11_PHY_TYPE_VHT: i32 = 8;
const DOT11_PHY_TYPE_DMG: i32 = 9;
const DOT11_PHY_TYPE_HE: i32 = 10;
const DOT11_PHY_TYPE_EHT: i32 = 11;

#[derive(Default)]
struct DiskMeta {
    model: String,
    bus_type: String,
    is_system: bool,
    has_page_file: bool,
}

struct AdapterInfo {
    friendly_name: String,
    description: String,
    if_type: u32,
    is_up: bool,
    ipv4: String,
    ipv6: String,
}

struct WifiInfo {
    ssid: String,
    radio_type: String,
    signal_percent: u32,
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
// mutex, so only one thread uses the counter handles at a time.
unsafe impl Send for Query {}

pub struct DiskNetMonitor {
    query: Query,
    disk_time: PDH_HCOUNTER,
    disk_read: PDH_HCOUNTER,
    disk_write: PDH_HCOUNTER,
    disk_xfer: PDH_HCOUNTER,
    disk_meta: HashMap<String, DiskMeta>,
    system_drive: Option<char>,
    page_file_drives: Vec<char>,
}

// SAFETY: raw PDH counter handles belong to `query` and are only used while the owning `Monitor`
// is locked, which serializes access just like `Query`.
unsafe impl Send for DiskNetMonitor {}

impl DiskNetMonitor {
    pub fn new() -> Self {
        let mut query: PDH_HQUERY = ptr::null_mut();
        let mut monitor = Self {
            query: Query(ptr::null_mut()),
            disk_time: ptr::null_mut(),
            disk_read: ptr::null_mut(),
            disk_write: ptr::null_mut(),
            disk_xfer: ptr::null_mut(),
            disk_meta: HashMap::new(),
            system_drive: system_drive(),
            page_file_drives: Vec::new(),
        };
        monitor.page_file_drives = page_file_drives(monitor.system_drive);
        // SAFETY: `query` is a valid out-pointer and is handed to `monitor.query` immediately.
        if unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) } == 0 {
            monitor.query = Query(query);
            monitor.disk_time = add_counter(query, r"\PhysicalDisk(*)\% Disk Time");
            monitor.disk_read = add_counter(query, r"\PhysicalDisk(*)\Disk Read Bytes/sec");
            monitor.disk_write = add_counter(query, r"\PhysicalDisk(*)\Disk Write Bytes/sec");
            monitor.disk_xfer = add_counter(query, r"\PhysicalDisk(*)\Avg. Disk sec/Transfer");
            // SAFETY: the query is open and all counters belong to it.
            unsafe { PdhCollectQueryData(query) };
        }
        monitor
    }

    /// Fills the disk and network detail fields on the snapshot's raw sysinfo lists.
    pub fn apply(&mut self, disks: &mut [DiskInfo], interfaces: &mut Vec<NetworkInterface>) {
        self.apply_disks(disks);
        if let Some(filtered) = enrich_networks(interfaces) {
            *interfaces = filtered;
        }
    }

    fn apply_disks(&mut self, disks: &mut [DiskInfo]) {
        let mut time = HashMap::new();
        let mut read = HashMap::new();
        let mut write = HashMap::new();
        let mut xfer = HashMap::new();
        if !self.query.0.is_null() {
            // SAFETY: the query and its counters are owned by this monitor.
            unsafe { PdhCollectQueryData(self.query.0) };
            time = instance_map(self.disk_time);
            read = instance_map(self.disk_read);
            write = instance_map(self.disk_write);
            xfer = instance_map(self.disk_xfer);
        }

        for disk in disks {
            let key = disk.mount_point.to_ascii_lowercase();
            if !self.disk_meta.contains_key(&key) {
                let meta = disk_meta(&disk.mount_point, self.system_drive, &self.page_file_drives);
                self.disk_meta.insert(key.clone(), meta);
            }
            if let Some(meta) = self.disk_meta.get(&key) {
                disk.model = meta.model.clone();
                disk.bus_type = meta.bus_type.clone();
                disk.is_system = meta.is_system;
                disk.has_page_file = meta.has_page_file;
            }
            let Some(letter) = drive_letter(&disk.mount_point) else {
                continue;
            };
            let drive = format!("{}:", letter.to_ascii_lowercase());
            if let Some(value) = lookup_instance(&time, &drive) {
                disk.active_percent = value.clamp(0.0, 100.0);
            }
            if let Some(value) = lookup_instance(&read, &drive) {
                disk.read_bytes_per_sec = value.max(0.0);
            }
            if let Some(value) = lookup_instance(&write, &drive) {
                disk.write_bytes_per_sec = value.max(0.0);
            }
            if let Some(value) = lookup_instance(&xfer, &drive) {
                disk.response_time_ms = (value * 1000.0).max(0.0);
            }
        }
    }
}

/// Adds real connected physical adapters (Wi-Fi/Ethernet) with their static and Wi-Fi details.
/// Returns `None` when no physical adapter could be identified, so non-Windows-like/edge setups
/// keep the raw sysinfo list.
fn enrich_networks(interfaces: &[NetworkInterface]) -> Option<Vec<NetworkInterface>> {
    let adapters = adapter_infos();
    if adapters.is_empty() {
        return None;
    }
    let wifi = wifi_connections();

    let mut enriched = interfaces
        .iter()
        .map(|raw| {
            let info = adapters
                .iter()
                .find(|a| a.friendly_name.eq_ignore_ascii_case(&raw.name))
                .or_else(|| adapters.iter().find(|a| a.friendly_name.eq_ignore_ascii_case(&raw.adapter_name)));
            match info {
                Some(info) => {
                    let is_wifi = info.if_type == IF_TYPE_IEEE80211
                        || wifi.iter().any(|(desc, _)| desc.eq_ignore_ascii_case(&info.description));
                    let connection = wifi
                        .iter()
                        .find(|(desc, _)| desc.eq_ignore_ascii_case(&info.description))
                        .map(|(_, w)| w);
                    NetworkInterface {
                        name: raw.name.clone(),
                        description: info.description.clone(),
                        adapter_name: info.friendly_name.clone(),
                        is_wifi,
                        is_up: info.is_up,
                        connection_type: if let Some(w) = connection {
                            w.radio_type.clone()
                        } else if info.if_type == IF_TYPE_ETHERNET_CSMACD || info.if_type == 117 {
                            "Ethernet".to_string()
                        } else {
                            String::new()
                        },
                        ssid: connection.map(|w| w.ssid.clone()).unwrap_or_default(),
                        ipv4: info.ipv4.clone(),
                        ipv6: info.ipv6.clone(),
                        signal_percent: connection.map(|w| w.signal_percent),
                        rx_bytes_per_sec: raw.rx_bytes_per_sec,
                        tx_bytes_per_sec: raw.tx_bytes_per_sec,
                    }
                }
                None => raw.clone(),
            }
        })
        .collect::<Vec<_>>();

    let physical_active: Vec<NetworkInterface> = enriched
        .iter()
        .filter(|n| {
            n.is_up
                && !is_virtual_description(&n.description)
                && (n.is_wifi || n.connection_type == "Ethernet")
        })
        .cloned()
        .collect();
    if !physical_active.is_empty() {
        enriched = physical_active;
    }
    Some(enriched)
}

fn is_virtual_description(description: &str) -> bool {
    let lower = description.to_ascii_lowercase();
    [
        "hyper-v",
        "virtual",
        "vmware",
        "virtualbox",
        "wsl",
        "loopback",
        "pseudo",
        "teredo",
        "tunnel",
        "tap-",
        "wireguard",
        "openvpn",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn adapter_infos() -> Vec<AdapterInfo> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 0u32;
    // SAFETY: a null buffer asks for the required size; the return code is checked below.
    let first = unsafe {
        GetAdaptersAddresses(AF_UNSPEC as u32, flags, ptr::null(), ptr::null_mut(), &mut size)
    };
    if first != 111 || size == 0 {
        return Vec::new();
    }
    let words = (size as usize).div_ceil(size_of::<u64>());
    let mut buffer = vec![0u64; words];
    // SAFETY: the buffer is at least `size` bytes and aligned for IP_ADAPTER_ADDRESSES_LH.
    let status = unsafe {
        GetAdaptersAddresses(
            AF_UNSPEC as u32,
            flags,
            ptr::null(),
            buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
            &mut size,
        )
    };
    if status != 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut cursor = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: GetAdaptersAddresses filled the buffer with a linked list of valid adapters.
    unsafe {
        while !cursor.is_null() {
            let adapter = &*cursor;
            let friendly_name = if adapter.FriendlyName.is_null() {
                String::new()
            } else {
                wide_ptr_to_string(adapter.FriendlyName)
            };
            let description = if adapter.Description.is_null() {
                String::new()
            } else {
                wide_ptr_to_string(adapter.Description)
            };
            let mut ipv4 = String::new();
            let mut ipv6 = String::new();
            let mut addr = adapter.FirstUnicastAddress;
            while !addr.is_null() {
                let entry = &*addr;
                let sockaddr = entry.Address.lpSockaddr;
                if !sockaddr.is_null() && entry.Address.iSockaddrLength > 0 {
                    let family = (*sockaddr).sa_family;
                    if family == AF_INET && ipv4.is_empty() {
                        let sin = &*(sockaddr as *const SOCKADDR_IN);
                        let ip = Ipv4Addr::from(sin.sin_addr.S_un.S_addr.to_ne_bytes());
                        if !ip.is_loopback() && !ip.is_link_local() {
                            ipv4 = ip.to_string();
                        }
                    } else if family == AF_INET6 && ipv6.is_empty() {
                        let sin6 = &*(sockaddr as *const SOCKADDR_IN6);
                        let ip = Ipv6Addr::from(sin6.sin6_addr.u.Byte);
                        if !ip.is_loopback() {
                            ipv6 = ip.to_string();
                        }
                    }
                }
                addr = entry.Next;
            }
            out.push(AdapterInfo {
                friendly_name,
                description,
                if_type: adapter.IfType,
                is_up: adapter.OperStatus == IfOperStatusUp,
                ipv4,
                ipv6,
            });
            cursor = adapter.Next;
        }
    }
    out
}

fn wifi_connections() -> Vec<(String, WifiInfo)> {
    let mut out = Vec::new();
    let mut negotiated = 0u32;
    let mut handle: windows_sys::Win32::Foundation::HANDLE = ptr::null_mut();
    // SAFETY: valid out-pointers; WlanOpenHandle returns 0 on success.
    if unsafe { WlanOpenHandle(2, ptr::null(), &mut negotiated, &mut handle) } != 0 {
        return out;
    }
    let mut list_ptr: *mut windows_sys::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO_LIST = ptr::null_mut();
    // SAFETY: `handle` is an open WLAN client handle and `list_ptr` is a valid out-pointer.
    if unsafe { WlanEnumInterfaces(handle, ptr::null(), &mut list_ptr) } == 0 && !list_ptr.is_null() {
        // SAFETY: the list header is followed by `dwNumberOfItems` WLAN_INTERFACE_INFO entries.
        let infos = unsafe {
            let list = &*list_ptr;
            std::slice::from_raw_parts(
                ptr::addr_of!(list.InterfaceInfo) as *const WLAN_INTERFACE_INFO,
                list.dwNumberOfItems as usize,
            )
        };
        for info in infos {
            if info.isState != wlan_interface_state_connected {
                continue;
            }
            let mut size = 0u32;
            let mut data: *mut c_void = ptr::null_mut();
            let mut opcode_type: WLAN_OPCODE_VALUE_TYPE = 0;
            // SAFETY: `info.InterfaceGuid` belongs to the open handle; WlanQueryInterface allocates
            // `data` on success and it is released with WlanFreeMemory below.
            let status = unsafe {
                WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    ptr::null(),
                    &mut size,
                    &mut data,
                    &mut opcode_type,
                )
            };
            if status == 0 && !data.is_null() && (size as usize) >= size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                // SAFETY: `data` points to size bytes holding WLAN_CONNECTION_ATTRIBUTES.
                let attrs = unsafe { &*(data as *const WLAN_CONNECTION_ATTRIBUTES) };
                let assoc = &attrs.wlanAssociationAttributes;
                let len = (assoc.dot11Ssid.uSSIDLength as usize).min(32);
                let ssid = String::from_utf8_lossy(&assoc.dot11Ssid.ucSSID[..len]).trim().to_string();
                let radio_type = wifi_phy_name(assoc.dot11PhyType).to_string();
                out.push((
                    wide_array_to_string(&info.strInterfaceDescription),
                    WifiInfo {
                        ssid,
                        radio_type,
                        signal_percent: assoc.wlanSignalQuality.min(100),
                    },
                ));
            }
            if !data.is_null() {
                // SAFETY: WlanQueryInterface allocated `data` and WlanFreeMemory releases it.
                unsafe { WlanFreeMemory(data) };
            }
        }
        // SAFETY: WlanEnumInterfaces allocated `list_ptr` and WlanFreeMemory releases it.
        unsafe { WlanFreeMemory(list_ptr.cast()) };
    }
    // SAFETY: `handle` was opened by WlanOpenHandle.
    unsafe { WlanCloseHandle(handle, ptr::null()) };
    out
}

fn wifi_phy_name(phy: i32) -> &'static str {
    match phy {
        DOT11_PHY_TYPE_EHT => "802.11be",
        DOT11_PHY_TYPE_HE => "802.11ax",
        DOT11_PHY_TYPE_VHT => "802.11ac",
        DOT11_PHY_TYPE_HT => "802.11n",
        DOT11_PHY_TYPE_ERP => "802.11g",
        DOT11_PHY_TYPE_OFDM => "802.11a",
        DOT11_PHY_TYPE_HRDSSS | DOT11_PHY_TYPE_DSSS => "802.11b",
        DOT11_PHY_TYPE_FHSS => "802.11FHSS",
        DOT11_PHY_TYPE_IRBASEBAND => "802.11IR",
        DOT11_PHY_TYPE_DMG => "802.11ad",
        _ => "Wi-Fi",
    }
}

fn disk_meta(mount_point: &str, system_drive: Option<char>, page_file_drives: &[char]) -> DiskMeta {
    let Some(letter) = drive_letter(mount_point) else {
        return DiskMeta::default();
    };
    let is_system = system_drive == Some(letter);
    let has_page_file = page_file_drives.contains(&letter);
    let (model, bus_type) = query_storage_device(letter);
    DiskMeta {
        model,
        bus_type,
        is_system,
        has_page_file,
    }
}

fn drive_letter(mount_point: &str) -> Option<char> {
    let mut chars = mount_point.chars();
    let letter = chars.next()?;
    if letter.is_ascii_alphabetic() && chars.next() == Some(':') {
        Some(letter.to_ascii_uppercase())
    } else {
        None
    }
}

fn system_drive() -> Option<char> {
    let value = std::env::var("SystemDrive").ok()?;
    let letter = value.chars().next()?;
    letter.is_ascii_alphabetic().then(|| letter.to_ascii_uppercase())
}

fn page_file_drives(system_drive: Option<char>) -> Vec<char> {
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management")
    else {
        return Vec::new();
    };
    let Ok(raw) = key.get_raw_value("PagingFiles") else {
        return Vec::new();
    };
    parse_page_file_drives(&raw.bytes, system_drive)
}

fn query_storage_device(letter: char) -> (String, String) {
    let path = wide(&format!("\\\\.\\{letter}:"));
    // SAFETY: standard CreateFileW call with a NUL-terminated path and null security attributes.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return (String::new(), String::new());
    }
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut buffer = vec![0u8; 1024];
    let mut returned = 0u32;
    // SAFETY: `handle` is open; the buffers and `query` outlive the call.
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const STORAGE_PROPERTY_QUERY).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            buffer.as_mut_ptr().cast(),
            buffer.len() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { CloseHandle(handle) };
    if ok == 0 || (returned as usize) < size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
        return (String::new(), String::new());
    }
    // SAFETY: the descriptor lives at the start of the sufficiently large output buffer.
    let descriptor = unsafe { &*(buffer.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };
    let model = c_string_at(&buffer, descriptor.ProductIdOffset);
    (model, bus_type_name(descriptor.BusType).to_string())
}

fn bus_type_name(bus: i32) -> &'static str {
    match bus {
        BUS_TYPE_SCSI => "SCSI",
        BUS_TYPE_ATA => "ATA",
        BUS_TYPE_FIBRE => "Fibre",
        BUS_TYPE_ISCSI => "iSCSI",
        BUS_TYPE_RAID => "RAID",
        BUS_TYPE_USB => "USB",
        BUS_TYPE_SAS => "SAS",
        BUS_TYPE_SATA => "SATA",
        BUS_TYPE_MMC => "MMC",
        BUS_TYPE_SPACES => "Storage Spaces",
        BUS_TYPE_NVME => "NVMe",
        BUS_TYPE_UFS => "UFS",
        _ => "",
    }
}

fn c_string_at(buffer: &[u8], offset: u32) -> String {
    let offset = offset as usize;
    if offset == 0 || offset >= buffer.len() {
        return String::new();
    }
    let end = buffer[offset..]
        .iter()
        .position(|&b| b == 0)
        .map(|i| offset + i)
        .unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[offset..end]).trim().to_string()
}

fn add_counter(query: PDH_HQUERY, path: &str) -> PDH_HCOUNTER {
    let path = wide(path);
    let mut counter: PDH_HCOUNTER = ptr::null_mut();
    // SAFETY: `query` is open, `path` is NUL-terminated, and `counter` is a valid out-pointer.
    let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
    if status == 0 && !counter.is_null() {
        counter
    } else {
        ptr::null_mut()
    }
}

fn instance_map(counter: PDH_HCOUNTER) -> HashMap<String, f64> {
    if counter.is_null() {
        return HashMap::new();
    }
    let mut size = 0u32;
    let mut count = 0u32;
    // SAFETY: a null buffer with size 0 asks PDH how many bytes the wildcard instances need.
    let status =
        unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, ptr::null_mut()) };
    if status != PDH_MORE_DATA || size == 0 || count == 0 {
        return HashMap::new();
    }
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
        return HashMap::new();
    }
    // SAFETY: PDH wrote `count` items into `buffer`, which lives until this function returns.
    let items =
        unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), count as usize) };
    let mut out = HashMap::new();
    for item in items {
        let status = item.FmtValue.CStatus;
        if (status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA) || item.szName.is_null() {
            continue;
        }
        // SAFETY: PDH owns the NUL-terminated UTF-16 instance name for as long as `buffer`.
        let name = wide_ptr_to_string(item.szName).trim().to_ascii_lowercase();
        // SAFETY: PDH_FMT_DOUBLE was requested, so the double member is active.
        let value = unsafe { item.FmtValue.Anonymous.doubleValue };
        if value.is_finite() {
            out.insert(name, value);
        }
    }
    out
}

fn lookup_instance(values: &HashMap<String, f64>, drive: &str) -> Option<f64> {
    values
        .iter()
        .find(|(name, _)| name.as_str() == drive || name.ends_with(&format!(" {drive}")))
        .map(|(_, &value)| value)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_ptr_to_string(ptr: *const u16) -> String {
    let mut len = 0usize;
    // SAFETY: the caller guarantees a NUL-terminated UTF-16 string.
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` counts the units before the NUL terminator.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn wide_array_to_string(units: &[u16]) -> String {
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..len])
}

/// Actually-allocated page-file drives; kept as a small helper for unit tests.
pub fn parse_page_file_drives(raw: &[u8], system_drive: Option<char>) -> Vec<char> {
    let units: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    let mut drives = Vec::new();
    for part in units.split(|&c| c == 0) {
        if part.is_empty() {
            continue;
        }
        let text = String::from_utf16_lossy(part);
        match text.chars().next() {
            Some('?') => {
                if let Some(letter) = system_drive {
                    drives.push(letter);
                }
            }
            Some(letter) if letter.is_ascii_alphabetic() => drives.push(letter.to_ascii_uppercase()),
            _ => {}
        }
    }
    drives
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_storage_buses() {
        assert_eq!(bus_type_name(BUS_TYPE_NVME), "NVMe");
        assert_eq!(bus_type_name(BUS_TYPE_SATA), "SATA");
        assert_eq!(bus_type_name(-1), "");
    }

    #[test]
    fn names_wifi_radio_types() {
        assert_eq!(wifi_phy_name(DOT11_PHY_TYPE_HE), "802.11ax");
        assert_eq!(wifi_phy_name(DOT11_PHY_TYPE_VHT), "802.11ac");
        assert_eq!(wifi_phy_name(0), "Wi-Fi");
    }

    #[test]
    fn parses_page_file_registry_strings() {
        let mut raw = Vec::new();
        for unit in "?\\pagefile.sys\0D:\\pagefile.sys\0\0".encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(parse_page_file_drives(&raw, Some('C')), vec!['C', 'D']);
    }

    #[test]
    fn extracts_drive_letters_and_c_strings() {
        assert_eq!(drive_letter("C:\\"), Some('C'));
        assert_eq!(drive_letter("/"), None);
        let mut buffer = b"\0abc\0".to_vec();
        buffer[0] = 0;
        assert_eq!(c_string_at(&[b'x', b' ', b'y', 0], 1), "y");
    }
}