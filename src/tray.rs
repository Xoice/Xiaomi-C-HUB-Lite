//! 系统托盘图标与右键菜单。
use std::sync::Arc;

use crossbeam_channel::{unbounded, Receiver};
use tray_icon::{
    menu::{
        CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
    },
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

use crate::types::{DeviceState, SoundPreset, TrayAction};

pub struct TrayManager {
    tray: TrayIcon,
    mute_item: CheckMenuItem,
    light_item: CheckMenuItem,
    preset_items: Vec<CheckMenuItem>,
    // 菜单项 MenuId 到动作的映射，支持多次 poll_actions
    action_map: Vec<(MenuId, TrayAction)>,
    tray_event_rx: Receiver<TrayIconEvent>,
    menu_event_rx: Receiver<MenuEvent>,
}

impl TrayManager {
    /// 创建托盘图标和菜单；wake_ctx 用于事件到达时唤醒 egui 事件循环。
    pub fn build(wake_ctx: egui::Context) -> Result<Self, String> {
        Self::build_with_quit(wake_ctx, None)
    }

    /// quit_tx：一旦右键菜单点击“退出”，立即在此触发（不依赖主窗口重绘），保证隐藏状态也能秒退。
    pub fn build_with_quit(wake_ctx: egui::Context, quit_tx: Option<crossbeam_channel::Sender<()>>) -> Result<Self, String> {
        let menu = Menu::new();
        let toggle_item = MenuItem::new("显示 / 隐藏主面板", true, None);
        let mute_item = CheckMenuItem::new("静音", true, false, None);

        let volume_submenu = Submenu::new("快速音量", true);
        let volume_items = [
            ("音量：5 档 (约31%)", 5u8),
            ("音量：8 档 (50%)", 8u8),
            ("音量：12 档 (75%)", 12u8),
            ("音量：16 档 (100%)", 16u8),
        ];
        let mut action_map = vec![
            (toggle_item.id().clone(), TrayAction::ToggleWindow),
            (mute_item.id().clone(), TrayAction::ToggleMute),
        ];

        let mut menu_res = menu.append(&toggle_item);
        menu_res = menu_res.and_then(|_| menu.append(&PredefinedMenuItem::separator()));
        menu_res = menu_res.and_then(|_| menu.append(&mute_item));
        menu_res = menu_res.and_then(|_| menu.append(&volume_submenu));
        for (label, vol) in volume_items {
            let item = MenuItem::new(label, true, None);
            action_map.push((item.id().clone(), TrayAction::SetVolume(vol)));
            menu_res = menu_res.and_then(|_| volume_submenu.append(&item));
        }

        menu_res = menu_res.and_then(|_| menu.append(&PredefinedMenuItem::separator()));
        let preset_submenu = Submenu::new("音效模式", true);
        menu_res = menu_res.and_then(|_| menu.append(&preset_submenu));

        let preset_labels = ["均衡全频", "强劲低音", "纯净人声", "震撼游戏", "沉浸影院"];
        let mut preset_items = Vec::with_capacity(5);
        for (idx, label) in preset_labels.iter().enumerate() {
            let item = CheckMenuItem::new(*label, true, idx == 0, None);
            action_map.push((item.id().clone(), TrayAction::SetSoundPreset(idx as u8)));
            menu_res = menu_res.and_then(|_| preset_submenu.append(&item));
            preset_items.push(item);
        }

        let light_item = CheckMenuItem::new("开启灯光", true, true, None);
        action_map.push((light_item.id().clone(), TrayAction::ToggleLight));
        let quit_item = MenuItem::new("退出", true, None);
        let quit_menu_id = quit_item.id().clone();
        action_map.push((quit_menu_id.clone(), TrayAction::Quit));

        menu_res = menu_res.and_then(|_| menu.append(&light_item));
        menu_res = menu_res.and_then(|_| menu.append(&PredefinedMenuItem::separator()));
        menu_res = menu_res.and_then(|_| menu.append(&quit_item));
        menu_res.map_err(|e| format!("构建托盘菜单失败: {e}"))?;

        let icon = build_icon()?;

        // 注意：一旦设置了全局 event_handler，tray-icon / muda 默认 receiver() 将不再收到事件。
        // 因此在回调里把事件转发到自有 channel，并唤醒 egui 事件循环。
        let (tray_event_tx, tray_event_rx) = unbounded::<TrayIconEvent>();
        let wake_tray = wake_ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            // 左键抬起（单击或双击均包含）：直接在回调线程中恢复并聚焦主窗口，绝不走 UI 重绘队列，
            // 避免主窗口隐藏到托盘后 UI 线程睡眠无法唤醒，以及双击两次 Toggle 互相抵消。
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = &event {
                win32_show_main_window();
            }
            let _ = tray_event_tx.send(event);
            wake_main_window();
            wake_tray.request_repaint();
        }));

        let (menu_event_tx, menu_event_rx) = unbounded::<MenuEvent>();
        let wake_menu = wake_ctx;
        let quit_id_for_cb = quit_menu_id.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if event.id == quit_id_for_cb {
                if let Some(qtx) = &quit_tx {
                    let _ = qtx.send(());
                }
            }
            let _ = menu_event_tx.send(event);
            // 用 Win32 PostMessage 唤醒隐藏窗口的消息循环，避免 SW_HIDE 后 request_repaint 无效
            wake_main_window();
            wake_menu.request_repaint();
        })));

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("小米音箱控制 - REDMI 电脑音箱 2 Pro")
            .with_icon(icon)
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .with_menu_on_right_click(true)
            .build()
            .map_err(|e| format!("创建托盘图标失败: {e}"))?;

        Ok(Self {
            tray,
            mute_item,
            light_item,
            preset_items,
            action_map,
            tray_event_rx,
            menu_event_rx,
        })
    }

    /// 非阻塞轮询托盘点击和菜单事件，返回动作列表。
    pub fn poll_actions(&mut self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        // 左键已在事件回调中直接处理恢复窗口；此处不再产生 ToggleWindow，防止重复切换把刚弹出的窗口又隐藏。
        let handle_tray = |_ev: TrayIconEvent, _actions: &mut Vec<TrayAction>| {};
        while let Ok(ev) = self.tray_event_rx.try_recv() {
            handle_tray(ev, &mut actions);
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            handle_tray(ev, &mut actions);
        }

        let handle_menu = |ev: MenuEvent, actions: &mut Vec<TrayAction>| {
            if let Some((_, action)) = self.action_map.iter().find(|(id, _)| *id == ev.id) {
                actions.push(*action);
            }
        };
        while let Ok(ev) = self.menu_event_rx.try_recv() {
            handle_menu(ev, &mut actions);
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            handle_menu(ev, &mut actions);
        }

        actions
    }

    /// 同步菜单勾选态/文字和 tooltip（状态变化或窗口显隐变化时调用）。
    pub fn sync_state(&mut self, state: &DeviceState, muted: bool, window_visible: bool) {
        self.mute_item.set_checked(muted || state.volume == 0);
        self.light_item.set_checked(state.rgb_light_on);
        for (idx, item) in self.preset_items.iter().enumerate() {
            item.set_checked(state.sound_preset as usize == idx);
        }

        let preset_label = SoundPreset::from_u8(state.sound_preset)
            .map(SoundPreset::label)
            .unwrap_or("均衡全频");
        let tooltip = format!(
            "小米音箱控制 · 音量 {}% · {}{}",
            state.volume_percent(),
            preset_label,
            if !state.rgb_light_on { " · 灯关" } else { "" }
        );
        let _ = self.tray.set_tooltip(Some(tooltip));

        let _ = window_visible;
    }

    /// 程序退出前显式移除托盘图标。
    pub fn remove(self) {
        let _ = self.tray.set_visible(false);
    }
}

