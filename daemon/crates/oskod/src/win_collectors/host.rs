use std::ffi::c_void;
use windows_sys::Win32::System::ProcessStatus::{
    ENUM_PAGE_FILE_INFORMATION, EnumPageFilesW, GetPerformanceInfo, PERFORMANCE_INFORMATION,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, GetTickCount64, SYSTEM_INFO};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Usage {
    pub used: u64,
    pub total: u64,
}

impl Usage {
    fn in_bytes(self, page_size: u64) -> Option<Self> {
        if page_size == 0 || self.used > self.total {
            return None;
        }
        Some(Self {
            used: self.used.checked_mul(page_size)?,
            total: self.total.checked_mul(page_size)?,
        })
    }

    fn add_file(self, used: u64, total: u64) -> Option<Self> {
        if used > total {
            return None;
        }
        Some(Self {
            used: self.used.checked_add(used)?,
            total: self.total.checked_add(total)?,
        })
    }

    fn ratio(self) -> Option<f64> {
        (self.total > 0 && self.used <= self.total).then(|| self.used as f64 / self.total as f64)
    }
}

pub(super) struct VirtualMemory {
    pub commit: Option<Usage>,
    pub pagefile: Option<Usage>,
}

// EnumPageFilesW invokes this synchronously. Keep a failed sum invalid even if the
// system returns success after the callback asked it to stop enumerating.
unsafe extern "system" fn count_pagefile(
    context: *mut c_void,
    info: *mut ENUM_PAGE_FILE_INFORMATION,
    _name: *const u16,
) -> i32 {
    let sum = unsafe { &mut *context.cast::<Option<Usage>>() };
    *sum = sum.and_then(|current| {
        let file = unsafe { info.as_ref() }?;
        current.add_file(file.TotalInUse as u64, file.TotalSize as u64)
    });
    i32::from(sum.is_some())
}

pub(super) fn virtual_memory() -> VirtualMemory {
    let mut info: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32) };
    let (commit, page_size) = if ok != 0 && info.PageSize > 0 {
        let pages = Usage {
            used: info.CommitTotal as u64,
            total: info.CommitLimit as u64,
        };
        let size = info.PageSize as u64;
        (pages.in_bytes(size).filter(|u| u.total > 0), size)
    } else {
        // Pagefile enumeration is independent of commit accounting.
        let mut system: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        unsafe { GetSystemInfo(&mut system) };
        (None, u64::from(system.dwPageSize))
    };

    // A successful enumeration with no files is a known zero, not an API failure.
    let mut pages = Some(Usage::default());
    let ok = unsafe { EnumPageFilesW(Some(count_pagefile), (&raw mut pages).cast()) };
    let pagefile = if ok != 0 {
        pages.and_then(|sum| sum.in_bytes(page_size))
    } else {
        None
    };
    VirtualMemory { commit, pagefile }
}

pub(super) fn memory_pressure(ram: Usage, commit: Option<Usage>, pages_in: Option<f64>) -> i32 {
    // High RAM usage alone is normal on a cache-heavy machine. Hard faults can
    // also come from mapped files, so only use them to corroborate scarce RAM.
    let ram = ram.ratio();
    let commit = commit.and_then(Usage::ratio);
    if commit.is_some_and(|p| p >= 0.97) || ram.is_some_and(|p| p >= 0.98) {
        4
    } else if commit.is_some_and(|p| p >= 0.90)
        || ram.is_some_and(|p| p >= 0.95)
        || (ram.is_some_and(|p| p >= 0.90) && pages_in.is_some_and(|p| p.is_finite() && p >= 256.0))
    {
        2
    } else {
        1
    }
}

fn elapsed_input_secs(uptime_ms: u64, last_input_ms: u32) -> Option<u64> {
    // LASTINPUTINFO only exposes the low DWORD, which wraps every 49.7 days.
    let elapsed_ms = u64::from((uptime_ms as u32).wrapping_sub(last_input_ms));
    (elapsed_ms <= uptime_ms).then_some(elapsed_ms / 1000)
}

pub(super) fn idle_secs() -> Option<u64> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    elapsed_input_secs(unsafe { GetTickCount64() }, info.dwTime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_counts_sum_across_files_and_never_wrap() {
        let pages = Usage::default()
            .add_file(1, 200)
            .unwrap()
            .add_file(3, 50)
            .unwrap();
        assert_eq!(
            pages.in_bytes(4096),
            Some(Usage {
                used: 16384,
                total: 1024000
            })
        );
        assert_eq!(Usage::default().in_bytes(4096), Some(Usage::default()));
        assert_eq!(pages.add_file(12, 11), None);
        assert_eq!(pages.add_file(0, u64::MAX), None);
        assert_eq!(pages.in_bytes(0), None);
        assert_eq!(pages.in_bytes(u64::MAX), None);
    }

    #[test]
    fn pressure_needs_low_headroom_or_corroborating_evidence() {
        let percent = |used| Usage { used, total: 100 };
        assert_eq!(memory_pressure(percent(85), None, Some(2_000.0)), 1);
        assert_eq!(memory_pressure(percent(91), None, None), 1);
        assert_eq!(memory_pressure(percent(91), None, Some(300.0)), 2);
        assert_eq!(memory_pressure(percent(65), Some(percent(97)), None), 4);
        assert_eq!(memory_pressure(percent(98), None, None), 4);
    }

    #[test]
    fn idle_seconds_handle_tick_wrap_and_invalid_input() {
        assert_eq!(elapsed_input_secs(10_500, 2_200), Some(8));
        assert_eq!(
            elapsed_input_secs((1_u64 << 32) + 500, u32::MAX - 1499),
            Some(2)
        );
        assert_eq!(elapsed_input_secs(800, 801), None);
    }
}
