use egui::{vec2, CornerRadius, RichText, ScrollArea, Sense};

use crate::app::FloweryApp;
use crate::core::logger::LogCategory;
use crate::core::models::{ComponentKind, PingMode, ThemeMode};
use crate::core::updater::has_required_binaries;
use crate::platform::autostart::set_autostart;
use crate::platform::open_folder;
use crate::theme::{glass_card, primary_button, secondary_button, Palette, RADIUS_BADGE};

pub fn render_settings(app: &mut FloweryApp, ctx: &egui::Context, ui: &mut egui::Ui, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Настройки").size(24.0).color(p.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if secondary_button(ui, p, "Папка данных").clicked() {
                open_folder(&app.paths.root);
            }
        });
    });
    ui.add_space(12.0);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. Ядра и обновления с GitHub
            let (has_xray, has_sb, has_t2p, has_geo) = has_required_binaries(&app.paths);
            glass_card(ui, p, 16, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Ядра и гео-базы (GitHub Releases)").size(15.5).color(p.text_primary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, p, "Скачать / обновить всё").clicked() {
                            app.download_all_components();
                        }
                    });
                });
                ui.add_space(6.0);
                ui.checkbox(
                    &mut app.data.settings.use_proxy_for_updates,
                    "Скачивать через активный локальный прокси (если GitHub недоступен напрямую)",
                );
                ui.add_space(10.0);

                let rows = [
                    (
                        ComponentKind::Xray,
                        has_xray,
                        app.data.installed_versions.xray.clone().unwrap_or_else(|| "не установлен".into()),
                    ),
                    (
                        ComponentKind::SingBox,
                        has_sb,
                        app.data.installed_versions.sing_box.clone().unwrap_or_else(|| "не установлен".into()),
                    ),
                    (
                        ComponentKind::Tun2Proxy,
                        has_t2p,
                        app.data.installed_versions.tun2proxy.clone().unwrap_or_else(|| "не установлен".into()),
                    ),
                    (
                        ComponentKind::GeoData,
                        has_geo,
                        if has_geo {
                            "geoip.dat + geosite.dat готовы".to_string()
                        } else {
                            "не скачаны".to_string()
                        },
                    ),
                ];

                let mut start_download = None;
                for (kind, ok, ver) in rows {
                    let prog = app.update_progress.get(&kind).cloned();
                    let busy = prog.as_ref().is_some_and(|pr| !pr.done);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(kind.label()).size(13.5).color(p.text_primary));
                        ui.label(
                            RichText::new(&ver)
                                .monospace()
                                .size(11.5)
                                .color(if ok { p.positive } else { p.warning }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if busy {
                                "Загрузка…"
                            } else if ok {
                                "Обновить"
                            } else {
                                "Скачать"
                            };
                            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                                start_download = Some(kind);
                            }
                        });
                    });

                    if let Some(pr) = prog {
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(&pr.status)
                                .monospace()
                                .size(11.0)
                                .color(if pr.error.is_some() { p.negative } else { p.text_secondary }),
                        );
                        if !pr.done {
                            if let Some(total) = pr.total.filter(|&t| t > 0) {
                                let frac = (pr.downloaded as f32 / total as f32).clamp(0.0, 1.0);
                                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
                                ui.painter().rect_filled(bar, CornerRadius::same(RADIUS_BADGE), p.raised_bg);
                                let fill = egui::Rect::from_min_size(bar.min, vec2(bar.width() * frac, 5.0));
                                ui.painter().rect_filled(fill, CornerRadius::same(RADIUS_BADGE), p.accent);
                            }
                        }
                    }
                    ui.add_space(6.0);
                }
                if let Some(kind) = start_download {
                    app.start_download_component(kind);
                }
            });

            ui.add_space(12.0);

            // 2. Сеть и TUN
            let mut dirty = false;
            glass_card(ui, p, 16, |ui| {
                ui.label(RichText::new("Сеть, DNS и TUN").size(15.5).color(p.text_primary));
                ui.add_space(8.0);
                egui::Grid::new("net_settings_grid")
                    .num_columns(2)
                    .spacing([24.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("SOCKS5 порт");
                        dirty |= ui.add(egui::DragValue::new(&mut app.data.settings.socks_port).range(1024..=65535)).changed();
                        ui.end_row();

                        ui.label("HTTP порт");
                        dirty |= ui.add(egui::DragValue::new(&mut app.data.settings.http_port).range(1024..=65535)).changed();
                        ui.end_row();

                        ui.label("Имя TUN-интерфейса");
                        dirty |= ui.add(egui::TextEdit::singleline(&mut app.data.settings.tun_interface_name).desired_width(220.0)).changed();
                        ui.end_row();

                        ui.label("MTU");
                        dirty |= ui.add(egui::DragValue::new(&mut app.data.settings.mtu).range(1200..=1500)).changed();
                        ui.end_row();

                        ui.label("Удалённый DNS (VPN)");
                        dirty |= ui.add(egui::TextEdit::singleline(&mut app.data.settings.dns_remote).desired_width(260.0).font(egui::TextStyle::Monospace)).changed();
                        ui.end_row();

                        ui.label("Прямой DNS (RU/LAN)");
                        dirty |= ui.add(egui::TextEdit::singleline(&mut app.data.settings.dns_direct).desired_width(260.0).font(egui::TextStyle::Monospace)).changed();
                        ui.end_row();
                    });
                ui.add_space(6.0);
                dirty |= ui.checkbox(&mut app.data.settings.allow_insecure_default, "Разрешить allowInsecure по умолчанию (если сервер с самоподписанным TLS)").changed();
            });

            ui.add_space(12.0);

            // 3. Пинг
            glass_card(ui, p, 16, |ui| {
                ui.label(RichText::new("Пинг и проверка связи").size(15.5).color(p.text_primary));
                ui.add_space(8.0);
                egui::Grid::new("ping_settings_grid")
                    .num_columns(2)
                    .spacing([24.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("URL проверки (204)");
                        dirty |= ui.add(egui::TextEdit::singleline(&mut app.data.settings.ping_url).desired_width(300.0).font(egui::TextStyle::Monospace)).changed();
                        ui.end_row();

                        ui.label("Таймаут (мс)");
                        dirty |= ui.add(egui::DragValue::new(&mut app.data.settings.ping_timeout_ms).range(500..=15000).speed(100)).changed();
                        ui.end_row();

                        ui.label("Параллельность");
                        dirty |= ui.add(egui::DragValue::new(&mut app.data.settings.ping_concurrency).range(1..=32)).changed();
                        ui.end_row();

                        ui.label("Режим по умолчанию");
                        ui.horizontal(|ui| {
                            dirty |= ui.selectable_value(&mut app.data.settings.ping_mode, PingMode::Tcp, "TCP").changed();
                            dirty |= ui.selectable_value(&mut app.data.settings.ping_mode, PingMode::UrlTest, "HTTP 204").changed();
                        });
                        ui.end_row();
                    });
                dirty |= ui.checkbox(&mut app.data.settings.auto_sort_by_ping, "Автоматически сортировать серверы по пингу после теста").changed();
            });

            ui.add_space(12.0);

            // 4. Интеграция с Windows и внешний вид
            glass_card(ui, p, 16, |ui| {
                ui.label(RichText::new("Windows и интерфейс").size(15.5).color(p.text_primary));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Тема:");
                    if ui.selectable_value(&mut app.data.settings.theme, ThemeMode::Dark, "Тёмная").changed() {
                        app.apply_current_theme(ctx);
                        dirty = true;
                    }
                    if ui.selectable_value(&mut app.data.settings.theme, ThemeMode::Light, "Светлая").changed() {
                        app.apply_current_theme(ctx);
                        dirty = true;
                    }
                });
                ui.add_space(6.0);
                dirty |= ui.checkbox(&mut app.data.settings.close_to_tray, "Сворачивать в трей при закрытии окна").changed();
                dirty |= ui.checkbox(&mut app.data.settings.auto_connect, "Автоподключение при запуске приложения").changed();
                dirty |= ui.checkbox(&mut app.data.settings.auto_failover, "Автопереключение на следующий рабочий сервер при обрыве связи").changed();
                if ui.checkbox(&mut app.data.settings.autostart, "Автозапуск с Windows (без окна UAC через Планировщик задач)").changed() {
                    match set_autostart(app.data.settings.autostart, &app.logger) {
                        Ok(()) => app.toast("Автозапуск обновлён"),
                        Err(e) => {
                            app.data.settings.autostart = !app.data.settings.autostart;
                            app.toast(&e);
                        }
                    }
                    dirty = true;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Глобальный хоткей вкл/выкл:");
                    ui.add(egui::TextEdit::singleline(&mut app.data.settings.hotkey).desired_width(160.0).font(egui::TextStyle::Monospace));
                    if secondary_button(ui, p, "Применить").clicked() {
                        let combo = app.data.settings.hotkey.clone();
                        app.apply_hotkey(&combo);
                        dirty = true;
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("HWID машины: {} ({})", app.device.hwid, app.device.device_model))
                        .monospace()
                        .size(11.0)
                        .color(p.text_muted),
                );
            });

            if dirty {
                app.logger.debug(LogCategory::Config, "Изменены настройки", "Настройки сохранены в state.json", None);
                app.save();
            }
        });
}
