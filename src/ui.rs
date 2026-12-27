use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::i18n::Language;
use crate::icons::{IconKind, draw_arc, draw_icon};
use crate::power::{PowerAction, execute_action};
use crate::timer::{
    SizeUnit, SpeedUnit, TimerPhase, calculate_download_seconds, format_hms,
    seconds_until_clock_time,
};
use crate::tray::SharedRuntime;
use crate::win_util;

const BG_WINDOW: Color32 = Color32::from_rgb(15, 18, 24);
const BG_CARD: Color32 = Color32::from_rgb(23, 27, 36);
const BG_CARD_ALT: Color32 = Color32::from_rgb(30, 35, 47);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 51, 66);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 242, 248);
const TEXT_MUTED: Color32 = Color32::from_rgb(142, 154, 174);
const ACCENT: Color32 = Color32::from_rgb(56, 189, 248);
const ACCENT_STRONG: Color32 = Color32::from_rgb(14, 165, 233);
const ACCENT_FILL: Color32 = Color32::from_rgba_premultiplied(14, 72, 102, 70);
const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const AMBER_FILL: Color32 = Color32::from_rgba_premultiplied(92, 62, 12, 65);
const DANGER: Color32 = Color32::from_rgb(239, 68, 68);
const DANGER_FILL: Color32 = Color32::from_rgba_premultiplied(110, 26, 26, 85);
const SUCCESS: Color32 = Color32::from_rgb(16, 185, 129);
const SUCCESS_FILL: Color32 = Color32::from_rgba_premultiplied(14, 82, 58, 75);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveTab {
    Countdown,
    Schedule,
    Download,
}

pub struct ShutdownTimerApp {
    shared: Arc<Mutex<SharedRuntime>>,
    logo_texture: Option<TextureHandle>,
    active_tab: ActiveTab,
    hours: u32,
    minutes: u32,
    seconds: u32,
    schedule_hour: u32,
    schedule_minute: u32,
    download_size: String,
    size_unit: SizeUnit,
    download_speed: String,
    speed_unit: SpeedUnit,
    buffer_minutes: u32,
    validation_notice: Option<String>,
}

impl ShutdownTimerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Arc<Mutex<SharedRuntime>>,
        logo_rgba: Option<(Vec<u8>, u32, u32)>,
    ) -> Self {
        configure_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);

        let logo_texture = logo_rgba.map(|(rgba, w, h)| {
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            cc.egui_ctx
                .load_texture("app_logo", image, TextureOptions::LINEAR)
        });

        let default_target = Local::now() + chrono::Duration::hours(1);

        Self {
            shared,
            logo_texture,
            active_tab: ActiveTab::Countdown,
            hours: 0,
            minutes: 30,
            seconds: 0,
            schedule_hour: chrono::Timelike::hour(&default_target),
            schedule_minute: (chrono::Timelike::minute(&default_target) / 5) * 5,
            download_size: String::from("10"),
            size_unit: SizeUnit::Gb,
            download_speed: String::from("50"),
            speed_unit: SpeedUnit::MBps,
            buffer_minutes: 2,
            validation_notice: None,
        }
    }

    fn current_download_seconds(&self) -> Option<u64> {
        let size = self.download_size.trim().replace(',', ".").parse::<f64>().ok()?;
        let speed = self.download_speed.trim().replace(',', ".").parse::<f64>().ok()?;
        calculate_download_seconds(size, self.size_unit, speed, self.speed_unit, self.buffer_minutes)
    }

    fn resolved_input_seconds(&self) -> u64 {
        match self.active_tab {
            ActiveTab::Countdown => {
                (self.hours as u64 * 3600) + (self.minutes as u64 * 60) + self.seconds as u64
            }
            ActiveTab::Schedule => {
                seconds_until_clock_time(self.schedule_hour, self.schedule_minute, Local::now()).0
            }
            ActiveTab::Download => self.current_download_seconds().unwrap_or(0),
        }
    }

    fn start_timer(&mut self) {
        let total = self.resolved_input_seconds();
        if total == 0 {
            let msg = self
                .shared
                .lock()
                .map(|s| s.language.strings().err_zero_duration.to_string())
                .unwrap_or_default();
            self.validation_notice = Some(msg);
            return;
        }
        self.validation_notice = None;
        let now = Instant::now();
        let eta_local = Local::now() + chrono::Duration::seconds(total as i64);
        if let Ok(mut state) = self.shared.lock() {
            state.phase = TimerPhase::Counting {
                started_at: now,
                target_at: now + Duration::from_secs(total),
                eta_local,
            };
        }
    }

    fn cancel_timer(&mut self) {
        self.validation_notice = None;
        if let Ok(mut state) = self.shared.lock() {
            state.phase = TimerPhase::Idle;
        }
    }

    fn execute_immediately(&mut self) {
        let action = {
            let Ok(mut state) = self.shared.lock() else {
                return;
            };
            let act = state.action;
            state.phase = TimerPhase::Idle;
            act
        };
        if let Err(err) = execute_action(action) {
            if let Ok(mut state) = self.shared.lock() {
                state.phase = TimerPhase::Error { message: err };
            }
        }
    }

    fn hide_to_tray(&self) {
        if let Ok(mut state) = self.shared.lock() {
            state.window_hidden = true;
            let hwnd = state.hwnd;
            drop(state);
            win_util::hide_window(hwnd);
        }
    }
}

