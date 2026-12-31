//! 后台 HID Worker 线程 + 官方进程检测工具。
use crate::hid::HidDevice;
use crate::hid::current_vendor_interface_paths;
use crate::protocol::{
    PARAM_CHANNEL, PARAM_CHANNEL_PROMPT_FLAG, PARAM_CHANNEL_PROMPT_VOL, PARAM_LIGHT_BRIGHTNESS,
    PARAM_LIGHT_EFFECT, PARAM_LIGHT_ON, PARAM_LIGHT_TONE, PARAM_POWER_NOTICE, PARAM_SOUND_PRESET,
    PARAM_SOUND_TONE, PARAM_VOLUME,
};
use crate::types::{Command, DeviceState, LightEffect, WorkerEvent};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
#[cfg(windows)]
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    OpenProcess, TerminateProcess, PROCESS_TERMINATE,
};

const VOLUME_THROTTLE: Duration = Duration::from_millis(100);
const EQ_THROTTLE: Duration = Duration::from_millis(400);
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(10);

struct Worker {
    cmd_rx: Receiver<Command>,
    event_tx: Sender<WorkerEvent>,
    dev: Option<HidDevice>,
    state: DeviceState,
    last_nonzero_volume: u8,
    last_written_volume: u8,
    pending_volume: Option<(u8, Instant)>,
    pending_eq: Option<([i8; 10], Instant)>,
    last_sent_eq: [i8; 10],
    backoff: Duration,
    next_reconnect: Option<Instant>,
    last_connect_attempt: Instant,
    last_known_paths: Vec<String>,
    last_path_check: Instant,
    consecutive_query_failures: u32,
    was_win_visible: bool,
}

impl Worker {
    fn emit(&self, ev: WorkerEvent) {
        let _ = self.event_tx.send(ev);
    }

    fn note_volume(&mut self, vol: u8) {
        if vol > 0 {
            self.last_nonzero_volume = vol.min(16);
        }
    }

    /// 打开设备并查询全量状态；成功更新缓存并返回新状态。
    fn open_and_query(&mut self) -> Result<DeviceState, String> {
        self.last_connect_attempt = Instant::now();
        self.last_known_paths = current_vendor_interface_paths();
        match HidDevice::open_vendor_hid() {
            Ok(mut d) => match d.query_state() {
                Ok(mut s) => {
                    s.pid = d.pid();
                    self.state = s.clone();
                    self.consecutive_query_failures = 0;
                    self.note_volume(s.volume);
                    self.last_written_volume = s.volume;
                    self.pending_volume = None;
                    self.last_sent_eq = s.eq;
                    self.pending_eq = None;
                    self.dev = Some(d);
                    self.backoff = INITIAL_BACKOFF;
                    self.next_reconnect = None;
                    Ok(s)
                }
                Err(e) => {
                    drop(d);
                    Err(format!("读取设备状态失败：{e}"))
                }
            },
            Err(e) => Err(format!("打开音箱 HID 失败：{e}")),
        }
    }

    fn schedule_reconnect(&mut self) {
        let delay = self.backoff;
        self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
        self.next_reconnect = Some(Instant::now() + delay);
    }

    fn handle_disconnect(&mut self, err: String) {
        self.dev = None; // 关闭旧句柄
        self.pending_volume = None;
        self.pending_eq = None;
        self.emit(WorkerEvent::Disconnected(err));
        self.schedule_reconnect();
    }

    /// 非音量/退出指令前，或节流计时器到期时冲刷合并后的音量。
    fn flush_volume(&mut self) -> bool {
        if let Some((v, _)) = self.pending_volume.take() {
            if v == self.last_written_volume {
                self.state.volume = v;
                return true;
            }
            self.write_volume_raw(v);
        }
        true
    }

    /// 冲刷 400ms 合并窗口内的 EQ 写入；失败仅报错不断连，并清空 pending_eq 防止死循环连发。
    fn flush_eq(&mut self) {
        if let Some((arr, _)) = self.pending_eq.take() {
            if arr == self.last_sent_eq {
                self.state.eq = arr;
                return;
            }
            if let Some(d) = self.dev.as_mut() {
                match d.write_eq(&arr) {
                    Ok(()) => {
                        self.last_sent_eq = arr;
                        self.state.eq = arr;
                        self.emit(WorkerEvent::StateUpdated(self.state.clone()));
                    }
                    Err(e) => {
                        self.emit(WorkerEvent::Error(format!("设置均衡器失败：{e}（可重试）")));
                    }
                }
            } else {
                self.emit(WorkerEvent::Error("设置均衡器失败：设备未连接".into()));
            }
        }
    }