/// 纯代码生成 32x32 RGBA 图标：深灰圆角方形底 + 雾霾蓝音箱体与两道声波。
fn build_icon() -> Result<Icon, String> {
    const W: u32 = 128;
    const H: u32 = 128;
    let rgba = include_bytes!("../assets/tray_icon.rgba").to_vec();
    Icon::from_rgba(rgba, W, H).map_err(|e| format!("创建托盘图标失败：{e:?}"))
}

#[cfg(windows)]
fn wake_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, PostMessageW, GetWindowThreadProcessId, WM_NULL};
    unsafe extern "system" fn cb(hwnd: windows_sys::Win32::Foundation::HWND, lparam: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::core::BOOL {
        let pid_out = lparam as *mut u32;
        let my_pid = *pid_out;
        let mut wp = 0u32;
        GetWindowThreadProcessId(hwnd, &mut wp);
        if wp != 0 && wp == my_pid {
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        1
    }
    unsafe {
        let mut my_pid = std::process::id();
        EnumWindows(Some(cb), &mut my_pid as *mut u32 as windows_sys::Win32::Foundation::LPARAM);
    }
}
#[cfg(not(windows))]
fn wake_main_window() {}

#[cfg(windows)]
fn win32_show_main_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, IsWindow, ShowWindow, SetForegroundWindow, IsIconic,
        SW_RESTORE, SW_SHOW, GetWindowThreadProcessId, BringWindowToTop, SetWindowPos,
        HWND_TOP, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };
    unsafe extern "system" fn cb(hwnd: windows_sys::Win32::Foundation::HWND, lparam: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::core::BOOL {
        let pid_out = lparam as *mut u32;
        let my_pid = *pid_out;
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 && pid == my_pid {
            // 找标题为「小米音箱控制」的顶层窗口（排除托盘隐藏消息窗口）
            use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW;
            let mut buf = [0u16; 64];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 64);
            if n > 0 {
                let s = String::from_utf16_lossy(&buf[..n as usize]);
                if s == "小米音箱控制" {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    } else {
                        ShowWindow(hwnd, SW_SHOW);
                    }
                    let _ = BringWindowToTop(hwnd);
                    let _ = SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                    let _ = SetForegroundWindow(hwnd);
                    return 0;
                }
            }
        }
        1
    }
    unsafe {
        let mut my_pid = std::process::id();
        EnumWindows(Some(cb), &mut my_pid as *mut u32 as windows_sys::Win32::Foundation::LPARAM);
        let _ = IsWindow;
    }
}
#[cfg(not(windows))]
fn win32_show_main_window() {}
