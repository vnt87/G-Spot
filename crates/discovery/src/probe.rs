//! Reads this PC's CPU, GPUs, installed memory and Windows build. Windows only;
//! other platforms report that detection is unavailable.

use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuInfo {
    pub name: String,
    /// Dedicated video memory in MB (small for integrated adapters).
    pub dedicated_mb: u64,
    /// Software renderers such as the Microsoft Basic Render Driver.
    pub software: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardware {
    pub cpu_name: String,
    pub logical_cores: usize,
    pub gpus: Vec<GpuInfo>,
    /// Installed RAM in MB (not the smaller "usable" amount).
    pub ram_mb: u64,
    pub windows_build: u32,
}

#[cfg(windows)]
mod imp {
    use super::{GpuInfo, Hardware};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    use windows::Win32::System::SystemInformation::{
        GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

    fn cpu_name() -> String {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
            .and_then(|key| key.get_value::<String, _>("ProcessorNameString"))
            .map(|name| name.trim().to_string())
            .unwrap_or_default()
    }

    fn windows_build() -> u32 {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|key| key.get_value::<String, _>("CurrentBuildNumber"))
            .ok()
            .and_then(|build| build.trim().parse().ok())
            .unwrap_or(0)
    }

    fn installed_ram_mb() -> u64 {
        let mut kilobytes = 0u64;
        // SAFETY: the pointer is a valid, writable u64 for the call.
        if unsafe { GetPhysicallyInstalledSystemMemory(&mut kilobytes) }.is_ok() && kilobytes > 0 {
            return kilobytes / 1024;
        }
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `status` is initialised with its length as the API requires.
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
            return status.ullTotalPhys / (1024 * 1024);
        }
        0
    }

    fn gpus() -> Vec<GpuInfo> {
        // SAFETY: plain DXGI enumeration; every returned interface is owned and
        // released by the `windows` crate wrappers.
        unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
                return Vec::new();
            };
            let mut found = Vec::new();
            let mut index = 0;
            while let Ok(adapter) = factory.EnumAdapters1(index) {
                index += 1;
                let Ok(desc) = adapter.GetDesc1() else {
                    continue;
                };
                let length = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                found.push(GpuInfo {
                    name: String::from_utf16_lossy(&desc.Description[..length])
                        .trim()
                        .to_string(),
                    dedicated_mb: (desc.DedicatedVideoMemory as u64) / (1024 * 1024),
                    software: desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0,
                });
            }
            found
        }
    }

    pub fn detect() -> Option<Hardware> {
        Some(Hardware {
            cpu_name: cpu_name(),
            logical_cores: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(0),
            gpus: gpus(),
            ram_mb: installed_ram_mb(),
            windows_build: windows_build(),
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Hardware;

    pub fn detect() -> Option<Hardware> {
        None
    }
}

/// Reads the hardware now. `None` where detection is unsupported.
pub fn detect() -> Option<Hardware> {
    imp::detect()
}

/// Reads the hardware once per process and reuses it.
pub fn detect_cached() -> Option<&'static Hardware> {
    static HARDWARE: OnceLock<Option<Hardware>> = OnceLock::new();
    HARDWARE.get_or_init(imp::detect).as_ref()
}