    fn write_volume_raw(&mut self, v: u8) -> bool {
        match self.dev.as_mut() {
            Some(d) => match d.write_param(PARAM_VOLUME, v) {
                Ok(()) => {
                    self.last_written_volume = v;
                    self.state.volume = v;
                    self.note_volume(v);
                    self.emit(WorkerEvent::StateUpdated(self.state.clone()));
                    true
                }
                Err(e) => {
                    self.handle_disconnect(format!("设置音量失败：{e}"));
                    false
                }
            },
            None => false,
        }
    }

    fn write_param_and_update(&mut self, param: u8, val: u8, label: &str) -> bool {
        let result = match self.dev.as_mut() {
            Some(d) => d.write_param(param, val),
            None => {
                self.emit(WorkerEvent::Error(format!("{label}失败：设备未连接")));
                return false;
            }
        };
        match result {
            Ok(()) => {
                match param {
                    PARAM_VOLUME => {
                        self.last_written_volume = val;
                        self.state.volume = val;
                        self.note_volume(val);
                    }
                    PARAM_SOUND_PRESET => self.state.sound_preset = val,
                    PARAM_SOUND_TONE => self.state.sound_tone = val != 0,
                    PARAM_LIGHT_ON => self.state.rgb_light_on = val != 0,
                    PARAM_LIGHT_EFFECT => {
                        self.state.light_effect = LightEffect::from_u8(val)
                    }
                    PARAM_LIGHT_BRIGHTNESS => self.state.light_brightness = val,
                    PARAM_LIGHT_TONE => self.state.light_tone = val != 0,
                    PARAM_CHANNEL_PROMPT_FLAG => self.state.channel_prompt = val != 0,
                    PARAM_CHANNEL_PROMPT_VOL => self.state.channel_prompt_level = val.min(2),
                    PARAM_POWER_NOTICE => self.state.power_notice = val != 0,
                    _ => {}
                }
                self.emit(WorkerEvent::StateUpdated(self.state.clone()));
                true
            }
            Err(e) => {
                // 偶发写失败不关闭句柄（hid.rs 内部已重试 4 次），交由后续轮询/下次操作自然确认断线
                self.emit(WorkerEvent::Error(format!("{label}失败：{e}（可重试）")));
                false
            }
        }
    }

    fn try_refresh_or_reconnect(&mut self, force_open: bool) {
        if self.dev.is_some() && !force_open {
            self.flush_eq();
            if !self.flush_volume() {
                return;
            }
            if let Some(d) = self.dev.as_mut() {
                match d.query_state() {
                    Ok(mut s) => {
                        if let Some(dref) = self.dev.as_ref() { s.pid = dref.pid(); }
                        self.last_sent_eq = s.eq;
                        self.pending_eq = None;
                        self.state = s.clone();
                        self.note_volume(s.volume);
                        self.last_written_volume = s.volume;
                        self.emit(WorkerEvent::StateUpdated(self.state.clone()));
                    }
                    Err(e) => self.handle_disconnect(format!("刷新设备状态失败：{e}")),
                }
            }
        } else {
            self.flush_eq();
            self.flush_volume();
            match self.open_and_query() {
                Ok(s) => self.emit(WorkerEvent::Connected(s)),
                Err(e) => {
                    self.dev = None;
                    self.emit(WorkerEvent::Disconnected(e));
                    self.schedule_reconnect();
                }
            }
        }
    }