impl eframe::App for ShutdownTimerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            let hide_instead = self
                .shared
                .lock()
                .map(|s| !s.exiting && (s.close_to_tray || s.phase.is_running()))
                .unwrap_or(false);
            if hide_instead {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_to_tray();
                return;
            } else if let Ok(mut state) = self.shared.lock() {
                state.exiting = true;
            }
        }

        let (phase, action, dry_run, language, close_to_tray) = {
            let Ok(state) = self.shared.lock() else {
                return;
            };
            (
                state.phase.clone(),
                state.action,
                state.dry_run,
                state.language,
                state.close_to_tray,
            )
        };

        if phase.is_running() {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.active_tab == ActiveTab::Schedule {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        let s = language.strings();
        let locked = phase.is_running();

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG_WINDOW).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                self.render_header(ui, language);
                ui.add_space(12.0);
                self.render_hero_card(ui, &phase, action, dry_run, language);
                ui.add_space(12.0);
                self.render_action_selector(ui, action, language, locked);
                ui.add_space(12.0);
                self.render_mode_card(ui, language, locked);
                ui.add_space(10.0);
                self.render_options_strip(ui, dry_run, close_to_tray, language, locked);

                if let Some(ref notice) = self.validation_notice {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        draw_icon(ui.painter(), icon_rect, IconKind::Alert, AMBER);
                        ui.label(RichText::new(notice).size(12.0).color(AMBER));
                    });
                }

                ui.add_space(10.0);
                self.render_primary_controls(ui, &phase, s);
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Ok(mut state) = self.shared.lock() {
            state.exiting = true;
        }
    }
}

