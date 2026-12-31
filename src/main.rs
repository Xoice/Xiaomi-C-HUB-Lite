#![windows_subsystem = "windows"]
#![cfg_attr(debug_assertions, allow(dead_code))]

use crossbeam_channel::unbounded;
use eframe::egui;
use xiaomi_speaker_control::{
    config, tray::TrayManager, types::AppConfig, ui::SpeakerApp, worker::spawn_worker,
};

fn main() -> eframe::Result<()> {
    let _single_instance = ensure_single_instance();
    let mut cfg: AppConfig = config::load_config();
    let (cmd_tx, cmd_rx) = unbounded();
    let (event_tx, event_rx) = unbounded();
    let (quit_now_tx, quit_now_rx) = unbounded::<()>();

    // 独立退出监听线程：不依赖主窗口是否可见/是否重绘，收到托盘“退出”立即清理并结束进程
    let quit_worker_cmd_tx = cmd_tx.clone();
    std::thread::Builder::new()
        .name("quit-watcher".into())
        .spawn(move || {
            if quit_now_rx.recv().is_ok() {
                let _ = quit_worker_cmd_tx.send(xiaomi_speaker_control::types::Command::Shutdown);
                std::thread::sleep(std::time::Duration::from_millis(120));
                std::process::exit(0);
            }
        })
        .ok();

    if let Ok(secs) = std::env::var("SPEAKER_SELF_TEST_QUIT_SECS") {
        if let Ok(n) = secs.parse::<u64>() {
            let tx_test = quit_now_tx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(n));
                let _ = tx_test.send(());
            });
        }
    }

    // 后台 HID Worker 线程：独占设备句柄，绝不阻塞 UI 渲染线程
    let worker_handle = spawn_worker(cmd_rx, event_tx);

    let icon_bytes = include_bytes!("../assets/tray_icon.rgba").to_vec();
    let window_icon = egui::IconData {
        rgba: icon_bytes,
        width: 128,
        height: 128,
    };
    if cfg.window_size.1 < 660.0 {
        cfg.window_size = (1080.0, 680.0);
        let _ = config::save_config(&cfg);
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_icon(window_icon)
        .with_title("小米音箱控制")
        .with_decorations(false)
        .with_inner_size(cfg.window_size)
        .with_min_inner_size([960.0, 620.0])
        .with_resizable(true);

    if let Some((x, y)) = cfg.window_pos {
        if x.is_finite() && y.is_finite() && x > -10000.0 && y > -10000.0 {
            viewport = viewport.with_position([x, y]);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "小米音箱控制",
        options,
        Box::new(move |cc| {
            let app = SpeakerApp::new(cc, cmd_tx, event_rx, cfg);
            let tray = TrayManager::build_with_quit(cc.egui_ctx.clone(), Some(quit_now_tx)).ok();
            Ok(Box::new(MainShell::new(app, tray, worker_handle)))
        }),
    )
}

/// 外层壳：持有 App + 托盘，每帧桥接托盘事件与同步状态。
struct MainShell {
    app: SpeakerApp,
    tray: Option<TrayManager>,
    worker_handle: Option<std::thread::JoinHandle<()>>,
    cleaned_up: bool,
    last_tray_sync: Option<(u8, u8, bool, bool, bool)>,
}

impl MainShell {
    fn new(
        app: SpeakerApp,
        tray: Option<TrayManager>,
        worker_handle: std::thread::JoinHandle<()>,
    ) -> Self {
        Self {
            app,
            tray,
            worker_handle: Some(worker_handle),
            cleaned_up: false,
            last_tray_sync: None,
        }
    }

    fn cleanup(&mut self) {
        if self.cleaned_up {
            return;
        }
        self.cleaned_up = true;
        self.app.shutdown();
        if let Some(tray) = self.tray.take() {
            tray.remove();
        }
        if let Some(h) = self.worker_handle.take() {
            // Worker 收到 Shutdown 即退出；限时等待避免异常卡死退出流程
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_millis(1500) {
                if h.is_finished() {
                    let _ = h.join();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        }
    }
}

impl eframe::App for MainShell {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {

        if let Some(tray) = self.tray.as_mut() {
            let mut had_tray_action = false;
            for action in tray.poll_actions() {
                had_tray_action = true;
                self.app.handle_tray_action(action, ctx);
            }
            let (state, muted) = self.app.current_state();
            let window_visible = self.app.window_visible();
            // 仅在状态变化时同步托盘（避免每帧调用 Shell_NotifyIconW 和 CheckMenuItem 导致系统消息循环持续被唤醒）
            let snapshot = (state.volume, state.sound_preset, state.rgb_light_on, muted, window_visible);
            if had_tray_action || self.last_tray_sync != Some(snapshot) {
                tray.sync_state(&state, muted, window_visible);
                self.last_tray_sync = Some(snapshot);
            }
        }

        self.app.update_frame(ctx, frame);

        // 仅在用户从托盘明确选择“退出”时执行清理；右上角 × 仅隐藏到托盘
        if self.app.wants_quit() {
            self.cleanup();
            std::process::exit(0);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cleanup();
    }
}



#[cfg(windows)]
struct SingleInstanceGuard(*mut core::ffi::c_void);

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            #[link(name = "kernel32")]
            unsafe extern "system" { fn CloseHandle(h: *mut core::ffi::c_void) -> i32; }
            unsafe { CloseHandle(self.0); }
        }
    }
}

/// 单实例检查：若已有实例在后台运行，直接把旧窗口拉到前台并退出当前新进程。
#[cfg(windows)]
fn ensure_single_instance() -> Option<SingleInstanceGuard> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attrs: *mut core::ffi::c_void, owner: i32, name: *const u16) -> *mut core::ffi::c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, ShowWindow, SetForegroundWindow, IsIconic,
        SW_RESTORE, SW_SHOW, GetWindowThreadProcessId, BringWindowToTop,
        SetWindowPos, GetWindowTextW, HWND_TOP, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    unsafe extern "system" fn enum_cb(hwnd: windows_sys::Win32::Foundation::HWND, lparam: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::core::BOOL {
        let self_pid = *(lparam as *const u32);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 && pid != self_pid {
            let mut buf = [0u16; 64];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 64);
            if n > 0 {
                let s = String::from_utf16_lossy(&buf[..n as usize]);
                if s == "小米音箱控制" {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                    ShowWindow(hwnd, SW_SHOW);
                    let _ = BringWindowToTop(hwnd);
                    let _ = SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                    let _ = SetForegroundWindow(hwnd);
                    return 0; // 找到并处理完毕，停止枚举
                }
            }
        }
        1
    }

    let name: Vec<u16> = r"Local\XiaomiSpeakerControl_Lite_SingleInstance_Mutex"
        .encode_utf16().chain(Some(0)).collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr());
        if h.is_null() {
            return None; // 极少数失败时不影响正常启动
        }
        if GetLastError() == 183 { // ERROR_ALREADY_EXISTS
            let self_pid = std::process::id();
            EnumWindows(Some(enum_cb), &self_pid as *const u32 as windows_sys::Win32::Foundation::LPARAM);
            CloseHandle(h);
            std::process::exit(0);
        }
        Some(SingleInstanceGuard(h))
    }
}

#[cfg(not(windows))]
fn ensure_single_instance() {}
