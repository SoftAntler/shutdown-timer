use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    TranslateMessage,
};

use crate::i18n::Language;
use crate::power::{PowerAction, execute_action};
use crate::timer::{GRACE_PERIOD_SECS, TimerPhase, format_hms};
use crate::win_util;

pub struct SharedRuntime {
    pub phase: TimerPhase,
    pub action: PowerAction,
    pub dry_run: bool,
    pub language: Language,
    pub close_to_tray: bool,
    pub window_hidden: bool,
    pub exiting: bool,
    pub hwnd: isize,
}

impl SharedRuntime {
    pub fn new(language: Language) -> Self {
        Self {
            phase: TimerPhase::Idle,
            action: PowerAction::Shutdown,
            dry_run: false,
            language,
            close_to_tray: true,
            window_hidden: false,
            exiting: false,
            hwnd: 0,
        }
    }
}

pub fn spawn_tray_and_ticker(
    shared: Arc<Mutex<SharedRuntime>>,
    ctx: egui::Context,
    icon_rgba: Vec<u8>,
    icon_w: u32,
    icon_h: u32,
) {
    thread::spawn(move || {
        let initial_lang = shared
            .lock()
            .map(|s| s.language)
            .unwrap_or(Language::En);
        let strings = initial_lang.strings();

        let status_item = MenuItem::new(strings.tray_ready, false, None);
        let show_item = MenuItem::new(strings.tray_show, true, None);
        let cancel_item = MenuItem::new(strings.tray_cancel, false, None);
        let exit_item = MenuItem::new(strings.tray_exit, true, None);

        let menu = Menu::new();
        let _ = menu.append(&status_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&show_item);
        let _ = menu.append(&cancel_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&exit_item);

        let show_id = show_item.id().clone();
        let cancel_id = cancel_item.id().clone();
        let exit_id = exit_item.id().clone();

        let tray_icon = Icon::from_rgba(icon_rgba, icon_w, icon_h).ok().and_then(|icon| {
            TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(strings.tray_ready)
                .with_icon(icon)
                .build()
                .ok()
        });

        let mut last_lang = initial_lang;
        let mut last_tooltip = String::from(strings.tray_ready);
        let mut last_status = String::from(strings.tray_ready);
        let mut last_cancel_enabled = false;

        let tray_rx = TrayIconEvent::receiver();
        let menu_rx = MenuEvent::receiver();

        loop {
            unsafe {
                MsgWaitForMultipleObjects(0, ptr::null(), 0, 120, QS_ALLINPUT);
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            while let Ok(event) = tray_rx.try_recv() {
                let open_window = matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    }
                );
                if open_window {
                    if let Ok(mut state) = shared.lock() {
                        state.window_hidden = false;
                        let hwnd = state.hwnd;
                        drop(state);
                        win_util::show_and_focus_window(hwnd);
                        ctx.request_repaint();
                    }
                }
            }

            while let Ok(event) = menu_rx.try_recv() {
                if event.id == show_id {
                    if let Ok(mut state) = shared.lock() {
                        state.window_hidden = false;
                        let hwnd = state.hwnd;
                        drop(state);
                        win_util::show_and_focus_window(hwnd);
                        ctx.request_repaint();
                    }
                } else if event.id == cancel_id {
                    if let Ok(mut state) = shared.lock() {
                        state.phase = TimerPhase::Idle;
                        drop(state);
                        ctx.request_repaint();
                    }
                } else if event.id == exit_id {
                    if let Ok(mut state) = shared.lock() {
                        state.exiting = true;
                        state.window_hidden = false;
                        let hwnd = state.hwnd;
                        drop(state);
                        win_util::show_and_focus_window(hwnd);
                        win_util::post_close_window(hwnd);
                        ctx.request_repaint();
                    }
                }
            }

            let now = Instant::now();
            let mut action_to_execute: Option<PowerAction> = None;
            let mut wake_hwnd: Option<isize> = None;
            let mut should_repaint = false;
            let mut should_exit = false;

            let (lang, tooltip, status_text, cancel_enabled) = {
                let Ok(mut state) = shared.lock() else {
                    break;
                };

                if state.exiting {
                    should_exit = true;
                } else {
                    match state.phase.clone() {
                        TimerPhase::Counting { target_at, .. } => {
                            if now >= target_at {
                                if state.dry_run {
                                    state.phase = TimerPhase::DryRunDone {
                                        action: state.action,
                                    };
                                } else {
                                    state.phase = TimerPhase::Grace {
                                        target_at: now + Duration::from_secs(GRACE_PERIOD_SECS),
                                    };
                                }
                                state.window_hidden = false;
                                wake_hwnd = Some(state.hwnd);
                                should_repaint = true;
                            } else if !state.window_hidden {
                                should_repaint = true;
                            }
                        }
                        TimerPhase::Grace { target_at } => {
                            if now >= target_at {
                                action_to_execute = Some(state.action);
                                state.phase = TimerPhase::Idle;
                                should_repaint = true;
                            } else if !state.window_hidden {
                                should_repaint = true;
                            }
                        }
                        _ => {}
                    }
                }

                let s = state.language.strings();
                let (tip, stat, can_cancel) = match &state.phase {
                    TimerPhase::Counting { .. } => {
                        let rem = format_hms(state.phase.remaining_secs(now));
                        let action_label = state.language.action_verb(state.action);
                        let line = format!("{} {} {}", action_label, s.label_in, rem);
                        (format!("{} • {}", s.app_title, line), line, true)
                    }
                    TimerPhase::Grace { .. } => {
                        let rem = state.phase.remaining_secs(now);
                        let action_label = state.language.action_verb(state.action);
                        let line = format!("{} {} {}s", action_label, s.label_in, rem);
                        (format!("{} • {}", s.app_title, line), line, true)
                    }
                    _ => (
                        s.tray_ready.to_string(),
                        s.tray_ready.to_string(),
                        false,
                    ),
                };

                (state.language, tip, stat, can_cancel)
            };

            if should_exit {
                drop(tray_icon);
                break;
            }

            if let Some(hwnd) = wake_hwnd {
                win_util::show_and_focus_window(hwnd);
            }

            if let Some(action) = action_to_execute {
                if let Err(err) = execute_action(action) {
                    if let Ok(mut state) = shared.lock() {
                        state.phase = TimerPhase::Error { message: err };
                        state.window_hidden = false;
                        let hwnd = state.hwnd;
                        drop(state);
                        win_util::show_and_focus_window(hwnd);
                    }
                    should_repaint = true;
                }
            }

            if lang != last_lang {
                let s = lang.strings();
                show_item.set_text(s.tray_show);
                cancel_item.set_text(s.tray_cancel);
                exit_item.set_text(s.tray_exit);
                last_lang = lang;
            }

            if status_text != last_status {
                status_item.set_text(&status_text);
                last_status = status_text;
            }

            if cancel_enabled != last_cancel_enabled {
                cancel_item.set_enabled(cancel_enabled);
                last_cancel_enabled = cancel_enabled;
            }

            if tooltip != last_tooltip {
                if let Some(ref tray) = tray_icon {
                    let _ = tray.set_tooltip(Some(&tooltip));
                }
                last_tooltip = tooltip;
            }

            if should_repaint {
                ctx.request_repaint();
            }
        }
    });
}
