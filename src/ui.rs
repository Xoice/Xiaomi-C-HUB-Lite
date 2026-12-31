//! egui 主界面（中文、暗色主题、无边框标题栏）。
use std::sync::Arc;
use std::time::{Duration, Instant};
use crossbeam_channel::{Receiver, Sender};
use egui::{
    Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Vec2, ViewportCommand,
};
#[cfg(windows)]
use windows_sys::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use crate::types::{AppConfig, Command, DeviceState, LightEffect, SoundPreset, TrayAction, WorkerEvent};
// 全局暗色主题 Tokens
const CANVAS: Color32 = Color32::from_rgb(18, 21, 24); // #121518
const SURFACE: Color32 = Color32::from_rgb(25, 29, 34); // #191D22
const ELEVATED: Color32 = Color32::from_rgb(34, 40, 48); // #222830
const TITLE_BG: Color32 = Color32::from_rgb(21, 25, 30); // #15191E
const BORDER: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20); // 白色 8%
const ACCENT: Color32 = Color32::from_rgb(111, 168, 200); // #6FA8C8
const ACCENT_FILL: Color32 = Color32::from_rgba_premultiplied(14, 20, 24, 31); // 12% 透明
const TEXT_MAIN: Color32 = Color32::from_rgb(230, 234, 240); // #E6EAF0
const TEXT_SUB: Color32 = Color32::from_rgb(154, 164, 178); // #9AA4B2
const TEXT_DIM: Color32 = Color32::from_rgb(107, 118, 132); // #6B7684
const ONLINE: Color32 = Color32::from_rgb(76, 195, 138); // #4CC38A
const OFFLINE: Color32 = Color32::from_rgb(224, 108, 117); // #E06C75
const CLOSE_HOVER: Color32 = Color32::from_rgb(201, 79, 79); // #C94F4F
const LEFT_COL_W: f32 = 312.0;
const STATUS_BAR_H: f32 = 28.0;
const SP_XS: f32 = 4.0;
const SP_SM: f32 = 8.0;
const SP_MD: f32 = 16.0;
const SP_LG: f32 = 24.0;
const CARD_PAD: f32 = 20.0;
const EQ_COLLAPSED_H: f32 = 52.0;
const EQ_EXPANDED_H: f32 = 288.0;
const EQ_FREQ_LABELS: [&str; 10] = [
    "31Hz", "63Hz", "125Hz", "250Hz", "500Hz", "1kHz", "2kHz", "4kHz", "8kHz", "16kHz",
];
fn load_cjk_font(ctx: &egui::Context) {
    let candidates = [
        #[cfg(target_os = "macos")]
        "/System/Library/Fonts/STHeiti Light.ttc",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyhbd.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if bytes.is_empty() {
                continue;
            }
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("cjk".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "cjk".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}
fn configure_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.window_fill = CANVAS;
    style.visuals.panel_fill = CANVAS;
    style.visuals.extreme_bg_color = ELEVATED;
    style.visuals.faint_bg_color = SURFACE;
    style.visuals.code_bg_color = ELEVATED;
    style.visuals.override_text_color = Some(TEXT_MAIN);
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.slider_trailing_fill = true;
    style.visuals.selection.bg_fill = ACCENT;
    let corners = CornerRadius::same(6);
    style.visuals.widgets.noninteractive.bg_fill = CANVAS;
    style.visuals.widgets.noninteractive.weak_bg_fill = CANVAS;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
    style.visuals.widgets.noninteractive.corner_radius = corners;
    style.visuals.widgets.inactive.bg_fill = ELEVATED;
    style.visuals.widgets.inactive.weak_bg_fill = ELEVATED;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
    style.visuals.widgets.inactive.corner_radius = corners;
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 50, 60);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(42, 50, 60);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
    style.visuals.widgets.hovered.corner_radius = corners;
    style.visuals.widgets.active.bg_fill = ACCENT_FILL;
    style.visuals.widgets.active.weak_bg_fill = ACCENT_FILL;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, ACCENT);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
    style.visuals.widgets.active.corner_radius = corners;
    style.visuals.widgets.open.bg_fill = ELEVATED;
    style.visuals.widgets.open.weak_bg_fill = ELEVATED;
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_MAIN);
    style.visuals.widgets.open.corner_radius = corners;
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.scroll.bar_width = 5.0;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
    ctx.set_style(style);
}
#[cfg(target_os = "macos")]
fn current_memory_mb() -> Option<f32> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_taskinfo>() as i32;
    unsafe {
        let n = libc::proc_pidinfo(libc::getpid(), libc::PROC_PIDTASKINFO, 0, info.as_mut_ptr().cast(), size);
        (n == size).then(|| info.assume_init().pti_resident_size as f32 / 1048576.0)
    }
}

