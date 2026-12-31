//! Win32 HID Feature/Output 读写（基于 windows-sys，不用 hidapi crate）。
use crate::protocol::{base_query_frame, parse_feature_report, set_eq_frame, set_param_frame};
use crate::types::DeviceState;
use std::thread;
use std::time::Duration;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid,
    HidD_GetPreparsedData, HidD_SetFeature, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, ERROR_INSUFFICIENT_BUFFER,
    ERROR_NO_MORE_ITEMS, GENERIC_READ, GENERIC_WRITE,
};
use windows_sys::Win32::Storage::FileSystem::{
    WriteFile, FILE_CREATION_DISPOSITION, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

// Cargo.toml 未开启 Win32_Security feature，windows-sys 0.61.2 将 CreateFileW 门控在该 feature 下，
// 因此在此直接声明 kernel32 的导入符号（签名与 SDK 一致）。
#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        lpfilename: *const u16,
        dwdesiredaccess: u32,
        dwsharemode: FILE_SHARE_MODE,
        lpsecurityattributes: *const core::ffi::c_void,
        dwcreationdisposition: FILE_CREATION_DISPOSITION,
        dwflagsandattributes: FILE_FLAGS_AND_ATTRIBUTES,
        htemplatefile: HANDLE,
    ) -> HANDLE;
}

use crate::device_ids::{PIDS, TARGET_USAGE, TARGET_USAGE_PAGE, VID};

/// 64 位 Windows 上 SP_DEVICE_INTERFACE_DETAIL_DATA_W 的 cbSize 固定为 8
/// （结构体按 4 字节对齐，设备路径从偏移 4 开始，而 cbSize 本身按 ULONG 传入）。
const DETAIL_CB_SIZE_64: u32 = 8;

pub struct HidDevice {
    handle: HANDLE,
    // 记录报告长度，便于打开时自检（真机 257 / 257 / 129）。
    feature_report_len: usize,
    closed: bool,
    pid: u16,
}

// SAFETY: 内部持有的是内核句柄与 POD 缓存，无跨线程共享可变引用，由 Worker 单线程独占使用。
unsafe impl Send for HidDevice {}