    fn run(mut self) {
        // 启动立即尝试连接一次
        match self.open_and_query() {
            Ok(s) => self.emit(WorkerEvent::Connected(s)),
            Err(e) => {
                self.emit(WorkerEvent::Disconnected(e));
                self.schedule_reconnect();
            }
        }

        loop {
            // 计算到下一个内部定时事件的剩余时间
            let now = Instant::now();
            let mut wait_dur: Option<Duration> = None;
            if let Some((_, ts)) = self.pending_volume {
                let target = ts + VOLUME_THROTTLE;
                let rem = target.saturating_duration_since(now);
                wait_dur = Some(rem);
            }
            if let Some((_, ts)) = self.pending_eq {
                let target = ts + EQ_THROTTLE;
                let rem = target.saturating_duration_since(now);
                wait_dur = Some(match wait_dur {
                    Some(w) => w.min(rem),
                    None => rem,
                });
            }
            if let Some(at) = self.next_reconnect {
                let rem = at.saturating_duration_since(now);
                wait_dur = Some(match wait_dur {
                    Some(w) => w.min(rem),
                    None => rem,
                });
            }

            const TICK_INTERVAL: Duration = Duration::from_millis(500);
            const PATH_CHECK_INTERVAL: Duration = Duration::from_millis(1500);
            let path_rem = PATH_CHECK_INTERVAL.saturating_sub(self.last_path_check.elapsed());
            let effective_wait = match wait_dur {
                Some(w) => w.min(path_rem).min(TICK_INTERVAL),
                None => path_rem.min(TICK_INTERVAL),
            };
            let cmd_opt: Option<Command> = match self.cmd_rx.recv_timeout(effective_wait) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };

            // 1. 定时器维护：先处理音量/EQ 节流与退避重连（无新指令时）
            if cmd_opt.is_none() {
                if let Some((_, ts)) = self.pending_eq {
                    if ts.elapsed() >= EQ_THROTTLE {
                        self.flush_eq();
                    }
                }
                // 温和轮询同步硬件旋钮（仅在窗口可见、无待写音量/EQ、已连接时；隐藏到托盘时完全不读设备）
                let win_vis = is_main_window_visible();
                let just_shown = win_vis && !self.was_win_visible;
                self.was_win_visible = win_vis;
                if self.dev.is_some()
                    && self.pending_volume.is_none()
                    && self.pending_eq.is_none()
                    && self.next_reconnect.is_none()
                    && win_vis
                    && (just_shown || self.consecutive_query_failures == 0 || true)
                {
                    let query_result = self.dev.as_mut().map(|d| d.query_state());
                    if let Some(Ok(mut st)) = query_result {
                        self.consecutive_query_failures = 0;
                        st.pid = self.dev.as_ref().map(|d| d.pid()).unwrap_or(st.pid);
                        // 不覆盖本地 last_nonzero_volume 静音逻辑；若音量变化则更新缓存并推送 UI
                        if self.state != st {
                            self.note_volume(st.volume);
                            self.last_written_volume = st.volume;
                            self.state = st.clone();
                            self.emit(WorkerEvent::StateUpdated(st));
                        }
                    } else {
                        // 拨动旋钮期间固件 HID 短暂忙（错误码 31）是正常现象，绝不立即断连掐句柄！
                        self.consecutive_query_failures += 1;
                        if self.consecutive_query_failures >= 8 {
                            // 连续约 4 秒读不到才判定为真掉线
                            self.consecutive_query_failures = 0;
                            self.handle_disconnect("设备连续无响应，尝试重新连接…".into());
                            continue;
                        }
                    }
                }

                if self.last_path_check.elapsed() >= PATH_CHECK_INTERVAL {
                    self.last_path_check = Instant::now();
                    let cur = current_vendor_interface_paths();
                    if cur != self.last_known_paths {
                        self.last_known_paths = cur;
                        self.pending_volume = None;
                        self.dev = None;
                        self.next_reconnect = None;
                        match self.open_and_query() {
                            Ok(s) => self.emit(WorkerEvent::Connected(s)),
                            Err(e) => {
                                self.emit(WorkerEvent::Disconnected(format!("接口变化重连中… {}", e)));
                                self.schedule_reconnect();
                            }
                        }
                        continue;
                    }
                }
                if self.pending_volume.is_some() {
                    if let Some((_, ts)) = self.pending_volume {
                        if ts.elapsed() >= VOLUME_THROTTLE && !self.flush_volume() {
                            continue;
                        }
                    }
                }
                if self.dev.is_none() {
                    if let Some(at) = self.next_reconnect {
                        if Instant::now() >= at {
                            self.next_reconnect = None;
                            match self.open_and_query() {
                                Ok(s) => self.emit(WorkerEvent::Connected(s)),
                                Err(e) => {
                                    self.emit(WorkerEvent::Disconnected(e));
                                    self.schedule_reconnect();
                                }
                            }
                        }
                    }
                }
                continue;
            }

            // 2. 指令处理
            match cmd_opt {
                Some(Command::Shutdown) | None => {
                    self.flush_eq();
                    self.flush_volume();
                    self.dev = None;
                    break;
                }
                Some(Command::SetEq(raw)) => {
                    let mut arr = [0i8; 10];
                    for (i, v) in raw.iter().enumerate() {
                        arr[i] = (*v).clamp(-6, 6);
                    }
                    self.state.eq = arr;
                    self.emit(WorkerEvent::StateUpdated(self.state.clone()));
                    if arr != self.last_sent_eq {
                        // 首次变更记录起始时间，400ms 窗口内连续拖动只写一次最新值
                        let ts = match self.pending_eq {
                            Some((_, old_ts)) => old_ts,
                            None => Instant::now(),
                        };
                        self.pending_eq = Some((arr, ts));
                    } else {
                        self.pending_eq = None;
                    }
                }
                Some(Command::SetVolume(v_raw)) => {
                    let v = v_raw.min(16);
                    self.state.volume = v;
                    if v > 0 {
                        self.last_nonzero_volume = v;
                    }
                    if v != self.last_written_volume {
                        // 首次变更记录起始时间，后续连续拖动合并到同一 100ms 窗口只写最新值
                        let ts = match self.pending_volume {
                            Some((_, old_ts)) => old_ts,
                            None => Instant::now(),
                        };
                        self.pending_volume = Some((v, ts));
                    } else {
                        self.pending_volume = None;
                    }
                    self.emit(WorkerEvent::StateUpdated(self.state.clone()));
                }
                Some(cmd) => {
                    if self.dev.is_none() {
                        // 未连接时收到控制指令：限频尝试一次立即重连
                        if matches!(cmd, Command::Reconnect | Command::RefreshState)
                            || self.last_connect_attempt.elapsed() >= Duration::from_secs(1)
                        {
                            match self.open_and_query() {
                                Ok(s) => self.emit(WorkerEvent::Connected(s)),
                                Err(e) => {
                                    self.dev = None;
                                    self.emit(WorkerEvent::Disconnected(e));
                                    self.schedule_reconnect();
                                }
                            }
                        }
                    }

                    if self.dev.is_none() {
                        match cmd {
                            Command::Reconnect | Command::RefreshState => {}
                            _ => self.emit(WorkerEvent::Error(
                                "设备未连接，本次控制指令未执行".into(),
                            )),
                        }
                        continue;
                    }

                    match cmd {
                        Command::Reconnect => {
                            self.try_refresh_or_reconnect(false);
                        }
                        Command::RefreshState => {
                            self.try_refresh_or_reconnect(true);
                        }
                        Command::SetChannel(ch) => {
                            self.flush_eq();
                            if !self.flush_volume() {
                                continue;
                            }
                            let ch = ch.min(2);
                            if self.write_param_and_update(PARAM_CHANNEL, ch, "切换输入源") {
                                std::thread::sleep(Duration::from_millis(1200));
                                self.last_known_paths = current_vendor_interface_paths();
                                self.dev = None;
                                match self.open_and_query() {
                                    Ok(s) => self.emit(WorkerEvent::Connected(s)),
                                    Err(e) => {
                                        self.emit(WorkerEvent::Disconnected(format!("切换输入源后重连中… {}", e)));
                                        self.schedule_reconnect();
                                    }
                                }
                            }
                        }
                        Command::SetVolume(_) => {}
                        _ => {
                            self.flush_eq();
                            if !self.flush_volume() {
                                continue;
                            }
                            match cmd {
                                Command::ToggleMute => {
                                    let target = if self.state.volume > 0 {
                                        self.last_nonzero_volume = self.state.volume;
                                        0
                                    } else {
                                        self.last_nonzero_volume.clamp(1, 16)
                                    };
                                    self.write_param_and_update(PARAM_VOLUME, target, "切换静音");
                                }
                                Command::SetSoundPreset(p) => {
                                    self.write_param_and_update(
                                        PARAM_SOUND_PRESET,
                                        p.min(4),
                                        "设置音效",
                                    );
                                }
                                Command::SetSoundTone(b) => {
                                    self.write_param_and_update(
                                        PARAM_SOUND_TONE,
                                        u8::from(b),
                                        "设置音效提示音",
                                    );
                                }
                                Command::SetLightOn(b) => {
                                    self.write_param_and_update(
                                        PARAM_LIGHT_ON,
                                        u8::from(b),
                                        "设置灯效开关",
                                    );
                                }
                                Command::SetLightEffect(e) => {
                                    self.write_param_and_update(
                                        PARAM_LIGHT_EFFECT,
                                        e.clamp(1, 6),
                                        "设置灯效",
                                    );
                                }
                                Command::SetLightBrightness(b) => {
                                    self.write_param_and_update(
                                        PARAM_LIGHT_BRIGHTNESS,
                                        b.clamp(1, 10),
                                        "设置灯光亮度",
                                    );
                                }
                                Command::SetLightTone(b) => {
                                    self.write_param_and_update(
                                        PARAM_LIGHT_TONE,
                                        u8::from(b),
                                        "设置灯光提示音",
                                    );
                                }
                                Command::SetChannelPrompt(b) => {
                                    self.write_param_and_update(
                                        PARAM_CHANNEL_PROMPT_FLAG,
                                        u8::from(b),
                                        "设置通道提示音",
                                    );
                                }
                                Command::SetChannelPromptLevel(l) => {
                                    self.write_param_and_update(
                                        PARAM_CHANNEL_PROMPT_VOL,
                                        l.min(2),
                                        "设置通道提示音大小",
                                    );
                                }
                                Command::SetPowerNotice(b) => {
                                    // 142 极性按 1开0关实现，如真机实测相反再调
                                    self.write_param_and_update(
                                        PARAM_POWER_NOTICE,
                                        u8::from(b),
                                        "设置开机/关机提示音",
                                    );
                                }
                                Command::SetVolume(_) | Command::SetChannel(_) | Command::Reconnect | Command::RefreshState | Command::SetEq(_) => {
                                }
                                Command::Shutdown => break,
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn spawn_worker(
    cmd_rx: Receiver<Command>,
    event_tx: Sender<WorkerEvent>,
) -> std::thread::JoinHandle<()> {
    let builder = std::thread::Builder::new().name("hid-worker".into());
    match builder.spawn(move || Worker {
        cmd_rx,
        event_tx: event_tx.clone(),
        dev: None,
        state: DeviceState::default(),
        last_nonzero_volume: 5,
        last_written_volume: DeviceState::default().volume,
        pending_volume: None,
        pending_eq: None,
        last_sent_eq: DeviceState::default().eq,
        backoff: INITIAL_BACKOFF,
        next_reconnect: None,
        last_connect_attempt: Instant::now() - Duration::from_secs(5),
        last_known_paths: Vec::new(),
        last_path_check: Instant::now(),
        consecutive_query_failures: 0,
        was_win_visible: true,
    }.run()) {
        Ok(h) => h,
        Err(_) => std::thread::spawn(|| {}),
    }
}

/// 查找正在运行的官方 Xiaomi C-HUB 主进程 PID（排除自身进程）。
#[cfg(windows)]
pub fn find_official_c_hub_pids() -> Vec<u32> {
    let mut out = Vec::new();
    // SAFETY: ToolHelp 快照接口按系统约定调用，失败时不解引用无效句柄。
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case("Xiaomi C-HUB.exe")
                    && entry.th32ProcessID != std::process::id()
                    && entry.th32ProcessID != 0
                {
                    out.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

/// 结束指定 PID 进程，返回错误信息字符串。
#[cfg(windows)]
pub fn terminate_processes(pids: &[u32]) -> Result<(), String> {
    let mut failed: Vec<String> = Vec::new();
    let self_pid = std::process::id();
    for &pid in pids {
        if pid == 0 || pid == self_pid {
            failed.push(format!("{pid}(跳过无效或自身 PID)"));
            continue;
        }
        // SAFETY: 句柄仅在成功打开后使用，最后统一 CloseHandle。
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                failed.push(format!("{pid}(打开进程失败)"));
                continue;
            }
            let ok = TerminateProcess(h, 1);
            CloseHandle(h);
            if ok == 0 {
                failed.push(format!("{pid}(终止失败或进程已退出)"));
            }
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("结束官方 C-HUB 进程失败：{}", failed.join("、")))
    }
}

#[cfg(windows)]
fn is_main_window_visible() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, IsWindowVisible, GetWindowThreadProcessId};
    unsafe extern "system" fn cb(hwnd: windows_sys::Win32::Foundation::HWND, lparam: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::core::BOOL {
        let state = &mut *(lparam as *mut (u32, bool));
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW};
        let is_tool = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize) != 0;
        if pid == state.0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && !is_tool {
            // 只统计有可见标题栏的主窗口，忽略隐藏消息窗口（我们的主窗口即使隐藏，IsWindowVisible 已为 false）
            state.1 = true;
            return 0;
        }
        1
    }
    unsafe {
        let mut st = (std::process::id(), false);
        EnumWindows(Some(cb), &mut st as *mut (u32, bool) as windows_sys::Win32::Foundation::LPARAM);
        st.1
    }
}
#[cfg(target_os = "macos")]
pub(crate) static WINDOW_VISIBLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

#[cfg(target_os = "macos")]
fn is_main_window_visible() -> bool {
    WINDOW_VISIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_os = "macos")]
pub fn find_official_c_hub_pids() -> Vec<u32> {
    Vec::new()
}

#[cfg(target_os = "macos")]
pub fn terminate_processes(_: &[u32]) -> Result<(), String> {
    Err("请手动退出占用音箱的应用".into())
}