impl ShutdownTimerApp {
    fn render_header(&mut self, ui: &mut Ui, language: Language) {
        let s = language.strings();
        ui.horizontal(|ui| {
            if let Some(ref tex) = self.logo_texture {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(Vec2::splat(30.0))
                        .corner_radius(CornerRadius::same(7)),
                );
                ui.add_space(6.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(s.app_title)
                        .size(16.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(RichText::new("SoftAntler").size(10.5).color(TEXT_MUTED));
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tray_btn = icon_pill_button(ui, Vec2::new(32.0, 28.0), IconKind::Tray, TEXT_MUTED, BG_CARD);
                if tray_btn.on_hover_text(s.minimize_to_tray_tooltip).clicked() {
                    self.hide_to_tray();
                }

                ui.add_space(6.0);

                Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if lang_chip(ui, "PL", language == Language::Pl).clicked() {
                                if let Ok(mut state) = self.shared.lock() {
                                    state.language = Language::Pl;
                                }
                            }
                            if lang_chip(ui, "EN", language == Language::En).clicked() {
                                if let Ok(mut state) = self.shared.lock() {
                                    state.language = Language::En;
                                }
                            }
                        });
                    });
            });
        });
    }

    fn render_hero_card(
        &mut self,
        ui: &mut Ui,
        phase: &TimerPhase,
        action: PowerAction,
        dry_run: bool,
        language: Language,
    ) {
        let s = language.strings();
        let now = Instant::now();

        let (border_color, card_fill) = match phase {
            TimerPhase::Grace { .. } => (DANGER, DANGER_FILL),
            TimerPhase::DryRunDone { .. } => (SUCCESS, SUCCESS_FILL),
            TimerPhase::Error { .. } => (DANGER, DANGER_FILL),
            TimerPhase::Counting { .. } if dry_run => (AMBER, BG_CARD),
            TimerPhase::Counting { .. } => (ACCENT, BG_CARD),
            TimerPhase::Idle => (BORDER_SUBTLE, BG_CARD),
        };

        Frame::new()
            .fill(card_fill)
            .stroke(Stroke::new(1.2, border_color))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                match phase {
                    TimerPhase::Grace { .. } => {
                        let rem = phase.remaining_secs(now);
                        let frac = phase.progress_fraction(now);
                        ui.vertical_centered(|ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                draw_icon(ui.painter(), r, IconKind::Alert, DANGER);
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        s.status_grace_title,
                                        language.action_name(action)
                                    ))
                                    .size(13.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                                );
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("{}s", rem))
                                    .font(FontId::monospace(38.0))
                                    .strong()
                                    .color(DANGER),
                            );
                            ui.label(RichText::new(s.status_grace_desc).size(11.5).color(TEXT_MUTED));
                            ui.add_space(8.0);
                            draw_progress_bar(ui, frac, DANGER);
                        });
                    }
                    TimerPhase::DryRunDone { action: done_action } => {
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                            draw_icon(ui.painter(), r, IconKind::Check, SUCCESS);
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(s.status_dry_run_done)
                                    .size(14.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}",
                                    s.dry_run_message_prefix,
                                    language.action_name(*done_action)
                                ))
                                .size(12.0)
                                .color(TEXT_MUTED),
                            );
                            ui.add_space(8.0);
                            if small_accent_button(ui, s.btn_dismiss, SUCCESS).clicked() {
                                self.cancel_timer();
                            }
                        });
                    }
                    TimerPhase::Error { message } => {
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                            draw_icon(ui.painter(), r, IconKind::Alert, DANGER);
                            ui.add_space(4.0);
                            ui.label(RichText::new(message).size(12.5).color(TEXT_PRIMARY));
                            ui.add_space(8.0);
                            if small_accent_button(ui, s.btn_dismiss, DANGER).clicked() {
                                self.cancel_timer();
                            }
                        });
                    }
                    TimerPhase::Counting { eta_local, .. } => {
                        let rem = phase.remaining_secs(now);
                        let frac = phase.progress_fraction(now);
                        let accent = if dry_run { AMBER } else { ACCENT };
                        ui.horizontal(|ui| {
                            draw_ring_gauge(ui, 78.0, frac, accent, action_icon(action));
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    status_badge(
                                        ui,
                                        if dry_run { s.dry_run_badge } else { s.status_active },
                                        accent,
                                        if dry_run { AMBER_FILL } else { ACCENT_FILL },
                                    );
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format_hms(rem))
                                        .font(FontId::monospace(32.0))
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                let eta_str = eta_local.format("%H:%M:%S").to_string();
                                ui.label(
                                    RichText::new(format!(
                                        "{} {} {}",
                                        language.action_verb(action),
                                        s.label_at,
                                        eta_str
                                    ))
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                                );
                            });
                        });
                        ui.add_space(10.0);
                        draw_progress_bar(ui, frac, accent);
                    }
                    TimerPhase::Idle => {
                        let preview_secs = self.resolved_input_seconds();
                        let accent = if dry_run { AMBER } else { ACCENT };
                        ui.horizontal(|ui| {
                            draw_ring_gauge(ui, 78.0, if preview_secs > 0 { 1.0 } else { 0.0 }, accent.gamma_multiply(0.45), action_icon(action));
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    status_badge(
                                        ui,
                                        if dry_run { s.dry_run_badge } else { s.status_ready },
                                        if dry_run { AMBER } else { TEXT_MUTED },
                                        if dry_run { AMBER_FILL } else { BG_CARD_ALT },
                                    );
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format_hms(preview_secs))
                                        .font(FontId::monospace(32.0))
                                        .strong()
                                        .color(if preview_secs > 0 {
                                            TEXT_PRIMARY
                                        } else {
                                            TEXT_MUTED
                                        }),
                                );
                                if preview_secs > 0 {
                                    let eta = Local::now() + chrono::Duration::seconds(preview_secs as i64);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} {} {}",
                                            language.action_verb(action),
                                            s.label_at,
                                            eta.format("%H:%M")
                                        ))
                                        .size(12.0)
                                        .color(TEXT_MUTED),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(language.action_name(action))
                                            .size(12.0)
                                            .color(TEXT_MUTED),
                                    );
                                }
                            });
                        });
                    }
                }
            });
    }

    fn render_action_selector(
        &mut self,
        ui: &mut Ui,
        selected: PowerAction,
        language: Language,
        locked: bool,
    ) {
        let count = PowerAction::ALL.len() as f32;
        let gap = 8.0;
        let card_w = (ui.available_width() - gap * (count - 1.0)) / count;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for act in PowerAction::ALL {
                let is_sel = act == selected;
                let resp = action_tile(
                    ui,
                    Vec2::new(card_w, 56.0),
                    action_icon(act),
                    language.action_name(act),
                    is_sel,
                    !locked,
                );
                if !locked && resp.clicked() {
                    if let Ok(mut state) = self.shared.lock() {
                        state.action = act;
                    }
                }
            }
        });
    }

    fn render_mode_card(&mut self, ui: &mut Ui, language: Language, locked: bool) {
        let s = language.strings();
        Frame::new()
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                let tabs = [
                    (ActiveTab::Countdown, IconKind::Clock, s.tab_countdown),
                    (ActiveTab::Schedule, IconKind::Schedule, s.tab_schedule),
                    (ActiveTab::Download, IconKind::Download, s.tab_download),
                ];

                Frame::new()
                    .fill(BG_WINDOW)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        let tab_w = (ui.available_width() - 6.0) / 3.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (tab, icon, label) in tabs {
                                let resp = tab_button(
                                    ui,
                                    Vec2::new(tab_w, 30.0),
                                    icon,
                                    label,
                                    self.active_tab == tab,
                                    !locked,
                                );
                                if !locked && resp.clicked() {
                                    self.active_tab = tab;
                                    self.validation_notice = None;
                                }
                            }
                        });
                    });

                ui.add_space(12.0);

                ui.add_enabled_ui(!locked, |ui| match self.active_tab {
                    ActiveTab::Countdown => self.render_countdown_tab(ui, language),
                    ActiveTab::Schedule => self.render_schedule_tab(ui, language),
                    ActiveTab::Download => self.render_download_tab(ui, language),
                });
            });
    }

    fn render_countdown_tab(&mut self, ui: &mut Ui, language: Language) {
        let s = language.strings();
        let presets: [(&str, u32, u32); 5] = [
            ("15m", 0, 15),
            ("30m", 0, 30),
            ("1h", 1, 0),
            ("2h", 2, 0),
            ("4h", 4, 0),
        ];

        let gap = 6.0;
        let chip_w = (ui.available_width() - gap * (presets.len() as f32 - 1.0)) / presets.len() as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, ph, pm) in presets {
                let active = self.hours == ph && self.minutes == pm && self.seconds == 0;
                if preset_chip(ui, Vec2::new(chip_w, 28.0), label, active).clicked() {
                    self.hours = ph;
                    self.minutes = pm;
                    self.seconds = 0;
                    self.validation_notice = None;
                }
            }
        });

        ui.add_space(12.0);

        let col_w = (ui.available_width() - 16.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            number_stepper_card(ui, col_w, s.label_hours, &mut self.hours, 0, 99);
            number_stepper_card(ui, col_w, s.label_minutes, &mut self.minutes, 0, 59);
            number_stepper_card(ui, col_w, s.label_seconds, &mut self.seconds, 0, 59);
        });
    }

    fn render_schedule_tab(&mut self, ui: &mut Ui, language: Language) {
        let s = language.strings();
        let quick = [("23:00", 23, 0), ("00:00", 0, 0), ("01:00", 1, 0), ("02:00", 2, 0)];
        let gap = 6.0;
        let chip_w = (ui.available_width() - gap * 4.0) / 5.0;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if preset_chip(ui, Vec2::new(chip_w, 28.0), "+30m", false).clicked() {
                let t = Local::now() + chrono::Duration::minutes(30);
                self.schedule_hour = chrono::Timelike::hour(&t);
                self.schedule_minute = chrono::Timelike::minute(&t);
            }
            for (label, qh, qm) in quick {
                let active = self.schedule_hour == qh && self.schedule_minute == qm;
                if preset_chip(ui, Vec2::new(chip_w, 28.0), label, active).clicked() {
                    self.schedule_hour = qh;
                    self.schedule_minute = qm;
                }
            }
        });

        ui.add_space(12.0);

        let col_w = (ui.available_width() - 28.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            number_stepper_card(ui, col_w, s.label_hours, &mut self.schedule_hour, 0, 23);
            ui.label(RichText::new(":").size(22.0).strong().color(TEXT_MUTED));
            number_stepper_card(ui, col_w, s.label_minutes, &mut self.schedule_minute, 0, 59);
        });

        ui.add_space(8.0);
        let (secs, is_tomorrow) =
            seconds_until_clock_time(self.schedule_hour, self.schedule_minute, Local::now());
        let day_label = if is_tomorrow { s.label_tomorrow } else { s.label_today };
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(format!(
                    "{}: {} {:02}:{:02}  •  {} {}",
                    s.label_target_time,
                    day_label,
                    self.schedule_hour,
                    self.schedule_minute,
                    s.label_in,
                    format_hms(secs)
                ))
                .size(12.0)
                .color(ACCENT),
            );
        });
    }

    fn render_download_tab(&mut self, ui: &mut Ui, language: Language) {
        let s = language.strings();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_sized(
                Vec2::new(108.0, 28.0),
                egui::Label::new(RichText::new(s.label_file_size).size(12.5).color(TEXT_MUTED)),
            );
            ui.add_sized(
                Vec2::new(128.0, 28.0),
                egui::TextEdit::singleline(&mut self.download_size)
                    .horizontal_align(Align::Center)
                    .font(FontId::monospace(13.5)),
            );
            for unit in SizeUnit::ALL {
                if preset_chip(ui, Vec2::new(42.0, 28.0), unit.label(), self.size_unit == unit)
                    .clicked()
                {
                    self.size_unit = unit;
                }
            }
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_sized(
                Vec2::new(108.0, 28.0),
                egui::Label::new(RichText::new(s.label_speed).size(12.5).color(TEXT_MUTED)),
            );
            ui.add_sized(
                Vec2::new(128.0, 28.0),
                egui::TextEdit::singleline(&mut self.download_speed)
                    .horizontal_align(Align::Center)
                    .font(FontId::monospace(13.5)),
            );
            for unit in SpeedUnit::ALL {
                if preset_chip(ui, Vec2::new(66.0, 28.0), unit.label(), self.speed_unit == unit)
                    .clicked()
                {
                    self.speed_unit = unit;
                }
            }
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_sized(
                Vec2::new(108.0, 26.0),
                egui::Label::new(RichText::new(s.label_buffer).size(12.5).color(TEXT_MUTED)),
            );
            for mins in [0_u32, 2, 5, 10] {
                let label = format!("+{}m", mins);
                if preset_chip(
                    ui,
                    Vec2::new(63.0, 26.0),
                    &label,
                    self.buffer_minutes == mins,
                )
                .clicked()
                {
                    self.buffer_minutes = mins;
                }
            }
        });

        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            if let Some(secs) = self.current_download_seconds() {
                ui.label(
                    RichText::new(format!("{}: {}", s.label_estimated, format_hms(secs)))
                        .size(12.5)
                        .strong()
                        .color(SUCCESS),
                );
            } else {
                ui.label(
                    RichText::new(s.label_invalid_input)
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
            }
        });
    }

    fn render_options_strip(
        &mut self,
        ui: &mut Ui,
        dry_run: bool,
        close_to_tray: bool,
        language: Language,
        locked: bool,
    ) {
        let s = language.strings();
        Frame::new()
            .fill(BG_CARD)
            .stroke(Stroke::new(
                1.0,
                if dry_run { AMBER } else { BORDER_SUBTLE },
            ))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                ui.add_enabled_ui(!locked, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        draw_icon(
                            ui.painter(),
                            r,
                            IconKind::Shield,
                            if dry_run { AMBER } else { TEXT_MUTED },
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new(s.label_dry_run)
                                    .size(12.5)
                                    .strong()
                                    .color(if dry_run { AMBER } else { TEXT_PRIMARY }),
                            );
                            ui.label(
                                RichText::new(s.label_dry_run_hint)
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut val = dry_run;
                            if toggle_switch(ui, &mut val, AMBER).changed() {
                                if let Ok(mut state) = self.shared.lock() {
                                    state.dry_run = val;
                                }
                            }
                        });
                    });
                });

                ui.add_space(6.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0, BORDER_SUBTLE),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                    draw_icon(ui.painter(), r, IconKind::Tray, TEXT_MUTED);
                    ui.label(
                        RichText::new(s.label_close_to_tray)
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut val = close_to_tray;
                        if toggle_switch(ui, &mut val, ACCENT).changed() {
                            if let Ok(mut state) = self.shared.lock() {
                                state.close_to_tray = val;
                            }
                        }
                    });
                });
            });
    }

    fn render_primary_controls(
        &mut self,
        ui: &mut Ui,
        phase: &TimerPhase,
        s: &crate::i18n::Strings,
    ) {
        let full_w = ui.available_width();
        match phase {
            TimerPhase::Grace { .. } => {
                ui.horizontal(|ui| {
                    let abort_w = full_w * 0.64;
                    let now_w = full_w - abort_w - 8.0;
                    if big_action_button(ui, Vec2::new(abort_w, 42.0), IconKind::Stop, s.btn_abort, DANGER).clicked() {
                        self.cancel_timer();
                    }
                    ui.add_space(8.0);
                    if big_action_button(ui, Vec2::new(now_w, 42.0), IconKind::Power, s.btn_run_now, BG_CARD_ALT).clicked() {
                        self.execute_immediately();
                    }
                });
            }
            TimerPhase::Counting { .. } => {
                if big_action_button(ui, Vec2::new(full_w, 42.0), IconKind::Stop, s.btn_cancel, DANGER).clicked() {
                    self.cancel_timer();
                }
            }
            _ => {
                if big_action_button(ui, Vec2::new(full_w, 42.0), IconKind::Play, s.btn_start, ACCENT_STRONG).clicked() {
                    self.start_timer();
                }
            }
        }
    }
}