#[cfg(windows)]
fn current_memory_mb() -> Option<f32> {
    unsafe {
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) != 0 {
            Some(counters.WorkingSetSize as f32 / (1024.0 * 1024.0))
        } else {
            None
        }
    }
}
pub struct SpeakerApp {
    cmd_tx: Sender<Command>,
    event_rx: Receiver<WorkerEvent>,
    cfg: AppConfig,
    state: DeviceState,
    connected: bool,
    disconnect_reason: String,
    muted: bool,
    last_nonzero_volume: u8,
    status_note: Option<(String, Instant, bool)>, // (文本, 设置时间, 是否错误)
    // 滑块拖动节流状态
    dragging_volume: bool,
    pending_volume: u8,
    last_vol_sent: Option<(u8, Instant)>,
    pending_brightness: u8,
    dragging_brightness: bool,
    last_bri_sent: Option<(u8, Instant)>,
    // 均衡器折叠与拖动状态
    eq_expanded: bool,
    dragging_eq: bool,
    last_eq_sent: Option<Instant>,
    // 窗口与关闭
    quit_requested: bool,
    window_visible: bool,
    shutdown_sent: bool,
    last_cfg_save: Instant,
    // 冲突检测与内存
    conflict_pids: Vec<u32>,
    conflict_prompt_open: bool,
    conflict_ignored: bool,
    conflict_checked_once: bool,
    memory_mb: Option<f32>,
    last_mem_read: Instant,
}
impl SpeakerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        cmd_tx: Sender<Command>,
        event_rx: Receiver<WorkerEvent>,
        cfg: AppConfig,
    ) -> Self {
        load_cjk_font(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);
        // 初始化窗口大小 / 位置（主程序一般也会配置，这里兜底）
        let w = if cfg.window_size.0 > 400.0 {
            cfg.window_size.0
        } else {
            1040.0
        };
        let h = if cfg.window_size.1 > 300.0 {
            cfg.window_size.1
        } else {
            600.0
        };
        cc.egui_ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(w, h)));
        if let Some((x, y)) = cfg.window_pos {
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
        }
        let state = DeviceState::default();
        let last_nonzero_volume = if state.volume > 0 {
            state.volume
        } else {
            cfg.mute_restore_volume.max(1)
        };
        #[cfg(windows)]
        unsafe {
            apply_dwm_dark_frame();
        }
        Self {
            cmd_tx,
            event_rx,
            cfg,
            state,
            connected: false,
            disconnect_reason: "正在连接音箱…".to_owned(),
            muted: false,
            last_nonzero_volume,
            status_note: None,
            dragging_volume: false,
            pending_volume: 0,
            last_vol_sent: None,
            pending_brightness: 0,
            dragging_brightness: false,
            last_bri_sent: None,
            eq_expanded: false,
            dragging_eq: false,
            last_eq_sent: None,
            quit_requested: false,
            window_visible: true,
            shutdown_sent: false,
            last_cfg_save: Instant::now(),
            conflict_pids: Vec::new(),
            conflict_prompt_open: false,
            conflict_ignored: false,
            conflict_checked_once: false,
            memory_mb: current_memory_mb(),
            last_mem_read: Instant::now(),
        }
    }
    pub fn current_state(&self) -> (DeviceState, bool) {
        (self.state.clone(), self.muted)
    }
    pub fn window_visible(&self) -> bool {
        self.window_visible
    }
    pub fn wants_quit(&self) -> bool {
        self.quit_requested
    }
    fn send_cmd(&self, cmd: Command) {
        let _ = self.cmd_tx.send(cmd);
    }
    fn toggle_eq_expanded(&mut self, ctx: &egui::Context) {
        let delta_h = EQ_EXPANDED_H - EQ_COLLAPSED_H + SP_LG;
        self.eq_expanded = !self.eq_expanded;
        let signed_delta = if self.eq_expanded { delta_h } else { -delta_h };
        let (cur_size, outer_pos, monitor_size) = ctx.input(|i| {
            let v = i.viewport();
            let size = v.inner_rect.map(|r| r.size()).unwrap_or_else(|| self.cfg.window_size.into());
            (size, v.outer_rect.map(|r| r.min), v.monitor_size)
        });
        let max_h = monitor_size.map(|m| (m.y - 64.0).max(620.0)).unwrap_or(1440.0);
        let new_h = (cur_size.y + signed_delta).clamp(620.0, max_h);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(cur_size.x, new_h)));
        // 展开后若底边超出屏幕工作区，尽量把窗口上移保持在屏幕内
        if let (Some(pos), Some(mon)) = (outer_pos, monitor_size) {
            let max_bottom = mon.y - 16.0;
            if pos.y + new_h > max_bottom {
                let new_y = (max_bottom - new_h).max(8.0);
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(pos.x, new_y)));
            }
        }
        self.dragging_eq = false;
        ctx.request_repaint();
    }
    fn is_muted(&self) -> bool {
        self.muted || self.state.volume == 0
    }
    fn apply_volume(&mut self, v: u8) {
        let v = v.min(16);
        self.state.volume = v;
        if v > 0 {
            self.muted = false;
            self.last_nonzero_volume = v;
            self.cfg.mute_restore_volume = v;
        } else {
            self.muted = true;
        }
    }
    fn toggle_mute(&mut self) {
        let _ = self.cmd_tx.send(Command::ToggleMute);
        if self.is_muted() {
            let restore = if self.cfg.mute_restore_volume > 0 {
                self.cfg.mute_restore_volume
            } else {
                self.last_nonzero_volume.max(1)
            };
            self.state.volume = restore.min(16);
            self.muted = false;
        } else {
            self.last_nonzero_volume = self.state.volume.max(1);
            self.cfg.mute_restore_volume = self.state.volume;
            self.state.volume = 0;
            self.muted = true;
        }
    }
    pub fn handle_tray_action(&mut self, action: TrayAction, ctx: &egui::Context) {
        match action {
            TrayAction::ToggleWindow => {
                let visible = self.window_visible;
                if visible {
                    self.window_visible = false;
                    set_window_visible(ctx, false, false);
                } else {
                    self.window_visible = true;
                    set_window_visible(ctx, true, true);
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
            }
            TrayAction::Quit => {
                self.quit_requested = true;
                self.shutdown();
                let _ = crate::config::save_config(&self.cfg);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            TrayAction::ToggleMute => {
                self.toggle_mute();
            }
            TrayAction::SetSoundPreset(id) => {
                self.state.sound_preset = id;
                let _ = self.cmd_tx.send(Command::SetSoundPreset(id));
            }
            TrayAction::ToggleLight => {
                let on = !self.state.rgb_light_on;
                self.state.rgb_light_on = on;
                let _ = self.cmd_tx.send(Command::SetLightOn(on));
            }
            TrayAction::SetVolume(v) => {
                let v = v.min(16);
                self.apply_volume(v);
                let _ = self.cmd_tx.send(Command::SetVolume(v));
            }
        }
        ctx.request_repaint();
    }
    pub fn shutdown(&mut self) {
        if !self.shutdown_sent {
            self.shutdown_sent = true;
            let _ = self.cmd_tx.send(Command::Shutdown);
        }
    }
    fn on_exit_impl(&mut self) {
        self.shutdown();
        let _ = crate::config::save_config(&self.cfg);
    }
    pub fn update_frame(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        {
            self.window_visible = WINDOW_SHOWN.load(std::sync::atomic::Ordering::Relaxed);
        }
        // 用系统真实窗口可见性同步内部标志（托盘直接回调恢复窗口时也能保持一致）

        // 窗口隐藏到托盘时：只消费 worker 事件更新内存缓存，不做任何 egui 绘制、不发任何重绘请求。
        // 这样事件循环在空闲时彻底进入 ControlFlow::Wait 睡眠，杜绝隐藏窗口下 OpenGL 空转占用 CPU。
        let is_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if (!self.window_visible || is_minimized) && !self.quit_requested {
            while let Ok(ev) = self.event_rx.try_recv() {
                match ev {
                    WorkerEvent::Connected(st) | WorkerEvent::StateUpdated(st) => {
                        if !self.dragging_volume {
                            self.state.volume = st.volume;
                            if st.volume > 0 {
                                self.muted = false;
                                self.last_nonzero_volume = st.volume;
                            } else {
                                self.muted = true;
                            }
                        }
                        if !self.dragging_brightness {
                            self.state.light_brightness = st.light_brightness.clamp(1, 10);
                        }
                        self.state.light_effect = st.light_effect;
                        self.state.light_tone = st.light_tone;
                        self.state.rgb_light_on = st.rgb_light_on;
                        self.state.sound_preset = st.sound_preset;
                        self.state.sound_tone = st.sound_tone;
                        self.state.tx_version = st.tx_version;
                        self.state.bt_version = st.bt_version;
                        self.state.rx_connected = st.rx_connected;
                        self.state.channel = st.channel;
                        self.state.pid = st.pid;
                        self.state.channel_prompt = st.channel_prompt;
                        self.state.channel_prompt_level = st.channel_prompt_level;
                        self.state.power_notice = st.power_notice;
                        if !self.dragging_eq {
                            self.state.eq = st.eq;
                        }
                        self.connected = true;
                    }
                    WorkerEvent::Disconnected(reason) => {
                        self.connected = false;
                        self.disconnect_reason = reason;
                    }
                    WorkerEvent::Error(msg) | WorkerEvent::Notice(msg) => {
                        self.status_note = Some((msg, Instant::now(), false));
                    }
                }
            }
            // 只检查官方冲突一次 & 托盘菜单点击事件（托盘事件通过 main.rs 处理，点击会发 request_repaint）
            #[cfg(windows)]
            if is_minimized {
                static LAST_TRIM_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                let last = LAST_TRIM_MS.load(std::sync::atomic::Ordering::Relaxed);
                if now_ms.saturating_sub(last) > 15_000 {
                    LAST_TRIM_MS.store(now_ms, std::sync::atomic::Ordering::Relaxed);
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        #[link(name = "psapi")]
                        unsafe extern "system" { fn EmptyWorkingSet(hProcess: *mut core::ffi::c_void) -> i32; }
                        unsafe { EmptyWorkingSet(windows_sys::Win32::System::Threading::GetCurrentProcess()); }
                    });
                }
            }
            if !self.conflict_checked_once {
                self.conflict_checked_once = true;
                self.check_official_conflicts(false);
            }
            return;
        }
        let _ = frame;
        let now = Instant::now();
        // 1. 消费 worker 事件
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                WorkerEvent::Connected(st) => {
                    self.connected = true;
                    self.disconnect_reason.clear();
                    if !self.dragging_volume {
                        self.state.volume = st.volume;
                        if st.volume > 0 {
                            self.muted = false;
                            self.last_nonzero_volume = st.volume;
                        } else {
                            self.muted = true;
                        }
                    }
                    if !self.dragging_brightness {
                        self.state.light_brightness = st.light_brightness.clamp(1, 10);
                    }
                    self.state.light_effect = st.light_effect;
                    self.state.light_tone = st.light_tone;
                    self.state.rgb_light_on = st.rgb_light_on;
                    self.state.sound_preset = st.sound_preset;
                    self.state.sound_tone = st.sound_tone;
                    self.state.tx_version = st.tx_version;
                    self.state.bt_version = st.bt_version;
                    self.state.rx_connected = st.rx_connected;
                    self.state.channel = st.channel;
                    self.state.pid = st.pid;
                    self.state.channel_prompt = st.channel_prompt;
                    self.state.channel_prompt_level = st.channel_prompt_level;
                    self.state.power_notice = st.power_notice;
                    if !self.dragging_eq {
                        self.state.eq = st.eq;
                    }
                }
                WorkerEvent::StateUpdated(st) => {
                    if !self.dragging_volume {
                        self.state.volume = st.volume;
                        if st.volume > 0 {
                            self.muted = false;
                            self.last_nonzero_volume = st.volume;
                        } else {
                            self.muted = true;
                        }
                    }
                    if !self.dragging_brightness {
                        self.state.light_brightness = st.light_brightness.clamp(1, 10);
                    }
                    self.state.light_effect = st.light_effect;
                    self.state.light_tone = st.light_tone;
                    self.state.rgb_light_on = st.rgb_light_on;
                    self.state.sound_preset = st.sound_preset;
                    self.state.sound_tone = st.sound_tone;
                    self.state.tx_version = st.tx_version;
                    self.state.bt_version = st.bt_version;
                    self.state.rx_connected = st.rx_connected;
                    self.state.channel = st.channel;
                    self.state.pid = st.pid;
                    self.state.channel_prompt = st.channel_prompt;
                    self.state.channel_prompt_level = st.channel_prompt_level;
                    self.state.power_notice = st.power_notice;
                    if !self.dragging_eq {
                        self.state.eq = st.eq;
                    }
                }
                WorkerEvent::Disconnected(reason) => {
                    self.connected = false;
                    self.disconnect_reason = reason;
                }
                WorkerEvent::Error(msg) => {
                    self.status_note = Some((msg, Instant::now(), true));
                }
                WorkerEvent::Notice(msg) => {
                    self.status_note = Some((msg, Instant::now(), false));
                }
            }
            ctx.request_repaint();
        }
        if self.status_note.as_ref().is_some_and(|(_, t, _)| t.elapsed() > Duration::from_secs(8)) {
            self.status_note = None;
        }
        // 2. 首次启动冲突检测
        if !self.conflict_checked_once {
            self.conflict_checked_once = true;
            self.check_official_conflicts(false);
        }
        // 3. 内存占用每 2 秒刷新
        if self.last_mem_read.elapsed() >= Duration::from_secs(2) {
            self.memory_mb = current_memory_mb();
            self.last_mem_read = now;
        }
        // 4. 系统关闭请求处理：托盘常驻时隐藏到托盘；真正退出时不拦截
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.quit_requested {
            self.window_visible = false;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            set_window_visible(ctx, false, false);
        }
        // 5. 保存窗口位置/大小（非最小化且非最大化）
        let (minimized, maximized, outer_rect) = ctx.input(|i| {
            let v = i.viewport();
            (v.minimized.unwrap_or(false), v.maximized.unwrap_or(false), v.outer_rect)
        });
        if !minimized && !maximized && self.last_cfg_save.elapsed() >= Duration::from_secs(3) {
            self.last_cfg_save = now;
            if let Some(rect) = outer_rect {
                let w = rect.width();
                let h = rect.height();
                if w >= 400.0 && h >= 300.0 && w.is_finite() && h.is_finite() {
                    let pos = (rect.min.x, rect.min.y);
                    let size = (w, h);
                    if self.cfg.window_pos != Some(pos) || (self.cfg.window_size.0 - w).abs() > 1.0 || (self.cfg.window_size.1 - h).abs() > 1.0 {
                        self.cfg.window_pos = Some(pos);
                        self.cfg.window_size = size;
                        let _ = crate::config::save_config(&self.cfg);
                    }
                }
            }
        }
        // 6. 绘制主界面
        self.draw_ui(ctx);
        // 7. 重绘策略：隐藏时低频，平时 500ms
        let visible = self.window_visible;
        if !visible {
            ctx.request_repaint_after(Duration::from_secs(5));
        } else if self.dragging_volume || self.dragging_brightness || self.dragging_eq {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
    fn check_official_conflicts(&mut self, manual: bool) {
        let pids = crate::worker::find_official_c_hub_pids();
        if !pids.is_empty() {
            self.conflict_pids = pids;
            self.conflict_prompt_open = true;
        } else if manual {
            self.conflict_pids.clear();
            self.status_note = Some(("未发现官方控制程序冲突".to_owned(), Instant::now(), false));
        }
    }
    fn draw_ui(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar_panel")
            .exact_height(32.0)
            .frame(Frame::NONE.fill(CANVAS).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                self.draw_titlebar(ui, ctx);
            });
        egui::TopBottomPanel::bottom("status_bar_panel")
            .exact_height(STATUS_BAR_H)
            .frame(Frame::NONE.fill(CANVAS).inner_margin(Margin::symmetric(SP_LG as i8, 0)))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(r.min.x, r.top()), Pos2::new(r.right(), r.top())],
                    Stroke::new(1.0_f32, BORDER),
                );
                ui.horizontal_centered(|ui| {
                    let (msg, col) = if let Some((msg, _, is_err)) = &self.status_note {
                        (msg.clone(), if *is_err { OFFLINE } else { TEXT_SUB })
                    } else if !self.connected {
                        ("状态：未连接 · 后台待命".to_owned(), TEXT_DIM)
                    } else {
                        ("状态：正常 · 500ms 同步旋钮".to_owned(), TEXT_SUB)
                    };
                    ui.label(RichText::new(msg).size(11.5).color(col));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("旋钮实时同步 · 托盘零轮询").size(11.5).color(TEXT_DIM));
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(CANVAS).inner_margin(Margin::symmetric(SP_LG as i8, SP_MD as i8)))
            .show(ctx, |ui| {
                self.draw_status_strip(ui);
                ui.add_space(SP_LG);
                let avail = ui.available_size();
                let body_h = avail.y.max(200.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(avail.x, body_h),
                    egui::Layout::left_to_right(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = SP_LG;
                        ui.allocate_ui_with_layout(
                            Vec2::new(LEFT_COL_W, body_h),
                            egui::Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = SP_MD;
                                ui.set_width(LEFT_COL_W);
                                let input_card_h = 184.0_f32;
                                let vol_card_h = (body_h - input_card_h - SP_MD).max(260.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(LEFT_COL_W, vol_card_h),
                                    egui::Layout::top_down(Align::Min),
                                    |ui| { self.draw_volume_card(ui, vol_card_h); },
                                );
                                ui.allocate_ui_with_layout(
                                    Vec2::new(LEFT_COL_W, input_card_h),
                                    egui::Layout::top_down(Align::Min),
                                    |ui| { self.draw_input_card(ui, input_card_h, LEFT_COL_W); },
                                );
                            },
                        );
                        let right_w = ui.available_width().max(200.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, body_h),
                            egui::Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = SP_LG;
                                ui.set_width(right_w);
                                let sound_h = 164.0_f32.min(body_h * 0.4);
                                let eq_slot_h = if self.eq_expanded { EQ_EXPANDED_H } else { EQ_COLLAPSED_H };
                                let light_h = (body_h - sound_h - eq_slot_h - 2.0 * SP_LG).max(180.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, sound_h),
                                    egui::Layout::top_down(Align::Min),
                                    |ui| { self.draw_sound_card(ui, sound_h, right_w); },
                                );
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, eq_slot_h),
                                    egui::Layout::top_down(Align::Min),
                                    |ui| { self.draw_eq_card(ui, eq_slot_h, right_w); },
                                );
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, light_h),
                                    egui::Layout::top_down(Align::Min),
                                    |ui| { self.draw_light_card(ui, light_h, right_w); },
                                );
                            },
                        );
                    },
                );
            });
        self.draw_conflict_window(ctx);
    }
    fn draw_titlebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let full_w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(full_w, 32.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::ZERO, TITLE_BG);
        ui.painter().line_segment(
            [Pos2::new(rect.min.x, rect.max.y), Pos2::new(rect.max.x, rect.max.y)],
            Stroke::new(1.0_f32, BORDER),
        );
        // 左侧小音箱图标
        let icon_c = Pos2::new(rect.min.x + 18.0, rect.center().y);
        let icon_rect = Rect::from_center_size(icon_c, Vec2::new(11.0, 15.0));
        ui.painter().rect_stroke(icon_rect, CornerRadius::same(2), Stroke::new(1.2_f32, ACCENT), StrokeKind::Inside);
        ui.painter().circle_filled(Pos2::new(icon_c.x, icon_c.y + 2.5), 2.2, ACCENT);
        ui.painter().circle_filled(Pos2::new(icon_c.x, icon_c.y - 3.5), 1.2, ACCENT);
        ui.painter().text(
            Pos2::new(rect.min.x + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            "小米音箱控制",
            FontId::proportional(13.5),
            TEXT_MAIN,
        );
        // 右侧三个窗口控制按钮（从右往左）
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let btn_size = Vec2::new(40.0, 32.0);
        let mut bx = rect.max.x;
        let mut buttons = Vec::new();
        for id in ["close", "max", "min"] {
            bx -= btn_size.x;
            let brect = Rect::from_min_size(Pos2::new(bx, rect.min.y), btn_size);
            let resp = ui.interact(brect, ui.id().with(id), Sense::click());
            buttons.push((id, brect, resp));
        }
        // 标题栏拖拽区域（不含按钮）
        let drag_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 150.0, rect.min.y),
            Pos2::new(bx, rect.max.y),
        );
        if drag_rect.width() > 0.0 {
            let drag_resp = ui.interact(drag_rect, ui.id().with("title_drag"), Sense::click_and_drag());
            if drag_resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag_resp.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
            }
            if drag_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Default);
            }
        }
        for (id, brect, resp) in buttons {
            let hovered = resp.hovered();
            let fill = match (id, hovered) {
                ("close", true) => CLOSE_HOVER,
                (_, true) => ELEVATED,
                _ => Color32::TRANSPARENT,
            };
            if fill != Color32::TRANSPARENT {
                ui.painter().rect_filled(brect, CornerRadius::ZERO, fill);
            }
            let col = if hovered && id == "close" { Color32::WHITE } else { TEXT_SUB };
            let c = brect.center();
            match id {
                "close" => {
                    let d = 5.0;
                    ui.painter().line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], Stroke::new(1.3_f32, col));
                    ui.painter().line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], Stroke::new(1.3_f32, col));
                    if resp.clicked() {
                        self.window_visible = false;
                        set_window_visible(ctx, false, false);
                    }
                }
                "max" => {
                    if is_max {
                        let r1 = Rect::from_center_size(c + Vec2::new(1.5, -1.5), Vec2::new(8.0, 8.0));
                        ui.painter().rect_stroke(r1, CornerRadius::ZERO, Stroke::new(1.1_f32, col), StrokeKind::Inside);
                        let r2 = Rect::from_center_size(c + Vec2::new(-1.0, 1.0), Vec2::new(8.0, 8.0));
                        ui.painter().rect_filled(r2, CornerRadius::ZERO, if hovered { ELEVATED } else { TITLE_BG });
                        ui.painter().rect_stroke(r2, CornerRadius::ZERO, Stroke::new(1.1_f32, col), StrokeKind::Inside);
                    } else {
                        let r = Rect::from_center_size(c, Vec2::new(10.0, 10.0));
                        ui.painter().rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.1_f32, col), StrokeKind::Inside);
                    }
                    if resp.clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                    }
                }
                _ => {
                    ui.painter().line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)], Stroke::new(1.3_f32, col));
                    if resp.clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                }
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }
    fn draw_status_strip(&mut self, ui: &mut egui::Ui) {
        let strip_h = 36.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), strip_h), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(8), SURFACE);
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        let mut s_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(SP_MD, 0.0)))
                .layout(egui::Layout::left_to_right(Align::Center)),
        );
        s_ui.spacing_mut().item_spacing.x = SP_SM;
        let dot_color = if self.connected { ONLINE } else { OFFLINE };
        let (dot_rect, _) = s_ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
        s_ui.painter().circle_filled(dot_rect.center(), 4.0, dot_color);
        if self.connected {
            let mode_name = match self.state.channel {
                0 => "USB 模式",
                1 => "蓝牙模式",
                2 => "AUX 模式",
                3 => "混音模式",
                _ => "USB 模式",
            };
            let conn_label = format!("已连接 · {} (HID MI_04 · PID {:04X})", mode_name, self.state.pid);
            s_ui.label(RichText::new(conn_label).size(12.5).color(TEXT_MAIN));
        } else {
            let reason: String = self.disconnect_reason.chars().take(28).collect();
            s_ui.label(RichText::new(format!("未连接 · {}", if reason.is_empty() { "设备不可用" } else { &reason }))
                .size(12.5).color(TEXT_SUB));
        }
        s_ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = SP_MD;
            let mem_text = match self.memory_mb {
                Some(mb) => format!("内存 {:.1} MB", mb),
                None => "内存 -- MB".to_owned(),
            };
            ui.label(RichText::new(mem_text).size(11.5).color(TEXT_DIM));
            if self.connected {
                let mut fw_parts = Vec::new();
                if self.state.tx_version > 0 { fw_parts.push(format!("TX V{}", self.state.tx_version)); }
                if self.state.bt_version > 0 { fw_parts.push(format!("BT V{}", self.state.bt_version)); }
                if !fw_parts.is_empty() {
                    ui.label(RichText::new(format!("固件 {}", fw_parts.join(" · "))).size(11.5).color(TEXT_DIM));
                }
            } else if ui.add(small_button("立即重连")).clicked() {
                let _ = self.cmd_tx.send(Command::Reconnect);
            }
            if ui.add(small_button("检测冲突")).clicked() {
                self.check_official_conflicts(true);
            }
        });
    }
    fn draw_card_header(ui: &mut egui::Ui, title: &str, right_hint: &str) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(15.0).color(TEXT_MAIN).strong());
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if !right_hint.is_empty() {
                    ui.label(RichText::new(right_hint).size(12.0).color(TEXT_DIM));
                }
            });
        });
    }
    fn draw_volume_card(&mut self, ui: &mut egui::Ui, card_h: f32) {
        card_frame().show(ui, |ui| {
            let inner_w = ui.available_width().max(100.0);
            ui.set_width(inner_w);
            ui.set_min_height((card_h - 2.0 * CARD_PAD - 2.0).max(120.0));
            ui.spacing_mut().item_spacing = Vec2::new(SP_SM, SP_SM);
            Self::draw_card_header(ui, "音量", "17 档");
            ui.add_space(SP_XS);
            let percent = self.state.volume_percent();
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("{percent}%")).size(48.0)
                    .color(if self.is_muted() { TEXT_DIM } else { TEXT_MAIN }).strong());
            });
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("第 {} / 16 档", self.state.volume.min(16))).size(12.5).color(TEXT_SUB));
            });
            ui.add_space(SP_MD);
            // 竖向音量条（17 档刻度）；下方预留静音/分隔/输入源/通道提示音/设备信息高度
            let area_w = ui.available_width();
            let card_inner_h = (card_h - 2.0 * CARD_PAD - 2.0).max(100.0);
            let slider_h = (card_inner_h - 156.0).clamp(90.0, 220.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(area_w, slider_h), Sense::click_and_drag());
            let vol = self.state.volume.min(16) as i32;
            if resp.drag_started() || resp.dragged() || resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let top_pad = 10.0_f32;
                    let usable_h = (rect.height() - top_pad * 2.0).max(1.0);
                    let frac = 1.0 - ((pos.y - rect.min.y - top_pad) / usable_h).clamp(0.0, 1.0);
                    let v = (frac * 16.0).round().clamp(0.0, 16.0) as u8;
                    self.dragging_volume = true;
                    self.apply_volume(v);
                    self.pending_volume = v;
                    let should_send = match self.last_vol_sent {
                        Some((lv, t)) => lv != v && t.elapsed() >= Duration::from_millis(100),
                        None => true,
                    };
                    if should_send {
                        self.send_cmd(Command::SetVolume(v));
                        self.last_vol_sent = Some((v, Instant::now()));
                    }
                    ui.ctx().request_repaint();
                }
            }
            if resp.clicked() || resp.drag_stopped() {
                self.dragging_volume = false;
                self.send_cmd(Command::SetVolume(self.state.volume.min(16)));
                self.last_vol_sent = Some((self.state.volume.min(16), Instant::now()));
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            // 绘制音量轨道与 17 条刻度线
            let cx = rect.center().x;
            let track_w = 64.0;
            let track_rect = Rect::from_center_size(rect.center(), Vec2::new(track_w, slider_h));
            ui.painter().rect_filled(track_rect, CornerRadius::same(6), Color32::from_rgb(20, 24, 29));
            ui.painter().rect_stroke(track_rect, CornerRadius::same(6), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            let top_pad = 10.0;
            let usable_h = slider_h - top_pad * 2.0;
            for i in 0..=16 {
                let y = rect.max.y - top_pad - (i as f32 / 16.0) * usable_h;
                let active = i <= vol;
                let is_major = i % 4 == 0 || i == 16;
                let len = if i == vol { 34.0 } else if is_major { 30.0 } else { 22.0 };
                let thick = if i == vol { 2.6_f32 } else { 2.0_f32 };
                let col = if i == vol {
                    ACCENT
                } else if active {
                    Color32::from_rgba_unmultiplied(111, 168, 200, 165)
                } else {
                    ELEVATED
                };
                ui.painter().line_segment(
                    [Pos2::new(cx - len / 2.0, y), Pos2::new(cx + len / 2.0, y)],
                    Stroke::new(thick, col),
                );
            }
            // 左侧百分比参考刻度（0 / 50 / 100）
            ui.painter().text(
                Pos2::new(track_rect.min.x - 8.0, rect.min.y + top_pad),
                Align2::RIGHT_CENTER,
                "100",
                FontId::proportional(10.0),
                TEXT_DIM,
            );
            ui.painter().text(
                Pos2::new(track_rect.min.x - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                "50",
                FontId::proportional(10.0),
                TEXT_DIM,
            );
            ui.painter().text(
                Pos2::new(track_rect.min.x - 8.0, rect.max.y - top_pad),
                Align2::RIGHT_CENTER,
                "0",
                FontId::proportional(10.0),
                TEXT_DIM,
            );
            ui.add_space(SP_MD);
            // 静音按钮
            let muted = self.is_muted();
            let label = if muted { "取消静音" } else { "静音" };
            let btn_w = (ui.available_width() - 32.0).min(220.0);
            let btn_rect_opt: Option<Rect> = ui
                .horizontal(|ui| {
                    let total_w = ui.available_width();
                    ui.add_space(((total_w - btn_w) / 2.0).max(0.0));
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(btn_w, 40.0), Sense::hover());
                    Some(rect)
                })
                .inner;
            if let Some(brect) = btn_rect_opt {
                let bresp = ui.interact(brect, ui.id().with("mute_btn"), Sense::click());
                let bg = if muted {
                    ACCENT_FILL
                } else if bresp.hovered() {
                    Color32::from_rgb(42, 50, 60)
                } else {
                    ELEVATED
                };
                let stroke = if muted { Stroke::new(1.4_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) };
                ui.painter().rect_filled(brect, CornerRadius::same(6), bg);
                ui.painter().rect_stroke(brect, CornerRadius::same(6), stroke, StrokeKind::Inside);
                // 小喇叭图标
                let sp = Pos2::new(brect.center().x - 44.0, brect.center().y);
                let icon_col = if muted { ACCENT } else { TEXT_SUB };
                ui.painter().line_segment([sp + Vec2::new(-6.0, -2.5), sp + Vec2::new(-3.0, -2.5)], Stroke::new(1.5_f32, icon_col));
                ui.painter().line_segment([sp + Vec2::new(-3.0, -2.5), sp + Vec2::new(1.0, -5.5)], Stroke::new(1.5_f32, icon_col));
                ui.painter().line_segment([sp + Vec2::new(1.0, -5.5), sp + Vec2::new(1.0, 5.5)], Stroke::new(1.5_f32, icon_col));
                ui.painter().line_segment([sp + Vec2::new(1.0, 5.5), sp + Vec2::new(-3.0, 2.5)], Stroke::new(1.5_f32, icon_col));
                ui.painter().line_segment([sp + Vec2::new(-3.0, 2.5), sp + Vec2::new(-6.0, 2.5)], Stroke::new(1.5_f32, icon_col));
                if muted {
                    ui.painter().line_segment([sp + Vec2::new(3.5, -3.0), sp + Vec2::new(7.0, 3.0)], Stroke::new(1.4_f32, icon_col));
                    ui.painter().line_segment([sp + Vec2::new(3.5, 3.0), sp + Vec2::new(7.0, -3.0)], Stroke::new(1.4_f32, icon_col));
                } else {
                    ui.painter().line_segment([sp + Vec2::new(3.5, -3.0), sp + Vec2::new(5.5, 0.0)], Stroke::new(1.3_f32, icon_col));
                    ui.painter().line_segment([sp + Vec2::new(5.5, 0.0), sp + Vec2::new(3.5, 3.0)], Stroke::new(1.3_f32, icon_col));
                }
                ui.painter().text(
                    Pos2::new(brect.center().x + 6.0, brect.center().y),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(13.5),
                    if muted { ACCENT } else { TEXT_MAIN },
                );
                if bresp.clicked() {
                    self.toggle_mute();
                }
            }
        });
    }
    fn draw_input_card(&mut self, ui: &mut egui::Ui, card_h: f32, width: f32) {
        card_frame().show(ui, |ui| {
            let inner_w = (width - 2.0 * CARD_PAD).max(120.0);
            ui.set_width(inner_w);
            ui.set_min_height((card_h - 2.0 * CARD_PAD - 2.0).max(100.0));
            ui.spacing_mut().item_spacing = Vec2::new(SP_SM, SP_SM);
            Self::draw_card_header(ui, "输入与提示", "");
            ui.add_space(SP_XS);
            // 输入源按钮行（同组 8px 间距）
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP_SM;
                ui.label(RichText::new("输入源").size(12.0).color(TEXT_SUB));
                ui.add_space(SP_XS);
                for (ch_id, name) in [(0u8, "USB"), (1u8, "蓝牙"), (2u8, "AUX")] {
                    let selected = self.state.channel == ch_id as usize;
                    let btn = egui::Button::new(
                        RichText::new(name).size(12.0).color(if selected { TEXT_MAIN } else { TEXT_SUB }),
                    )
                    .fill(if selected { ACCENT_FILL } else { ELEVATED })
                    .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { BORDER }))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(48.0, 28.0));
                    if ui.add(btn).clicked() && !selected {
                        self.state.channel = ch_id as usize;
                        self.send_cmd(Command::SetChannel(ch_id));
                    }
                }
            });
            ui.add_space(SP_SM);
            // 通道提示音行：标签 + 三档大小 + 右侧开关
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP_SM;
                ui.label(RichText::new("通道提示音").size(12.0).color(TEXT_SUB)).on_hover_text("开启后切换或接入通道时会语音播报（如“USB通道”），关闭即静音");
                ui.add_enabled_ui(self.state.channel_prompt, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SP_XS;
                        for (val, name) in [(0u8, "小"), (1u8, "默认"), (2u8, "大")] {
                            let selected = self.state.channel_prompt_level == val;
                            let btn = egui::Button::new(
                                RichText::new(name).size(11.0).color(if selected { TEXT_MAIN } else { TEXT_SUB }),
                            )
                            .fill(if selected { ACCENT_FILL } else { ELEVATED })
                            .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { BORDER }))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(Vec2::new(if val == 1 { 48.0 } else { 36.0 }, 28.0));
                            if ui.add(btn).clicked() && !selected {
                                self.state.channel_prompt_level = val;
                                self.send_cmd(Command::SetChannelPromptLevel(val));
                            }
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.state.channel_prompt, ui.id().with("channel_prompt")).clicked() {
                        self.state.channel_prompt = !self.state.channel_prompt;
                        self.send_cmd(Command::SetChannelPrompt(self.state.channel_prompt));
                    }
                });
            });
            // 底部剩余空间自然留白，不堆叠冗余文字
        });
    }
    fn draw_sound_card(&mut self, ui: &mut egui::Ui, height: f32, width: f32) {
        card_frame().show(ui, |ui| {
            let inner_w = (width - 2.0 * CARD_PAD).max(200.0);
            ui.set_width(inner_w);
            ui.set_min_height((height - 2.0 * CARD_PAD - 2.0).max(100.0));
            ui.spacing_mut().item_spacing = Vec2::new(SP_SM, SP_SM);
            let mut toggle_sound_tone = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("音效模式").size(15.0).color(TEXT_MAIN).strong());
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.state.sound_tone, ui.id().with("sound_tone")).clicked() {
                        toggle_sound_tone = true;
                    }
                    ui.add_space(SP_SM);
                    ui.label(RichText::new("音效提示音").size(12.0).color(TEXT_SUB));
                });
            });
            if toggle_sound_tone {
                self.state.sound_tone = !self.state.sound_tone;
                self.send_cmd(Command::SetSoundTone(self.state.sound_tone));
            }
            ui.add_space(SP_XS);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP_SM;
                let avail_w = ui.available_width();
                let btn_w = ((avail_w - 4.0 * SP_SM) / 5.0).max(40.0);
                for preset in SoundPreset::ALL {
                    let selected = self.state.sound_preset == preset as u8;
                    if preset_button(ui, preset.label(), selected, btn_w, 36.0).clicked() {
                        self.state.sound_preset = preset as u8;
                        self.send_cmd(Command::SetSoundPreset(preset as u8));
                    }
                }
            });
            ui.add_space(SP_XS);
            ui.horizontal(|ui| {
                ui.label(RichText::new("开机/关机提示音").size(12.5).color(TEXT_SUB));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.state.power_notice, ui.id().with("power_notice")).clicked() {
                        self.state.power_notice = !self.state.power_notice;
                        self.send_cmd(Command::SetPowerNotice(self.state.power_notice));
                    }
                });
            });
        });
    }
    fn draw_eq_card(&mut self, ui: &mut egui::Ui, height: f32, width: f32) {
        if !self.eq_expanded {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            let resp = ui.interact(rect, ui.id().with("eq_expand_bar"), Sense::click());
            let bg = if resp.hovered() {
                Color32::from_rgb(29, 34, 40)
            } else {
                SURFACE
            };
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
            ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            ui.painter().text(
                Pos2::new(rect.min.x + CARD_PAD, rect.center().y),
                Align2::LEFT_CENTER,
                "均衡器",
                FontId::proportional(15.0),
                TEXT_MAIN,
            );
            ui.painter().text(
                Pos2::new(rect.min.x + CARD_PAD + 52.0, rect.center().y + 1.0),
                Align2::LEFT_CENTER,
                "10 段",
                FontId::proportional(11.0),
                TEXT_DIM,
            );
            let status = if self.state.eq.iter().all(|&v| v == 0) { "平直" } else { "自定义" };
            ui.painter().text(
                Pos2::new(rect.max.x - CARD_PAD - 24.0, rect.center().y),
                Align2::RIGHT_CENTER,
                status,
                FontId::proportional(12.0),
                TEXT_SUB,
            );
            draw_eq_triangle(ui, Pos2::new(rect.max.x - CARD_PAD - 10.0, rect.center().y), false, TEXT_SUB);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.toggle_eq_expanded(ui.ctx());
            }
            return;
        }

        card_frame().show(ui, |ui| {
            let inner_w = (width - 2.0 * CARD_PAD).max(200.0);
            ui.set_width(inner_w);
            ui.set_min_height((height - 2.0 * CARD_PAD - 2.0).max(100.0));
            ui.spacing_mut().item_spacing = Vec2::new(SP_SM, SP_SM);
            let mut do_reset = false;
            let mut do_collapse = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP_XS;
                ui.label(RichText::new("均衡器").size(15.0).color(TEXT_MAIN).strong());
                ui.label(RichText::new("10 段 · Hz").size(11.0).color(TEXT_DIM));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = SP_SM;
                    if ui.add(small_button("收起")).clicked() {
                        do_collapse = true;
                    }
                    let reset_resp = ui.add(small_button("重置"));
                    if reset_resp.clicked() {
                        do_reset = true;
                    }
                });
            });
            if do_reset {
                self.state.eq = [0; 10];
                self.last_eq_sent = Some(Instant::now());
                self.send_cmd(Command::SetEq([0; 10]));
            }
            if do_collapse {
                self.toggle_eq_expanded(ui.ctx());
                return;
            }
            ui.add_space(SP_XS);

            // 10 列竖向滑块区域（底部 32px 预留给频点标签，不与底部提示重叠）
            let area_h = 172.0_f32;
            let (area_rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, area_h), Sense::hover());
            let top_pad = 8.0_f32;
            let track_top = area_rect.min.y + top_pad;
            let track_bot = area_rect.max.y - 32.0;
            let usable_h = (track_bot - track_top).max(1.0);
            let mid_y = (track_top + track_bot) / 2.0;
            let col_w = inner_w / 10.0;
            let mut handle_pts = [Pos2::ZERO; 10];

            for idx in 0..10 {
                let enabled = idx >= 2 || self.state.rx_connected;
                let cx = area_rect.min.x + (idx as f32 + 0.5) * col_w;
                let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
                let hit_rect = Rect::from_min_max(
                    Pos2::new(area_rect.min.x + idx as f32 * col_w, area_rect.min.y),
                    Pos2::new(area_rect.min.x + (idx + 1) as f32 * col_w, track_bot),
                );
                let resp = ui.interact(hit_rect, ui.id().with(("eq_band", idx)), sense);

                if enabled && (resp.drag_started() || resp.dragged() || resp.clicked()) {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let frac = 1.0 - ((pos.y - track_top) / usable_h).clamp(0.0, 1.0);
                        let v = (frac * 12.0 - 6.0).round().clamp(-6.0, 6.0) as i8;
                        self.dragging_eq = true;
                        self.state.eq[idx] = v;
                        let should_send = match self.last_eq_sent {
                            Some(t) => t.elapsed() >= Duration::from_millis(80),
                            None => true,
                        };
                        if should_send {
                            self.send_cmd(Command::SetEq(self.state.eq));
                            self.last_eq_sent = Some(Instant::now());
                        }
                        ui.ctx().request_repaint();
                    }
                }
                if enabled && (resp.drag_stopped() || resp.clicked()) {
                    self.dragging_eq = false;
                    self.send_cmd(Command::SetEq(self.state.eq));
                    self.last_eq_sent = Some(Instant::now());
                }

                let val = self.state.eq[idx].clamp(-6, 6) as i32;
                let hy = track_bot - ((val + 6) as f32 / 12.0) * usable_h;
                handle_pts[idx] = Pos2::new(cx, hy);

                // 轨道与 0dB 中线
                let track_rect = Rect::from_min_max(
                    Pos2::new(cx - 3.0, track_top),
                    Pos2::new(cx + 3.0, track_bot),
                );
                ui.painter().rect_filled(track_rect, CornerRadius::same(3), Color32::from_rgb(20, 24, 29));
                ui.painter().rect_stroke(track_rect, CornerRadius::same(3), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
                let mid_col = if enabled { TEXT_DIM } else { ELEVATED };
                ui.painter().line_segment(
                    [Pos2::new(cx - 11.0, mid_y), Pos2::new(cx + 11.0, mid_y)],
                    Stroke::new(1.0_f32, mid_col),
                );

                // 0dB 到当前手柄的增益段
                let seg_top = hy.min(mid_y);
                let seg_bot = hy.max(mid_y);
                if seg_bot - seg_top > 0.5 {
                    let seg_col = if enabled {
                        ACCENT
                    } else {
                        Color32::from_rgba_unmultiplied(107, 118, 132, 110)
                    };
                    ui.painter().rect_filled(
                        Rect::from_min_max(Pos2::new(cx - 2.0, seg_top), Pos2::new(cx + 2.0, seg_bot)),
                        CornerRadius::ZERO,
                        seg_col,
                    );
                }

                // 手柄
                let handle_rect = Rect::from_center_size(Pos2::new(cx, hy), Vec2::new(24.0, 12.0));
                if enabled {
                    let fill = if resp.hovered() || resp.dragged() { ACCENT } else { ELEVATED };
                    ui.painter().rect_filled(handle_rect, CornerRadius::same(4), fill);
                    ui.painter().rect_stroke(handle_rect, CornerRadius::same(4), Stroke::new(1.2_f32, ACCENT), StrokeKind::Inside);
                    ui.painter().line_segment(
                        [Pos2::new(cx - 7.0, hy), Pos2::new(cx + 7.0, hy)],
                        Stroke::new(1.5_f32, if fill == ACCENT { CANVAS } else { ACCENT }),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                } else {
                    ui.painter().rect_filled(handle_rect, CornerRadius::same(4), Color32::from_rgb(40, 46, 54));
                    ui.painter().rect_stroke(handle_rect, CornerRadius::same(4), Stroke::new(1.0_f32, TEXT_DIM), StrokeKind::Inside);
                }

                let tip = if enabled {
                    format!("{} · {:+} dB（拖动调节，-6 ~ +6）", EQ_FREQ_LABELS[idx], val)
                } else {
                    format!("{} · 需连接低音炮后调节", EQ_FREQ_LABELS[idx])
                };
                resp.on_hover_text(tip);

                // 列底频点标签
                ui.painter().text(
                    Pos2::new(cx, area_rect.max.y - 14.0),
                    Align2::CENTER_CENTER,
                    EQ_FREQ_LABELS[idx],
                    FontId::proportional(11.0),
                    if enabled { TEXT_SUB } else { TEXT_DIM },
                );
            }

            // EQ 折线（叠在手柄上方，弱化不透明度避免遮挡读数）
            let line_col = Color32::from_rgba_unmultiplied(111, 168, 200, 90);
            for i in 0..9 {
                ui.painter().line_segment([handle_pts[i], handle_pts[i + 1]], Stroke::new(1.2_f32, line_col));
            }

            // 底部提示小字
            let hint = if self.state.rx_connected {
                "支持 -6 ~ +6 dB 调节 · 切换音效模式会覆盖当前均衡曲线"
            } else {
                "前 2 段（31/63Hz）需连接低音炮解锁 · 切换音效会覆盖曲线"
            };
            ui.label(RichText::new(hint).size(11.0).color(TEXT_DIM));
        });
    }
    fn draw_light_card(&mut self, ui: &mut egui::Ui, height: f32, width: f32) {
        card_frame().show(ui, |ui| {
            let inner_w = (width - 2.0 * CARD_PAD).max(200.0);
            ui.set_width(inner_w);
            ui.set_min_height((height - 2.0 * CARD_PAD - 2.0).max(0.0));
            ui.spacing_mut().item_spacing = Vec2::new(SP_SM, SP_SM);
            let light_toggle_id = ui.id().with("rgb_light_on");
            let lt_id = ui.id().with("light_tone");
            // 标题行：左标题，右「灯效开关 + 拨杆」
            ui.horizontal(|ui| {
                ui.label(RichText::new("灯光效果").size(15.0).color(TEXT_MAIN).strong());
                if !self.state.rgb_light_on {
                    ui.add_space(10.0);
                    ui.label(RichText::new("灯效已关闭").size(11.5).color(TEXT_DIM));
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.state.rgb_light_on, light_toggle_id).clicked() {
                        self.state.rgb_light_on = !self.state.rgb_light_on;
                        self.send_cmd(Command::SetLightOn(self.state.rgb_light_on));
                    }
                    ui.add_space(SP_SM);
                    ui.label(RichText::new("灯效开关").size(12.0).color(TEXT_SUB));
                });
            });
            ui.add_space(SP_SM);
            // 灯效子控件区（灯效关闭时禁用点击）
            ui.scope(|ui| {
                if !self.state.rgb_light_on {
                    ui.disable();
                }
                ui.spacing_mut().item_spacing = Vec2::new(SP_SM, SP_SM);
                let btn_w = ((inner_w - 2.0 * SP_SM) / 3.0).max(50.0);
                for row in 0..2 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SP_SM;
                        for col in 0..3 {
                            let effect = LightEffect::ALL[row * 3 + col];
                            let selected = self.state.light_effect == effect;
                            if preset_button(ui, effect.label(), selected, btn_w, 36.0).clicked() {
                                self.state.light_effect = effect;
                                self.send_cmd(Command::SetLightEffect(effect as u8));
                            }
                        }
                    });
                }
                ui.add_space(SP_SM);
                // 亮度行：自绘滑条拉满 + 百分比贴右
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SP_SM;
                    let (srect, _) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::hover());
                    let sc = srect.center();
                    ui.painter().circle_filled(sc, 4.0, ACCENT);
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::TAU / 8.0;
                        let dir = Vec2::new(a.cos(), a.sin());
                        ui.painter().line_segment([sc + dir * 6.0, sc + dir * 8.5], Stroke::new(1.3_f32, TEXT_SUB));
                    }
                    ui.label(RichText::new("亮度").size(13.0).color(TEXT_SUB));
                    let right_label_w = 48.0_f32;
                    let track_area_w = (ui.available_width() - right_label_w - SP_SM).max(60.0);
                    let (trect, resp) = ui.allocate_exact_size(Vec2::new(track_area_w, 26.0), Sense::click_and_drag());
                    let cy = trect.center().y;
                    let x0 = trect.left() + 2.0;
                    let x1 = trect.right() - 2.0;
                    let track_rect = Rect::from_min_max(Pos2::new(x0, cy - 3.0), Pos2::new(x1, cy + 3.0));
                    let mut display_bri = self.state.light_brightness.clamp(1, 10) as i32;
                    if resp.dragged() || resp.clicked() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                            display_bri = (t * 9.0 + 1.0).round() as i32;
                        }
                    }
                    let ratio = (display_bri as f32 - 1.0) / 9.0;
                    let fill_x = x0 + (x1 - x0) * ratio;
                    ui.painter().rect_filled(track_rect, CornerRadius::same(3), Color32::from_rgb(42, 50, 60));
                    let fill_rect = Rect::from_min_max(Pos2::new(x0, cy - 3.0), Pos2::new(fill_x.max(x0), cy + 3.0));
                    if fill_rect.width() > 0.5 {
                        ui.painter().rect_filled(fill_rect, CornerRadius::same(3), ACCENT);
                    }
                    ui.painter().circle_filled(Pos2::new(fill_x, cy), 7.0, Color32::from_rgba_unmultiplied(0, 0, 0, 80));
                    ui.painter().circle_filled(Pos2::new(fill_x, cy), 5.8, Color32::from_rgb(240, 246, 252));
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let new_bri = display_bri.clamp(1, 10) as u8;
                    if resp.dragged() {
                        self.dragging_brightness = true;
                        self.state.light_brightness = new_bri;
                        self.pending_brightness = new_bri;
                        let should_send = match self.last_bri_sent {
                            Some((lv, t)) => lv != new_bri && t.elapsed() >= Duration::from_millis(100),
                            None => true,
                        };
                        if should_send {
                            self.send_cmd(Command::SetLightBrightness(new_bri));
                            self.last_bri_sent = Some((new_bri, Instant::now()));
                        }
                    }
                    if resp.drag_stopped() {
                        self.dragging_brightness = false;
                        self.state.light_brightness = new_bri;
                        self.send_cmd(Command::SetLightBrightness(new_bri));
                        self.last_bri_sent = Some((new_bri, Instant::now()));
                    } else if resp.clicked() {
                        self.state.light_brightness = new_bri;
                        self.send_cmd(Command::SetLightBrightness(new_bri));
                        self.last_bri_sent = Some((new_bri, Instant::now()));
                    }
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_label_w, 26.0),
                        egui::Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(format!("{}%", self.state.light_brightness.clamp(1, 10) * 10))
                                    .size(12.5)
                                    .color(TEXT_MAIN),
                            );
                        },
                    );
                });
                ui.add_space(SP_SM);
                // 灯效提示音行：左标签，右拨杆
                ui.horizontal(|ui| {
                    ui.label(RichText::new("灯效提示音").size(12.5).color(TEXT_SUB));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.state.light_tone, lt_id).clicked() {
                            self.state.light_tone = !self.state.light_tone;
                            self.send_cmd(Command::SetLightTone(self.state.light_tone));
                        }
                    });
                });
            });
        });
    }
    fn draw_conflict_window(&mut self, ctx: &egui::Context) {
        if !self.conflict_prompt_open {
            return;
        }
        // 半透明遮罩
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("conflict_dim_layer"),
        ));
        painter.rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(140));
        let mut open = self.conflict_prompt_open;
        let mut close_window = false;
        egui::Window::new(RichText::new("检测到官方控制程序").color(TEXT_MAIN).size(15.0))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::NONE
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, ACCENT))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(
                    RichText::new(format!(
                        "检测到官方 Xiaomi C-HUB 正在后台运行（{} 个进程）。同时运行会争抢音箱 HID 通道，导致控制异常。",
                        self.conflict_pids.len()
                    ))
                    .size(13.0)
                    .color(TEXT_SUB),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("关闭官方程序并继续").color(Color32::WHITE).size(13.0))
                                .fill(ACCENT)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(180.0, 34.0)),
                        )
                        .clicked()
                    {
                        match crate::worker::terminate_processes(&self.conflict_pids) {
                            Ok(()) => {
                                let _ = self.cmd_tx.send(Command::Reconnect);
                                close_window = true;
                            }
                            Err(e) => {
                                self.status_note = Some((format!("结束官方进程失败：{e}"), Instant::now(), true));
                                close_window = true;
                            }
                        }
                    }
                    ui.add_space(8.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("暂不处理").color(TEXT_MAIN).size(13.0))
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(110.0, 34.0)),
                        )
                        .clicked()
                    {
                        close_window = true;
                    }
                });
            });
        if close_window || !open {
            self.conflict_prompt_open = false;
            self.conflict_ignored = true;
        }
    }
}
impl eframe::App for SpeakerApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.update_frame(ctx, frame);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.on_exit_impl();
    }
}
fn draw_eq_triangle(ui: &egui::Ui, center: Pos2, up: bool, col: Color32) {
    let pts = if up {
        vec![
            Pos2::new(center.x - 4.5, center.y + 2.5),
            Pos2::new(center.x + 4.5, center.y + 2.5),
            Pos2::new(center.x, center.y - 3.0),
        ]
    } else {
        vec![
            Pos2::new(center.x - 4.5, center.y - 2.5),
            Pos2::new(center.x + 4.5, center.y - 2.5),
            Pos2::new(center.x, center.y + 3.0),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}
fn card_frame() -> Frame {
    Frame::NONE
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(CARD_PAD as i8))
}
fn small_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_owned()).size(11.5).color(TEXT_SUB))
        .fill(ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(0.0, 24.0))
}
fn preset_button(ui: &mut egui::Ui, text: &str, selected: bool, width: f32, height: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let fill = if selected {
        ACCENT_FILL
    } else if resp.hovered() {
        Color32::from_rgb(42, 50, 60)
    } else {
        ELEVATED
    };
    let stroke = if selected {
        Stroke::new(1.5_f32, ACCENT)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(111, 168, 200, 120))
    } else {
        Stroke::new(1.0_f32, BORDER)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    ui.painter().rect_stroke(rect, CornerRadius::same(6), stroke, StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.5),
        if selected { TEXT_MAIN } else { TEXT_SUB },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}
