pub(crate) const VID: u16 = 0x2717;
// B03 全版本 PID 白名单（来自官方 renderer 源码）：
// ZH 国内版: D003/D004/D00B/D00C；EN 海外版: D007/D008；SUIT 套装版: D009/D00A
pub(crate) const PIDS: [u16; 8] = [
    0xD003, 0xD004, 0xD00B, 0xD00C, 0xD007, 0xD008, 0xD009, 0xD00A,
];
#[cfg(windows)]
pub(crate) const TARGET_USAGE_PAGE: u16 = 0xFF00;
#[cfg(windows)]
pub(crate) const TARGET_USAGE: u16 = 0x55AA;