fn action_icon(action: PowerAction) -> IconKind {
    match action {
        PowerAction::Shutdown => IconKind::Power,
        PowerAction::Restart => IconKind::Restart,
        PowerAction::Sleep => IconKind::Sleep,
        PowerAction::Hibernate => IconKind::Hibernate,
    }
}

fn configure_fonts(ctx: &egui::Context) {
    if let Some(font_bytes) = win_util::load_system_font() {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "windows_ui".to_owned(),
            Arc::new(egui::FontData::from_owned(font_bytes)),
        );
        if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            prop.insert(0, "windows_ui".to_owned());
        }
        ctx.set_fonts(fonts);
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_WINDOW;
    visuals.panel_fill = BG_WINDOW;
    visuals.extreme_bg_color = BG_WINDOW;
    visuals.faint_bg_color = BG_CARD;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 46, 62);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.bg_fill = ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, ACCENT);
    visuals.selection.bg_fill = ACCENT_STRONG;
    visuals.selection.stroke = Stroke::new(1.0, TEXT_PRIMARY);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    ctx.set_style(style);
}

fn draw_ring_gauge(ui: &mut Ui, size: f32, fraction: f32, accent: Color32, icon: IconKind) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let radius = size * 0.42;

    painter.circle_stroke(center, radius, Stroke::new(5.5, BG_CARD_ALT));

    let clamped = fraction.clamp(0.0, 1.0);
    if clamped > 0.005 {
        let start = -FRAC_PI_2;
        let end = start + TAU * clamped;
        draw_arc(painter, center, radius, start, end, 48, Stroke::new(5.5, accent));
        let dot_pos = Pos2::new(center.x + radius * end.cos(), center.y + radius * end.sin());
        painter.circle_filled(dot_pos, 3.8, TEXT_PRIMARY);
    }

    let icon_rect = Rect::from_center_size(center, Vec2::splat(size * 0.38));
    draw_icon(painter, icon_rect, icon, accent);
}