fn toggle_switch(ui: &mut egui::Ui, on: bool, id: egui::Id) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 20.0), Sense::click());
    let bg = if on {
        ACCENT
    } else if resp.hovered() {
        Color32::from_rgb(48, 56, 68)
    } else {
        ELEVATED
    };
    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        if on { Stroke::new(1.0_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) },
        StrokeKind::Inside,
    );
    let knob_x = if on { rect.max.x - 10.0 } else { rect.min.x + 10.0 };
    ui.painter().circle_filled(
        Pos2::new(knob_x, rect.center().y),
        7.0,
        if on { Color32::WHITE } else { TEXT_SUB },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let _ = id;
    resp
}
#[cfg(windows)]
fn set_window_visible(_ctx: &egui::Context, visible: bool, focus: bool) {
    set_main_window_visible(visible, focus);
}

/// Windows 下最小化到托盘：最小化 + TOOLWINDOW（不在任务栏显示），避免 SW_HIDE 导致 OpenGL WM_PAINT/SwapBuffers 死循环。
#[cfg(windows)]
pub static WINDOW_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_main_window_visible(visible: bool, focus: bool) {
    WINDOW_SHOWN.store(visible, std::sync::atomic::Ordering::Relaxed);
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ShowWindow, SetForegroundWindow, SW_RESTORE, SW_MINIMIZE, SW_SHOW,
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
        WS_EX_TOOLWINDOW, WS_EX_APPWINDOW, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_NOACTIVATE, SWP_FRAMECHANGED,
    };
    let hwnd = current_window_handle();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if visible {
            // 恢复任务栏可见样式并还原最小化窗口
            let new_ex = (ex | WS_EX_APPWINDOW as isize) & !(WS_EX_TOOLWINDOW as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            if focus {
                SetForegroundWindow(hwnd);
            }
        } else {
            // 先隐藏任务栏按钮（TOOLWINDOW），再最小化窗口（保持 IsWindow 可见状态，杜绝隐藏窗口 GL WM_PAINT 风暴）
            let new_ex = (ex | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            ShowWindow(hwnd, SW_MINIMIZE);
            // 延迟 600ms 在后台线程回收一次工作集（等最小化动画与最后一帧提交完成），
            // 既避免 SW_HIDE 的 OpenGL WM_PAINT 死循环，又能把驱动缓存换出到磁盘，驻留物理内存降到几 MB。
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(600));
                #[link(name = "psapi")]
                unsafe extern "system" {
                    fn EmptyWorkingSet(hProcess: *mut core::ffi::c_void) -> i32;
                }
                EmptyWorkingSet(windows_sys::Win32::System::Threading::GetCurrentProcess());
            });
        }
    }
}

