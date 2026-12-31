//! 跨模块共享数据类型与通道消息契约（所有子代理共同遵守，不随意改签名）。
use std::path::PathBuf;

/// 6 种 B03 灯效（param 48）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightEffect {
    Party = 1,    // 拾音律动2.0
    Rainbow = 2,  // 时尚霓虹2.0
    Starry = 3,   // 星空闪烁
    Aurora = 4,   // 梦幻极光2.0
    Fire = 5,     // 温暖炉火2.0
    Breath = 6,   // 纯色呼吸2.0
}

impl LightEffect {
    pub const ALL: [LightEffect; 6] = [
        Self::Party,
        Self::Rainbow,
        Self::Starry,
        Self::Aurora,
        Self::Fire,
        Self::Breath,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Party => "拾音律动2.0",
            Self::Rainbow => "时尚霓虹2.0",
            Self::Starry => "星空闪烁",
            Self::Aurora => "梦幻极光2.0",
            Self::Fire => "温暖炉火2.0",
            Self::Breath => "纯色呼吸2.0",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Party,
            2 => Self::Rainbow,
            3 => Self::Starry,
            4 => Self::Aurora,
            5 => Self::Fire,
            6 => Self::Breath,
            _ => Self::Breath,
        }
    }
}

/// 5 种音效预设（param 64）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundPreset {
    Balanced = 0, // 均衡全频
    Bass = 1,     // 强劲低音
    Vocal = 2,    // 纯净人声
    Game = 3,     // 震撼游戏
    Movie = 4,    // 沉浸影院
}

impl SoundPreset {
    pub const ALL: [SoundPreset; 5] = [
        Self::Balanced,
        Self::Bass,
        Self::Vocal,
        Self::Game,
        Self::Movie,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "均衡全频",
            Self::Bass => "强劲低音",
            Self::Vocal => "纯净人声",
            Self::Game => "震撼游戏",
            Self::Movie => "沉浸影院",
        }
    }

    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Balanced),
            1 => Some(Self::Bass),
            2 => Some(Self::Vocal),
            3 => Some(Self::Game),
            4 => Some(Self::Movie),
            _ => None,
        }
    }
}

/// 从设备读回的全量状态（来自 BaseQuery body）
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceState {
    pub volume: u8,                // 116: 0..16
    pub light_effect: LightEffect, // 48
    pub light_brightness: u8,      // 49: 1..10
    pub light_tone: bool,          // 50
    pub rgb_light_on: bool,        // 52
    pub sound_preset: u8,          // 64: 0..4
    pub sound_tone: bool,          // 65
    pub tx_version: u8,            // 119
    pub bt_version: u8,            // 113
    pub rx_connected: bool,        // 121
    pub channel: usize,            // 133: 值=2 的下标（0=USB,1=蓝牙,2=AUX,3=混音）
    pub pid: u16,                  // 当前厂商 HID PID: 0xD003(USB) 或 0xD004(蓝牙等)
    pub channel_prompt: bool,      // 134: 通道提示音开关 1=开 0=关
    pub channel_prompt_level: u8,  // 135: 通道提示音大小 0=小 1=默认 2=大
    pub power_notice: bool,        // 142: 开机/关机提示音（142 极性按 1开0关实现，如真机实测相反再调）
    pub eq: [i8; 10],              // 140: 10 段 EQ（单位 dB，-6..=6；0、1 段仅低音炮接入时可调）
}

impl Default for DeviceState {
    fn default() -> Self {
        Self {
            volume: 2,
            light_effect: LightEffect::Breath,
            light_brightness: 10,
            light_tone: true,
            rgb_light_on: true,
            sound_preset: 0,
            sound_tone: true,
            tx_version: 0,
            bt_version: 0,
            rx_connected: false,
            channel: 0,
            pid: 0xD003,
            channel_prompt: true,
            channel_prompt_level: 1,
            power_notice: true,
            eq: [0; 10],
        }
    }
}

impl DeviceState {
    /// 等比百分比：round(k * 100 / 16)
    pub fn volume_percent(&self) -> u32 {
        (u32::from(self.volume.min(16)) * 100 + 8) / 16
    }
}

/// UI -> HID Worker 指令
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    SetVolume(u8),         // 0..16
    ToggleMute,            // 静音：写 0；取消静音：恢复 mute_restore_volume
    SetSoundPreset(u8),    // 0..4
    SetSoundTone(bool),
    SetLightOn(bool),
    SetLightEffect(u8),    // 1..6
    SetLightBrightness(u8),// 1..10
    SetLightTone(bool),
    SetChannel(u8),        // 133: 0=USB 1=蓝牙 2=AUX
    SetChannelPrompt(bool),        // 134
    SetChannelPromptLevel(u8),     // 135: 0=小 1=默认 2=大
    SetPowerNotice(bool),          // 142
    SetEq([i8; 10]),               // 140: 10 段 EQ（dB，-6..=6）
    Reconnect,             // 手动重连/立即读一次
    RefreshState,          // 立即读一次 BaseQuery
    Shutdown,              // 退出 worker
}

/// HID Worker -> UI 事件
#[derive(Debug, Clone, PartialEq)]
pub enum WorkerEvent {
    Connected(DeviceState),
    StateUpdated(DeviceState),
    Disconnected(String),
    Error(String),
    /// 官方 Xiaomi C-HUB 进程检查/处理结果提示
    Notice(String),
}

/// 托盘菜单/图标触发的动作（由托盘模块产生，UI 消费）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleWindow,
    Quit,
    ToggleMute,
    SetSoundPreset(u8),
    ToggleLight,
    SetVolume(u8),
}

/// 本地轻量配置（存放在工作目录 app/config.json）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct AppConfig {
    pub window_pos: Option<(f32, f32)>,
    pub window_size: (f32, f32),
    pub mute_restore_volume: u8,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            window_pos: None,
            window_size: (1040.0, 600.0),
            mute_restore_volume: 5,
        }
    }
}

impl AppConfig {
    /// 固定返回工作目录内 app/config.json（绝对路径锚定编译时 manifest 目录，避免外部文件）。
    pub fn path() -> PathBuf {
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/Xiaomi-C-HUB-Lite/config.json");
        }
        // 优先放在 exe 同目录下（绿色便携单文件，随程序拷到任何电脑都可用）；
        // 若 exe 路径获取失败则回退当前工作目录。
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.join("config.json");
            }
        }
        PathBuf::from("config.json")
    }
}