fn draw_progress_bar(ui: &mut Ui, fraction: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), BG_WINDOW);
    let fill_w = (rect.width() * fraction.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 1.0 {
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        painter.rect_filled(fill_rect, CornerRadius::same(3), color);
    }
}

fn status_badge(ui: &mut Ui, text: &str, text_color: Color32, fill: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(text_color));
        });
}

fn lang_chip(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 22.0), Sense::click());
    let fill = if selected {
        ACCENT_STRONG
    } else if resp.hovered() {
        BG_CARD_ALT
    } else {
        Color32::TRANSPARENT
    };
    let text_color = if selected { Color32::WHITE } else { TEXT_MUTED };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        text_color,
    );
    resp
}

fn icon_pill_button(
    ui: &mut Ui,
    size: Vec2,
    icon: IconKind,
    icon_color: Color32,
    base_fill: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { BG_CARD_ALT } else { base_fill };
    let border = if resp.hovered() { ACCENT } else { BORDER_SUBTLE };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
    draw_icon(
        ui.painter(),
        icon_rect,
        icon,
        if resp.hovered() { ACCENT } else { icon_color },
    );
    resp
}

fn action_tile(
    ui: &mut Ui,
    size: Vec2,
    icon: IconKind,
    label: &str,
    selected: bool,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let fill = if selected {
        ACCENT_FILL
    } else if enabled && resp.hovered() {
        BG_CARD_ALT
    } else {
        BG_CARD
    };
    let stroke = if selected {
        Stroke::new(1.5, ACCENT)
    } else {
        Stroke::new(1.0, BORDER_SUBTLE)
    };
    let fg = if selected {
        ACCENT
    } else if enabled {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };

    ui.painter()
        .rect(rect, CornerRadius::same(11), fill, stroke, egui::StrokeKind::Inside);

    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.top() + 21.0),
        Vec2::splat(18.0),
    );
    draw_icon(ui.painter(), icon_rect, icon, fg);
    ui.painter().text(
        Pos2::new(rect.center().x, rect.bottom() - 13.0),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        if selected { TEXT_PRIMARY } else { TEXT_MUTED },
    );
    resp
}