#[cfg(windows)]
fn current_window_handle() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetWindowTextW};
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        let found = &mut *(lparam as *mut *mut core::ffi::c_void);
        let mut buf = [0u16; 64];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 64);
        if n > 0 {
            let s = String::from_utf16_lossy(&buf[..n as usize]);
            if s == "小米音箱控制" {
                *found = hwnd;
                return 0;
            }
        }
        1
    }
    unsafe {
        let mut out: *mut core::ffi::c_void = std::ptr::null_mut();
        EnumThreadWindows(GetCurrentThreadId(), Some(enum_cb), &mut out as *mut _ as LPARAM);
        out as HWND
    }
}
#[cfg(windows)]
unsafe fn apply_dwm_dark_frame() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut core::ffi::c_void;
        fn GetProcAddress(h: *mut core::ffi::c_void, name: *const u8) -> *mut core::ffi::c_void;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> *mut core::ffi::c_void;
    }
    type DwmSetFn = unsafe extern "system" fn(*mut core::ffi::c_void, u32, *const core::ffi::c_void, u32) -> i32;
    let lib = LoadLibraryW("dwmapi.dll\0".encode_utf16().collect::<Vec<u16>>().as_ptr());
    if lib.is_null() {
        return;
    }
    let p = GetProcAddress(lib, b"DwmSetWindowAttribute\0".as_ptr());
    if p.is_null() {
        return;
    }
    let set_attr: DwmSetFn = std::mem::transmute(p);
    let hwnd = GetActiveWindow();
    if hwnd.is_null() {
        return;
    }
    let none_color: u32 = 0xFFFFFFFE; // DWMWA_COLOR_NONE
    set_attr(hwnd, 34, &none_color as *const u32 as *const _, 4); // DWMWA_BORDER_COLOR
}

#[cfg(target_os = "macos")]
fn set_window_visible(ctx: &egui::Context, visible: bool, focus: bool) {
    crate::worker::WINDOW_VISIBLE.store(visible, std::sync::atomic::Ordering::Relaxed);
    ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
    if focus {
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
}
