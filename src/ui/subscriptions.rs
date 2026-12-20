use egui::{vec2, CornerRadius, RichText, ScrollArea, Sense};

use crate::app::FloweryApp;
use crate::core::logger::LogCategory;
use crate::core::subscription::{format_bytes, format_expire, UA_PRESETS};
use crate::icons::{draw_icon, Icon};
use crate::theme::{glass_card, primary_button, secondary_button, Palette, RADIUS_BADGE};

pub fn render_subscriptions(app: &mut FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Подписки").size(24.0).color(p.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !app.data.subscriptions.is_empty() && secondary_button(ui, p, "Обновить все").clicked() {
                app.refresh_all_subscriptions();
            }
            if primary_button(ui, p, "Добавить подписку").clicked() {
                app.show_add_sub = !app.show_add_sub;
            }
        });
    });

    ui.add_space(12.0);

    if app.show_add_sub {
        glass_card(ui, p, 18, |ui| {
            ui.label(RichText::new("Подписка из Telegram-бота").size(15.0).color(p.text_primary));
            ui.add_space(8.0);
            ui.label(RichText::new("Ссылка подписки (https://...)").size(12.0).color(p.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.new_sub_url)
                    .hint_text("https://sub.example.com/api/...")
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
            ui.add_space(8.0);
            egui::CollapsingHeader::new(
                RichText::new("Дополнительные настройки (трогай, только если бот не отдаёт подписку)")
                    .size(12.0)
                    .color(p.text_secondary),
            )
            .id_salt("new_sub_advanced")
            .default_open(false)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Название (необязательно)").size(12.0).color(p.text_secondary));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.new_sub_name)
                                .hint_text("Подтянется автоматически")
                                .desired_width(240.0),
                        );
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("User-Agent для бота").size(12.0).color(p.text_secondary));
                        egui::ComboBox::from_id_salt("new_sub_ua")
                            .selected_text(&app.new_sub_ua)
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                for (label, val) in UA_PRESETS {
                                    ui.selectable_value(&mut app.new_sub_ua, (*val).to_string(), *label);
                                }
                            });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut app.new_sub_hwid, "Отправлять HWID-заголовки (для лимита устройств у бота)");
                    ui.add_space(16.0);
                    ui.label(RichText::new("Автообновление (ч):").size(12.5).color(p.text_secondary));
                    ui.add(egui::DragValue::new(&mut app.new_sub_interval).range(1..=168));
                });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if primary_button(ui, p, "Сохранить и загрузить").clicked() {
                    app.add_subscription();
                }
                if secondary_button(ui, p, "Отмена").clicked() {
                    app.show_add_sub = false;
                }
            });
        });
        ui.add_space(12.0);
    }

    if app.data.subscriptions.is_empty() {
        glass_card(ui, p, 24, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Подписок пока нет").size(15.0).color(p.text_primary));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("FloweryXray — бесплатный клиент без встроенных серверов. Нажми «Добавить подписку» и вставь https://-ссылку от твоего VPN-сервиса или Telegram-бота.")
                        .size(13.0)
                        .color(p.text_secondary),
                );
            });
        });
        return;
    }

    let mut refresh_id = None;
    let mut delete_id = None;
    let mut toggle_hwid_id = None;

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for sub in &app.data.subscriptions {
                let is_busy = app.sub_updating.contains(&sub.id);
                glass_card(ui, p, 16, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&sub.name).size(15.5).color(p.text_primary));
                            let short_url = if sub.url.chars().count() > 64 {
                                format!("{}…", sub.url.chars().take(64).collect::<String>())
                            } else {
                                sub.url.clone()
                            };
                            ui.label(RichText::new(short_url).monospace().size(11.5).color(p.text_muted));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, p, "Удалить").clicked() {
                                delete_id = Some(sub.id);
                            }
                            let label = if is_busy { "Обновление…" } else { "Обновить" };
                            if ui.add_enabled(!is_busy, egui::Button::new(label)).clicked() {
                                refresh_id = Some(sub.id);
                            }
                        });
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Серверов: {}", sub.server_count))
                                .monospace()
                                .size(12.0)
                                .color(p.text_secondary),
                        );
                        ui.label(RichText::new("·").color(p.text_muted));
                        ui.label(
                            RichText::new(format!("UA: {}", sub.user_agent))
                                .monospace()
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        ui.label(RichText::new("·").color(p.text_muted));
                        let hwid_text = if sub.send_hwid { "HWID: вкл" } else { "HWID: выкл" };
                        if ui.small_button(hwid_text).clicked() {
                            toggle_hwid_id = Some(sub.id);
                        }
                        if let Some(dt) = sub.last_updated {
                            ui.label(RichText::new("·").color(p.text_muted));
                            ui.label(
                                RichText::new(format!("Обн.: {}", dt.with_timezone(&chrono::Local).format("%d.%m %H:%M")))
                                    .monospace()
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                        }
                    });

                    // Трафик и срок действия из Subscription-Userinfo
                    if let Some(info) = &sub.user_info {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let used_str = format_bytes(info.used());
                            let total_str = if info.total > 0 {
                                format_bytes(info.total)
                            } else {
                                "∞".into()
                            };
                            ui.label(
                                RichText::new(format!("Трафик: {used_str} / {total_str}"))
                                    .monospace()
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let exp_text = format_expire(info.expire);
                                let exp_color = match info.expire {
                                    Some(t) => {
                                        let diff = t - chrono::Utc::now().timestamp();
                                        if diff <= 0 {
                                            p.negative
                                        } else if diff < 3 * 86400 {
                                            p.warning
                                        } else {
                                            p.text_secondary
                                        }
                                    }
                                    None => p.text_muted,
                                };
                                let exp_tip = match info.expire.and_then(|t| chrono::DateTime::from_timestamp(t, 0)) {
                                    Some(dt) => format!(
                                        "Подписка действует до {}",
                                        dt.with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M")
                                    ),
                                    None => "Бот не передал дату окончания подписки".into(),
                                };
                                ui.label(
                                    RichText::new(exp_text)
                                        .size(12.0)
                                        .color(exp_color),
                                )
                                .on_hover_text(exp_tip);
                            });
                        });
                        if let Some(frac) = info.fraction() {
                            ui.add_space(4.0);
                            let (bar_rect, _) =
                                ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar_rect, CornerRadius::same(RADIUS_BADGE), p.raised_bg);
                            let fill_w = (bar_rect.width() * frac).max(4.0);
                            let fill_rect = egui::Rect::from_min_size(bar_rect.min, vec2(fill_w, 6.0));
                            let bar_color = if frac > 0.9 { p.negative } else { p.accent };
                            ui.painter()
                                .rect_filled(fill_rect, CornerRadius::same(RADIUS_BADGE), bar_color);
                        }
                    }

                    // Реальная ошибка последней загрузки
                    if let Some(err) = &sub.last_error {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            draw_icon(ui.painter(), ir, Icon::Alert, p.negative);
                            ui.label(RichText::new(err).size(12.0).color(p.negative));
                        });
                    }
                });
                ui.add_space(8.0);
            }
        });

    if let Some(id) = toggle_hwid_id {
        if let Some(s) = app.data.subscriptions.iter_mut().find(|x| x.id == id) {
            s.send_hwid = !s.send_hwid;
            app.logger.info(
                LogCategory::Sub,
                "Переключатель HWID",
                format!("Подписка «{}»: HWID={}", s.name, s.send_hwid),
                None,
            );
            app.save();
        }
    }
    if let Some(id) = refresh_id {
        app.refresh_subscription(id);
    }
    if let Some(id) = delete_id {
        app.data.subscriptions.retain(|s| s.id != id);
        app.data.servers.retain(|srv| srv.subscription_id != Some(id));
        app.logger.info(LogCategory::Sub, "Удаление подписки", "Подписка и её серверы удалены", None);
        app.save();
    }
}
