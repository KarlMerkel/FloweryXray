use egui::{vec2, CornerRadius, RichText, ScrollArea, Sense, Stroke, StrokeKind};

use crate::app::FloweryApp;
use crate::core::logger::{LogCategory, LogLevel};
use crate::icons::{draw_icon, Icon};
use crate::platform::open_folder;
use crate::theme::{glass_card, primary_button, secondary_button, Palette, RADIUS_BADGE, RADIUS_CONTROL};

pub fn render_logs(app: &mut FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Логи и ошибки").size(24.0).color(p.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary_button(ui, p, "Скопировать отчёт").clicked() {
                let report = app.build_diagnostic_report();
                ui.ctx().copy_text(report);
                app.toast("Диагностический отчёт скопирован в буфер");
            }
            if secondary_button(ui, p, "Папка логов").clicked() {
                open_folder(&app.logger.log_dir());
            }
            if secondary_button(ui, p, "Очистить процессы").clicked() {
                app.kill_stale_processes();
            }
            if secondary_button(ui, p, "Очистить окно").clicked() {
                app.logger.clear();
                app.selected_log_id = None;
            }
        });
    });

    ui.add_space(10.0);

    // Панель фильтров: поиск + уровень + категория
    glass_card(ui, p, 10, |ui| {
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            draw_icon(ui.painter(), ir, Icon::Search, p.text_muted);
            ui.add(
                egui::TextEdit::singleline(&mut app.log_search)
                    .hint_text("Поиск по действию, тексту, ошибке…")
                    .frame(false)
                    .desired_width(220.0),
            );
            ui.separator();
            for (lvl, label) in [
                (LogLevel::Trace, "Все"),
                (LogLevel::Debug, "Отладка+"),
                (LogLevel::Info, "Инфо+"),
                (LogLevel::Warn, "Внимание+"),
                (LogLevel::Error, "Ошибки"),
            ] {
                let sel = app.log_min_level == lvl;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.0)
                        .color(if sel { p.accent_text } else { p.text_secondary }),
                )
                .fill(if sel { p.accent } else { p.raised_bg })
                .corner_radius(CornerRadius::same(RADIUS_BADGE));
                if ui.add(btn).clicked() {
                    app.log_min_level = lvl;
                }
            }
            ui.separator();
            let cat_text = app.log_category_filter.map(|c| c.tag()).unwrap_or("Все кат.");
            egui::ComboBox::from_id_salt("log_cat_filter")
                .selected_text(cat_text)
                .width(90.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.log_category_filter, None, "Все кат.");
                    for &c in LogCategory::all() {
                        ui.selectable_value(&mut app.log_category_filter, Some(c), c.tag());
                    }
                });
        });
    });

    ui.add_space(10.0);

    let entries = app.logger.snapshot();
    let q = app.log_search.trim().to_lowercase();
    let filtered: Vec<_> = entries
        .iter()
        .rev()
        .filter(|e| {
            if e.level < app.log_min_level {
                return false;
            }
            if let Some(cat) = app.log_category_filter {
                if e.category != cat {
                    return false;
                }
            }
            if !q.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    e.action,
                    e.message,
                    e.detail.as_deref().unwrap_or(""),
                    e.hint.as_ref().map(|h| h.title.as_str()).unwrap_or("")
                )
                .to_lowercase();
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .take(400)
        .collect();

    // Показываем сводную карточку самой свежей расшифрованной ошибки
    if let Some(last_hint_entry) = filtered.iter().find(|e| e.hint.is_some()) {
        if let Some(h) = &last_hint_entry.hint {
            glass_card(ui, p, 14, |ui| {
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                    draw_icon(ui.painter(), ir, Icon::Alert, p.negative);
                    ui.label(RichText::new(&h.title).size(14.0).color(p.text_primary));
                    ui.label(RichText::new(&h.code).monospace().size(11.0).color(p.negative));
                });
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Причина: {}", h.cause)).size(12.5).color(p.text_secondary));
                ui.label(RichText::new(format!("Что сделать: {}", h.action)).size(12.5).color(p.accent));
            });
            ui.add_space(10.0);
        }
    }

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for e in filtered {
                let expanded = app.selected_log_id == Some(e.id);
                let lvl_color = match e.level {
                    LogLevel::Error => p.negative,
                    LogLevel::Warn => p.warning,
                    LogLevel::Info => p.accent,
                    LogLevel::Debug => p.text_secondary,
                    LogLevel::Trace => p.text_muted,
                };
                let bg = if expanded {
                    p.raised_bg
                } else {
                    p.glass_fill
                };

                let resp = egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if e.level == LogLevel::Error { p.negative_soft } else { p.hairline },
                    ))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(e.timestamp.format("%H:%M:%S%.3f").to_string())
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_muted),
                            );
                            ui.label(
                                RichText::new(e.level.short())
                                    .monospace()
                                    .size(11.0)
                                    .color(lvl_color),
                            );
                            ui.label(
                                RichText::new(format!("[{}]", e.category.tag()))
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_secondary),
                            );
                            ui.label(
                                RichText::new(&e.action)
                                    .size(12.0)
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new("—")
                                    .size(12.0)
                                    .color(p.text_muted),
                            );
                            ui.label(
                                RichText::new(&e.message)
                                    .size(12.0)
                                    .color(if e.level == LogLevel::Error { p.negative } else { p.text_secondary }),
                            );
                        });

                        if expanded {
                            if let Some(d) = &e.detail {
                                ui.add_space(4.0);
                                egui::Frame::new()
                                    .fill(p.sidebar_bg)
                                    .corner_radius(CornerRadius::same(RADIUS_BADGE))
                                    .inner_margin(8)
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(d).monospace().size(11.0).color(p.text_secondary));
                                    });
                            }
                            if let Some(h) = &e.hint {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("{} — {}", h.title, h.action))
                                        .size(12.0)
                                        .color(p.accent),
                                );
                            }
                            ui.add_space(4.0);
                            if ui.small_button("Скопировать запись").clicked() {
                                let txt = format!(
                                    "[{}] [{}] [{}] {}: {}\n{}",
                                    e.timestamp.format("%Y-%m-%d %H:%M:%S%.3f"),
                                    e.level.short(),
                                    e.category.tag(),
                                    e.action,
                                    e.message,
                                    e.detail.as_deref().unwrap_or("")
                                );
                                ui.ctx().copy_text(txt);
                                app.toast("Запись скопирована");
                            }
                        }
                    })
                    .response;

                let click = ui.interact(resp.rect, ui.id().with(("log_row", e.id)), Sense::click());
                if click.clicked() {
                    app.selected_log_id = if expanded { None } else { Some(e.id) };
                }
                if click.hovered() && !expanded {
                    ui.painter().rect_stroke(
                        resp.rect,
                        CornerRadius::same(RADIUS_CONTROL),
                        Stroke::new(1.0_f32, p.hairline_strong),
                        StrokeKind::Inside,
                    );
                }

                ui.add_space(3.0);
            }
        });
}
