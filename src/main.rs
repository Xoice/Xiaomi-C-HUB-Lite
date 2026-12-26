#![windows_subsystem = "windows"]
#![cfg_attr(debug_assertions, allow(dead_code))]

use crossbeam_channel::unbounded;
use eframe::egui;
use xiaomi_speaker_control::{
    config, tray::TrayManager, types::AppConfig, ui::SpeakerApp, worker::spawn_worker,
};

fn main() -> eframe::Result<()> {
    let cfg: AppConfig = config::load_config();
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
    let mut viewport = egui::ViewportBuilder::default()
        .with_icon(window_icon)
        .with_title("小米音箱控制")
        .with_decorations(false)
        .with_inner_size(cfg.window_size)
        .with_min_inner_size([880.0, 540.0])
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
            for action in tray.poll_actions() {
                self.app.handle_tray_action(action, ctx);
            }
            let (state, muted) = self.app.current_state();
            let window_visible = self.app.window_visible();
            tray.sync_state(&state, muted, window_visible);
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


