#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod icons;
mod power;
mod timer;
mod tray;
mod ui;
mod win_util;

use std::sync::{Arc, Mutex};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::tray::{SharedRuntime, spawn_tray_and_ticker};
use crate::ui::ShutdownTimerApp;

const WINDOW_TITLE: &str = "Shutdown Timer";
const INSTANCE_MUTEX: &str = "Local\\SoftAntler.ShutdownTimer.SingleInstance";
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const TRAY_ICON_PNG: &[u8] = include_bytes!("../assets/tray_icon.png");

fn main() -> eframe::Result<()> {
    let _instance_guard = match win_util::SingleInstanceGuard::acquire(INSTANCE_MUTEX, WINDOW_TITLE)
    {
        Some(guard) => guard,
        None => return Ok(()),
    };

    let decoded_app_icon = win_util::decode_png_rgba(APP_ICON_PNG);
    let decoded_tray_icon = win_util::decode_png_rgba(TRAY_ICON_PNG);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size([460.0, 655.0])
        .with_min_inner_size([460.0, 655.0])
        .with_resizable(false)
        .with_maximize_button(false);

    if let Some((ref rgba, width, height)) = decoded_app_icon {
        viewport = viewport.with_icon(Arc::new(egui::IconData {
            rgba: rgba.clone(),
            width,
            height,
        }));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    let language = win_util::detect_system_language();
    let shared = Arc::new(Mutex::new(SharedRuntime::new(language)));

    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            let hwnd_raw = cc
                .window_handle()
                .ok()
                .and_then(|handle| match handle.as_raw() {
                    RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
                    _ => None,
                })
                .unwrap_or(0);

            if hwnd_raw != 0 {
                win_util::enable_dark_titlebar(hwnd_raw);
                if let Ok(mut state) = shared.lock() {
                    state.hwnd = hwnd_raw;
                }
            }

            if let Some((rgba, w, h)) = decoded_tray_icon.or_else(|| decoded_app_icon.clone()) {
                spawn_tray_and_ticker(Arc::clone(&shared), cc.egui_ctx.clone(), rgba, w, h);
            }

            Ok(Box::new(ShutdownTimerApp::new(cc, shared, decoded_app_icon)))
        }),
    )
}