fn tab_button(
    ui: &mut Ui,
    size: Vec2,
    icon: IconKind,
    label: &str,
    selected: bool,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let fill = if selected {
        BG_CARD_ALT
    } else if enabled && resp.hovered() {
        BG_CARD
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);

    let fg = if selected { ACCENT } else { TEXT_MUTED };
    let text_color = if selected { TEXT_PRIMARY } else { TEXT_MUTED };
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.0),
        text_color,
    );
    let total_w = 14.0 + 6.0 + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    let icon_rect = Rect::from_center_size(
        Pos2::new(start_x + 7.0, rect.center().y),
        Vec2::splat(14.0),
    );
    draw_icon(ui.painter(), icon_rect, icon, fg);
    ui.painter().galley(
        Pos2::new(start_x + 20.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    resp
}

fn preset_chip(ui: &mut Ui, size: Vec2, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if selected {
        ACCENT_FILL
    } else if resp.hovered() {
        Color32::from_rgb(38, 46, 62)
    } else {
        BG_CARD_ALT
    };
    let border = if selected { ACCENT } else { BORDER_SUBTLE };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        if selected { ACCENT } else { TEXT_PRIMARY },
    );
    resp
}

fn number_stepper_card(ui: &mut Ui, width: f32, label: &str, value: &mut u32, min: u32, max: u32) {
    Frame::new()
        .fill(BG_WINDOW)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            ui.set_width((width - 18.0).max(60.0));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(label).size(10.5).color(TEXT_MUTED));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let btn_sz = Vec2::new(26.0, 26.0);
                    if step_btn(ui, btn_sz, "−").clicked() {
                        *value = if *value <= min { max } else { *value - 1 };
                    }
                    let text_w = (ui.available_width() - 30.0).max(28.0);
                    ui.add_sized(
                        Vec2::new(text_w, 26.0),
                        egui::DragValue::new(value)
                            .range(min..=max)
                            .speed(0.25)
                            .custom_formatter(|v, _| format!("{:02}", v as u32)),
                    );
                    if step_btn(ui, btn_sz, "+").clicked() {
                        *value = if *value >= max { min } else { *value + 1 };
                    }
                });
            });
        });
}