impl HidDevice {
    /// 枚举并打开 VID=0x2717, PID=0xD003, UsagePage=0xFF00, Usage=0x55AA 的 MI_04 接口。
    pub fn open_vendor_hid() -> Result<Self, String> {
        unsafe {
            let mut guid: GUID = std::mem::zeroed();
            HidD_GetHidGuid(&mut guid);

            let dev_info: HDEVINFO = SetupDiGetClassDevsW(
                &guid,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if dev_info == -1 || dev_info == 0 {
                return Err(format!(
                    "SetupDiGetClassDevsW 失败 (错误码 {})",
                    GetLastError()
                ));
            }

            let mut result: Result<Self, String> = Err("未找到音箱厂商 HID 接口 (MI_04)".into());
            let mut found_matching_vid_pid = false;
            let mut idx = 0u32;
            loop {
                let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(dev_info, std::ptr::null(), &guid, idx, &mut iface) == 0
                {
                    let err = GetLastError();
                    if err != ERROR_NO_MORE_ITEMS {
                        result = Err(format!("枚举 HID 接口失败 (错误码 {})", err));
                    }
                    break;
                }
                idx += 1;

                let path = match interface_path(dev_info, &iface) {
                    Some(p) => p,
                    None => continue,
                };
                let mut wide: Vec<u16> = path.encode_utf16().collect();
                wide.push(0);

                let handle = CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0 as FILE_FLAGS_AND_ATTRIBUTES,
                    std::ptr::null_mut(),
                );
                if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                    continue;
                }

                let mut attrs = HIDD_ATTRIBUTES {
                    Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
                    VendorID: 0,
                    ProductID: 0,
                    VersionNumber: 0,
                };
                if !HidD_GetAttributes(handle, &mut attrs) {
                    CloseHandle(handle);
                    continue;
                }
                if attrs.VendorID != VID || !PIDS.contains(&attrs.ProductID) {
                    CloseHandle(handle);
                    continue;
                }
                found_matching_vid_pid = true;

                // 检查 UsagePage / Usage，排除 MI_03 多媒体键（UsagePage=0x000C）。
                let mut pp: isize = 0;
                if !HidD_GetPreparsedData(handle, &mut pp) || pp == 0 {
                    CloseHandle(handle);
                    continue;
                }
                let mut caps = HIDP_CAPS::default();
                let caps_status = HidP_GetCaps(pp, &mut caps);
                HidD_FreePreparsedData(pp);
                if caps_status < 0 {
                    CloseHandle(handle);
                    continue;
                }
                if caps.UsagePage != TARGET_USAGE_PAGE || caps.Usage != TARGET_USAGE {
                    CloseHandle(handle);
                    continue;
                }

                result = Ok(Self {
                    handle,
                    feature_report_len: if caps.FeatureReportByteLength >= 129 {
                        caps.FeatureReportByteLength as usize
                    } else {
                        129
                    },
                    closed: false,
                    pid: attrs.ProductID,
                });
                break;
            }

            SetupDiDestroyDeviceInfoList(dev_info);
            if result.is_err() && found_matching_vid_pid {
                result = Err(
                    "找到音箱设备但未找到 UsagePage=0xFF00/Usage=0x55AA 的厂商 HID 接口 (MI_04)"
                        .into(),
                );
            }
            result
        }
    }

    /// 发送 BaseQuery feature report 并读回解析状态。
    pub fn query_state(&mut self) -> Result<DeviceState, String> {
        if self.closed || self.handle.is_null() || self.handle == INVALID_HANDLE_VALUE {
            return Err("HID 设备句柄已关闭".into());
        }
        unsafe {
            let len = self.feature_report_len.max(129);
            let mut buf = vec![0u8; len];
            // buf[0] = report id 0，帧从 byte1 开始
            let frame = base_query_frame();
            buf[1..9].copy_from_slice(&frame);

            if !HidD_SetFeature(self.handle, buf.as_ptr() as *const _, len as u32) {
                return Err(format!("HidD_SetFeature 失败 (错误码 {})", GetLastError()));
            }

            // GetFeature 复用同一缓冲；先清零再读（部分驱动只覆盖报告部分）
            buf.fill(0);
            if !HidD_GetFeature(self.handle, buf.as_mut_ptr() as *mut _, len as u32) {
                return Err(format!("HidD_GetFeature 失败 (错误码 {})", GetLastError()));
            }
            parse_feature_report(&buf)
        }
    }

    /// 写单值参数 Output report（257B，首字节 report id=0），内置失败重试（最多3次，间隔120ms）。
    pub fn write_param(&mut self, param: u8, value: u8) -> Result<(), String> {
        if self.closed || self.handle.is_null() || self.handle == INVALID_HANDLE_VALUE {
            return Err("HID 设备句柄已关闭".into());
        }
        let frame = set_param_frame(param, value);
        let mut buf = [0u8; 257];
        buf[1..9].copy_from_slice(&frame);

        let mut last_err = String::new();
        for attempt in 0..4 {
            let mut written: u32 = 0;
            let ok = unsafe {
                WriteFile(
                    self.handle,
                    buf.as_ptr(),
                    buf.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 && written as usize == buf.len() {
                return Ok(());
            }
            last_err = unsafe { format!("WriteFile 失败 (错误码 {}, 写入 {} 字节)", GetLastError(), written) };
            if attempt < 3 {
                thread::sleep(Duration::from_millis(150));
            }
        }
        Err(format!("写入参数 {}={} 失败：{}", param, value, last_err))
    }

    /// 写 10 段 EQ（Output report 257B，17 字节规范帧放 buf[1..18]），最多 4 次尝试、间隔 150ms。
    pub fn write_eq(&mut self, values_db: &[i8; 10]) -> Result<(), String> {
        if self.closed || self.handle.is_null() || self.handle == INVALID_HANDLE_VALUE {
            return Err("HID 设备句柄已关闭".into());
        }
        let frame = set_eq_frame(values_db);
        let mut buf = [0u8; 257];
        buf[1..18].copy_from_slice(&frame);

        let mut last_err = String::new();
        for attempt in 0..4 {
            let mut written: u32 = 0;
            let ok = unsafe {
                WriteFile(
                    self.handle,
                    buf.as_ptr(),
                    buf.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 && written as usize == buf.len() {
                return Ok(());
            }
            last_err = unsafe { format!("WriteFile 失败 (错误码 {}, 写入 {} 字节)", GetLastError(), written) };
            if attempt < 3 {
                thread::sleep(Duration::from_millis(150));
            }
        }
        Err(format!("写入均衡器参数失败：{}", last_err))
    }

    pub fn pid(&self) -> u16 {
        self.pid
    }

    /// 关闭句柄
    pub fn close(mut self) {
        self.close_inner();
    }

    fn close_inner(&mut self) {
        if !self.closed {
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(self.handle) };
            }
            self.handle = std::ptr::null_mut();
            self.closed = true;
        }
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        self.close_inner();
    }
}

/// 获取接口设备路径（第一次查询长度，第二次填充，使用 8 字节对齐缓冲避免未对齐指针）。
unsafe fn interface_path(dev_info: HDEVINFO, iface: &SP_DEVICE_INTERFACE_DATA) -> Option<String> {
    let mut required: u32 = 0;
    let r = SetupDiGetDeviceInterfaceDetailW(
        dev_info,
        iface,
        std::ptr::null_mut(),
        0,
        &mut required,
        std::ptr::null_mut(),
    );
    if r != 0 || required == 0 {
        // 部分系统第一次返回失败但 required > 0，其余情况直接跳过
        if required == 0 {
            return None;
        }
        let err = GetLastError();
        if err != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
    }

    // Vec<u64> 提供 8 字节对齐
    let words = (required as usize + 7) / 8;
    let mut storage = vec![0u64; words.max(8)];
    let detail = storage.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
    (*detail).cbSize = DETAIL_CB_SIZE_64;

    if SetupDiGetDeviceInterfaceDetailW(
        dev_info,
        iface,
        detail,
        required,
        &mut required,
        std::ptr::null_mut(),
    ) == 0
    {
        return None;
    }

    // DevicePath 位于偏移 4（u32 之后），直接按 u16 读取直到 NUL 终止符。
    let base = storage.as_ptr() as *const u8;
    let path_ptr = base.add(4) as *const u16;
    let mut len = 0usize;
    while *path_ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(path_ptr, len);
    Some(String::from_utf16_lossy(slice))
}


/// 轻量枚举当前存在的厂商 HID 接口路径列表（不打开句柄，<10ms），用于检测 USB/蓝牙切换导致的路径变化。
pub fn current_vendor_interface_paths() -> Vec<String> {
    unsafe {
        let mut guid: GUID = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let dev_info: HDEVINFO = SetupDiGetClassDevsW(
            &guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if dev_info == -1 || dev_info == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(dev_info, std::ptr::null(), &guid, idx, &mut iface) == 0 {
                break;
            }
            idx += 1;
            if let Some(p) = interface_path(dev_info, &iface) {
                // 只统计音箱 VID/PID 白名单接口，避免插拔鼠标键盘触发路径变化误重连
                let lower = p.to_lowercase();
                if lower.contains("vid_2717")
                    && PIDS.iter().any(|pid| lower.contains(&format!("pid_{:04x}", pid)))
                {
                    out.push(p);
                }
            }
        }
        SetupDiDestroyDeviceInfoList(dev_info);
        out.sort();
        out
    }
}
