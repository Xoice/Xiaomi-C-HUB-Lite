//! macOS does not publish the endpoint-less B03 control interface as IOHIDDevice.
use crate::device_ids::{PIDS, VID};
use crate::protocol::{base_query_frame, parse_feature_report, set_param_frame};
use crate::types::DeviceState;
use std::{ffi::c_void, ptr, time::Duration};

type Interface = *mut c_void;
extern "C" {
    fn speaker_find(
        vid: i32,
        pids: *const u16,
        count: usize,
        out: *mut Interface,
        pid: *mut u16,
        id: *mut u64,
    ) -> i32;
    fn speaker_report(dev: Interface, read: bool, kind: u16, data: *mut u8, len: u16) -> i32;
    fn speaker_close(dev: Interface);
}

fn find(out: Option<&mut Interface>) -> Result<(u16, u64), String> {
    let (mut pid, mut id) = (0, 0);
    // A null output requests enumeration only. Otherwise ownership passes to HidDevice.
    let status = unsafe {
        speaker_find(
            VID.into(),
            PIDS.as_ptr(),
            PIDS.len(),
            out.map_or(ptr::null_mut(), ptr::from_mut),
            &mut pid,
            &mut id,
        )
    };
    match status as u32 {
        0 => Ok((pid, id)),
        0xe00002c0 => Err("未找到音箱控制接口，请检查 USB 连接".into()),
        _ => Err(format!(
            "打开音箱 USB 接口失败，请检查权限或设备占用 ({status:#x})"
        )),
    }
}

pub fn current_vendor_interface_paths() -> Vec<String> {
    find(None)
        .into_iter()
        .map(|(_, id)| id.to_string())
        .collect()
}

pub struct HidDevice {
    device: Interface,
    pid: u16,
}

impl HidDevice {
    pub fn open_vendor_hid() -> Result<Self, String> {
        let mut device = ptr::null_mut();
        let (pid, _) = find(Some(&mut device))?;
        Ok(Self { device, pid })
    }

    fn report(&mut self, read: bool, kind: u16, data: &mut [u8]) -> Result<(), String> {
        let len = u16::try_from(data.len()).map_err(|_| "报告过长")?;
        // Synchronous transfer. Both the interface and buffer remain live until return.
        let status = unsafe { speaker_report(self.device, read, kind, data.as_mut_ptr(), len) };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("USB HID 传输失败 ({status:#x})"))
        }
    }

    pub fn query_state(&mut self) -> Result<DeviceState, String> {
        // USB carries report ID 0 in wValue, without a leading padding byte.
        let mut report = [0; 128];
        report[..8].copy_from_slice(&base_query_frame());
        self.report(false, 3, &mut report)?;
        report.fill(0);
        self.report(true, 3, &mut report)?;
        parse_feature_report(&report)
    }

    pub fn write_param(&mut self, param: u8, value: u8) -> Result<(), String> {
        let mut report = [0; 256];
        report[..8].copy_from_slice(&set_param_frame(param, value));
        let mut result = self.report(false, 2, &mut report);
        for _ in 0..3 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
            result = self.report(false, 2, &mut report);
        }
        result
    }

    pub fn write_eq(&mut self, values_db: &[i8; 10]) -> Result<(), String> {
        // EQ 17 字节规范帧（a5 5a fc 0c 8c 02 + 10字节 + 16），report ID 0，长度为 17 有效字节
        let frame = crate::protocol::set_eq_frame(values_db);
        let mut report = [0; 256];
        report[..frame.len()].copy_from_slice(&frame);
        let mut result = self.report(false, 2, &mut report);
        for _ in 0..3 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
            result = self.report(false, 2, &mut report);
        }
        result
    }

    pub fn pid(&self) -> u16 {
        self.pid
    }
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        // Only constructed after USBInterfaceOpen succeeds.
        unsafe { speaker_close(self.device) }
    }
}