fn step_btn(ui: &mut Ui, size: Vec2, text: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() {
        Color32::from_rgb(44, 54, 72)
    } else {
        BG_CARD_ALT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(14.0),
        TEXT_PRIMARY,
    );
    resp
}

fn toggle_switch(ui: &mut Ui, on: &mut bool, active_color: Color32) -> egui::Response {
    let desired_size = Vec2::new(36.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired_size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let radius = rect.height() * 0.5;
    let bg = if *on { active_color } else { BORDER_SUBTLE };
    ui.painter().rect_filled(rect, CornerRadius::same(radius as u8), bg);
    let knob_x = if *on {
        rect.right() - radius
    } else {
        rect.left() + radius
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), radius - 3.0, Color32::WHITE);
    resp
}

fn big_action_button(
    ui: &mut Ui,
    size: Vec2,
    icon: IconKind,
    label: &str,
    base_color: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.is_pointer_button_down_on() {
        base_color.gamma_multiply(0.85)
    } else if resp.hovered() {
        base_color.gamma_multiply(1.12)
    } else {
        base_color
    };
    ui.painter().rect_filled(rect, CornerRadius::same(11), fill);

    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(14.0),
        Color32::WHITE,
    );
    let content_w = 18.0 + 8.0 + galley.size().x;
    let start_x = rect.center().x - content_w * 0.5;
    let icon_rect = Rect::from_center_size(
        Pos2::new(start_x + 9.0, rect.center().y),
        Vec2::splat(16.0),
    );
    draw_icon(ui.painter(), icon_rect, icon, Color32::WHITE);
    ui.painter().galley(
        Pos2::new(start_x + 26.0, rect.center().y - galley.size().y * 0.5),
        galley,
        Color32::WHITE,
    );
    resp
}

fn small_accent_button(ui: &mut Ui, label: &str, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(96.0, 28.0), Sense::click());
    let fill = if resp.hovered() {
        color.gamma_multiply(1.12)
    } else {
        color
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    resp
}
