use egui::{
    vec2, Align2, CornerRadius, FontId, Margin, Pos2, RichText, ScrollArea, Sense, Stroke,
    StrokeKind,
};

use crate::app::{FloweryApp, VerifyState};
use crate::core::error_translator::translate_error;
use crate::core::logger::LogCategory;
use crate::core::models::{ConnectionPhase, CoreKind, TunnelMode};
use crate::core::updater::has_required_binaries;
use crate::flags::{draw_flag, split_flag_and_name};
use crate::icons::{draw_icon, Icon};
use crate::mascot::MascotState;
use crate::theme::{
    primary_button, secondary_button, segmented_control, Palette, RADIUS_CARD, RADIUS_CONTROL,
};
use crate::ui::Page;

pub fn render_dashboard(app: &mut FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    let (has_xray, has_sb, has_t2p, _has_geo) = has_required_binaries(&app.paths);
    let cores_ready = has_xray || has_sb;
    let has_servers = !app.data.servers.is_empty();
    let has_active = app.active_server().is_some();
    let downloading_any = app.update_progress.values().any(|pr| !pr.done);
    let effective_core = app
        .active_server()
        .map(|s| s.effective_core(app.data.settings.core))
        .unwrap_or(app.data.settings.core);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. Верхняя панель
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Подключение").size(22.0).color(p.text_primary));
                    let mode_str = format!(
                        "{} · {}",
                        effective_core.label(),
                        app.data.settings.tunnel_mode.label()
                    );
                    ui.label(RichText::new(mode_str).size(12.5).color(p.text_secondary));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, p, "Очистить процессы")
                        .on_hover_text(
                            "Завершить зависшие процессы xray / sing-box / tun2proxy и сбросить прокси",
                        )
                        .clicked()
                    {
                        app.kill_stale_processes();
                    }
                    if has_servers
                        && secondary_button(ui, p, "Лучший пинг")
                            .on_hover_text("Выбрать сервер с минимальной задержкой")
                            .clicked()
                    {
                        app.select_best_server();
                    }
                });
            });

            ui.add_space(12.0);

            // 2. Компактный баннер последней ошибки (только если есть ошибка)
            if let Some(err_entry) = app.logger.last_error() {
                egui::Frame::new()
                    .fill(p.negative_soft)
                    .stroke(Stroke::new(1.0_f32, p.negative.gamma_multiply(0.35)))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL + 1))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (ir, _) =
                                ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                            draw_icon(ui.painter(), ir, Icon::Alert, p.negative);
                            let (title, hint) = if let Some(h) = &err_entry.hint {
                                (h.title.as_str(), h.action.as_str())
                            } else {
                                (err_entry.action.as_str(), err_entry.message.as_str())
                            };
                            ui.label(RichText::new(title).size(13.0).color(p.text_primary));
                            ui.label(RichText::new("—").size(12.0).color(p.text_muted));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(hint).size(12.0).color(p.text_secondary),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Скрыть").clicked() {
                                        app.logger.clear_last_error();
                                    }
                                    if ui.small_button("Логи").clicked() {
                                        app.page = Page::Logs;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(12.0);
            }

            // 3. Основной 2-колоночный блок (равная высота 368px)
            let gap = 12.0_f32;
            let main_h = 368.0_f32;
            let avail_w = ui.available_width();
            let left_w = ((avail_w - gap) * 0.56).floor().max(300.0);
            let right_w = (avail_w - gap - left_w).max(260.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;

                // ЛЕВАЯ КОЛОНКА — Управление подключением
                ui.allocate_ui_with_layout(
                    vec2(left_w, main_h),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        egui::Frame::new()
                            .fill(p.glass_fill)
                            .stroke(Stroke::new(1.0_f32, p.hairline))
                            .corner_radius(CornerRadius::same(RADIUS_CARD))
                            .inner_margin(Margin::same(20))
                            .show(ui, |ui| {
                                ui.set_min_size(vec2(left_w - 40.0, main_h - 40.0));
                                ui.set_max_width(left_w - 40.0);

                                ui.vertical_centered(|ui| {
                                    let is_connecting = app.phase.is_busy()
                                        && !matches!(app.phase, ConnectionPhase::Stopping);
                                    let is_stopping =
                                        matches!(app.phase, ConnectionPhase::Stopping);
                                    let is_verifying = app.phase.is_connected()
                                        && matches!(app.verify_state, VerifyState::Checking);
                                    let is_verify_failed = app.phase.is_connected()
                                        && matches!(app.verify_state, VerifyState::Failed(_));

                                    ui.add_space(if is_connecting || is_verify_failed || matches!(app.phase, ConnectionPhase::Failed(_)) {
                                        10.0
                                    } else {
                                        18.0
                                    });

                                    // Компактная круглая кнопка питания с чётким пиксельным маскотом 1:1 (64×64)
                                    let dial_size = 104.0_f32;
                                    let (dial_rect, resp) = ui.allocate_exact_size(
                                        vec2(dial_size, dial_size),
                                        Sense::click(),
                                    );
                                    let c = dial_rect.center();
                                    let outer_r = 49.0_f32;
                                    let inner_r = 42.0_f32;

                                    let ready_to_connect = cores_ready && has_active;
                                    let state_color = match &app.phase {
                                        ConnectionPhase::Connected if is_verifying => p.accent,
                                        ConnectionPhase::Connected if is_verify_failed => p.warning,
                                        ConnectionPhase::Connected => p.positive,
                                        ConnectionPhase::Failed(_) => p.negative,
                                        ph if ph.is_busy() => p.accent,
                                        _ if resp.hovered() && ready_to_connect => p.accent,
                                        _ => p.hairline_strong,
                                    };
                                    // Тёмный бейдж даже на светлой теме, чтобы белый пиксель-спрайт всегда чётко читался
                                    let inner_fill = if resp.hovered() {
                                        egui::Color32::from_rgb(28, 31, 38)
                                    } else {
                                        egui::Color32::from_rgb(16, 18, 23)
                                    };

                                    ui.painter().circle_filled(c, outer_r, p.trough_bg);
                                    ui.painter().circle_stroke(
                                        c,
                                        outer_r,
                                        Stroke::new(1.0_f32, p.hairline),
                                    );
                                    if is_connecting || is_stopping || is_verifying {
                                        let t = ui.input(|i| i.time) as f32;
                                        draw_spinner_arc(
                                            ui.painter(),
                                            c,
                                            outer_r,
                                            t * 3.8,
                                            1.75,
                                            p.accent,
                                            2.0_f32,
                                        );
                                    }
                                    ui.painter().circle_filled(c, inner_r, inner_fill);
                                    ui.painter().circle_stroke(
                                        c,
                                        inner_r,
                                        Stroke::new(1.5_f32, state_color),
                                    );

                                    let mascot_state = match &app.phase {
                                        ConnectionPhase::Connected if is_verifying => MascotState::Connecting,
                                        ConnectionPhase::Connected if is_verify_failed => MascotState::Warn,
                                        ConnectionPhase::Connected => MascotState::Connected,
                                        ConnectionPhase::Failed(_) => MascotState::Error,
                                        ph if ph.is_busy() => MascotState::Connecting,
                                        _ => MascotState::Idle,
                                    };
                                    let mascot_rect =
                                        egui::Rect::from_center_size(c, vec2(64.0, 64.0));
                                    app.mascot.draw(ui, mascot_state, mascot_rect);

                                    let hover_tip = if app.phase.is_connected() {
                                        "Нажми, чтобы отключиться"
                                    } else if is_connecting {
                                        "Нажми, чтобы отменить подключение"
                                    } else if is_stopping {
                                        "Останавливаем туннель…"
                                    } else if !cores_ready {
                                        "Сначала скачай ядра (шаг 1 справа)"
                                    } else if !has_active {
                                        "Сначала добавь подписку и выбери сервер"
                                    } else {
                                        "Нажми, чтобы подключиться"
                                    };

                                    if resp.on_hover_text(hover_tip).clicked() && !is_stopping {
                                        if !cores_ready && !is_connecting {
                                            app.page = Page::Settings;
                                            app.toast("Скачай ядра в разделе «Настройки»");
                                        } else if !has_active && !is_connecting {
                                            if has_servers {
                                                app.page = Page::Servers;
                                                app.toast("Выбери сервер из списка");
                                            } else {
                                                app.show_add_sub = true;
                                                app.page = Page::Subscriptions;
                                                app.toast("Добавь ссылку подписки из Telegram-бота");
                                            }
                                        } else {
                                            app.logger.info(
                                                LogCategory::Ui,
                                                "Клик: кнопка подключения",
                                                if app.phase.is_connected() || is_connecting {
                                                    "Запрос остановки/отмены туннеля"
                                                } else {
                                                    "Запрос запуска туннеля"
                                                },
                                                None,
                                            );
                                            app.toggle_connection();
                                        }
                                    }

                                    ui.add_space(12.0);

                                    // Заголовок и понятное объяснение текущего момента
                                    let active_title = app
                                        .active_server()
                                        .map(|s| split_flag_and_name(s.display_title()).1.to_string());
                                    let failure_hint = match &app.phase {
                                        ConnectionPhase::Failed(raw) => translate_error(raw),
                                        _ => None,
                                    };

                                    let (status_title, status_color) = match &app.phase {
                                        ConnectionPhase::Connected => match &app.verify_state {
                                            VerifyState::Checking => ("Туннель запущен".to_string(), p.accent),
                                            VerifyState::Failed(_) => ("Сервер не отвечает".to_string(), p.warning),
                                            _ => ("Подключено".to_string(), p.positive),
                                        },
                                        ConnectionPhase::Failed(_) => {
                                            let t = failure_hint
                                                .as_ref()
                                                .map(|h| h.title.clone())
                                                .unwrap_or_else(|| "Не удалось подключиться".into());
                                            (t, p.negative)
                                        }
                                        ConnectionPhase::CheckingBinaries => ("Проверка файлов…".into(), p.accent),
                                        ConnectionPhase::GeneratingConfig => ("Подготовка конфига…".into(), p.accent),
                                        ConnectionPhase::StartingCore => ("Запуск ядра…".into(), p.accent),
                                        ConnectionPhase::StartingTun => ("Поднятие адаптера…".into(), p.accent),
                                        ConnectionPhase::ApplyingProxy => ("Настройка прокси…".into(), p.accent),
                                        ConnectionPhase::VerifyingConnection => ("Проверка связи…".into(), p.accent),
                                        ConnectionPhase::Stopping => ("Отключение…".into(), p.text_secondary),
                                        ConnectionPhase::Disconnected => ("Отключено".into(), p.text_primary),
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(status_title)
                                                .size(17.0)
                                                .color(status_color),
                                        )
                                        .truncate(),
                                    );

                                    ui.add_space(3.0);

                                    let elapsed_suffix = app
                                        .connect_started
                                        .map(|t| format!(" · {:.1} сек", t.elapsed().as_secs_f32()))
                                        .unwrap_or_default();

                                    let hint_text = match &app.phase {
                                        ConnectionPhase::Connected => {
                                            let up = app.format_uptime().unwrap_or_else(|| "00:00".into());
                                            match &app.verify_state {
                                                VerifyState::Checking => {
                                                    format!("{up} · проверяем доступ в интернет…")
                                                }
                                                VerifyState::Ok(ms) => {
                                                    if let Some(start_ms) = app.last_connect_elapsed_ms {
                                                        format!("{up} · {ms} мс · старт {:.1} с", start_ms as f32 / 1000.0)
                                                    } else {
                                                        format!("{up} · {ms} мс · интернет работает")
                                                    }
                                                }
                                                VerifyState::Failed(_) => {
                                                    "Туннель работает, но сайты не отвечают".into()
                                                }
                                                VerifyState::Idle => format!("{up} · туннель работает"),
                                            }
                                        }
                                        ConnectionPhase::CheckingBinaries => {
                                            format!("Проверяем ядро и драйвер{elapsed_suffix}")
                                        }
                                        ConnectionPhase::GeneratingConfig => {
                                            format!("Собираем правила и настройки{elapsed_suffix}")
                                        }
                                        ConnectionPhase::StartingCore => {
                                            format!(
                                                "Открываем порт 127.0.0.1:{}{elapsed_suffix}",
                                                app.data.settings.socks_port
                                            )
                                        }
                                        ConnectionPhase::StartingTun => {
                                            format!(
                                                "Создаём адаптер {} и маршруты{elapsed_suffix}",
                                                app.data.settings.tun_interface_name
                                            )
                                        }
                                        ConnectionPhase::ApplyingProxy => {
                                            format!("Включаем системный прокси Windows{elapsed_suffix}")
                                        }
                                        ConnectionPhase::VerifyingConnection => {
                                            format!("Проверяем доступ в интернет{elapsed_suffix}")
                                        }
                                        ConnectionPhase::Stopping => {
                                            "Останавливаем ядро и возвращаем сеть Windows".into()
                                        }
                                        ConnectionPhase::Failed(raw) => {
                                            if let Some(h) = &failure_hint {
                                                h.action.clone()
                                            } else {
                                                raw.clone()
                                            }
                                        }
                                        ConnectionPhase::Disconnected => {
                                            if !cores_ready {
                                                "Скачай ядра справа — затем подключайся".into()
                                            } else if !has_servers {
                                                "Добавь ссылку подписки из Telegram-бота".into()
                                            } else if let Some(name) = active_title {
                                                format!("Нажми круг → «{name}»")
                                            } else {
                                                "Выбери сервер для подключения".into()
                                            }
                                        }
                                    };

                                    let hint_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(hint_text)
                                                .size(12.0)
                                                .color(p.text_secondary),
                                        )
                                        .wrap(),
                                    );
                                    if let ConnectionPhase::Failed(raw) = &app.phase {
                                        hint_resp.on_hover_text(format!("Детали ошибки:\n{raw}"));
                                    } else if let VerifyState::Failed(err) = &app.verify_state {
                                        hint_resp.on_hover_text(format!("Причина:\n{err}"));
                                    }

                                    // В момент подключения показываем понятный чеклист из 4 шагов + «Отменить»
                                    if is_connecting {
                                        ui.add_space(10.0);
                                        render_connect_steps(app, ui, p);
                                        ui.add_space(8.0);
                                        if secondary_button(ui, p, "Отменить").clicked() {
                                            app.stop_connect();
                                        }
                                        return;
                                    }
                                    if is_stopping {
                                        ui.add_space(20.0);
                                        ui.label(
                                            RichText::new("Подожди секунду — настройки сети вернутся автоматически")
                                                .size(11.5)
                                                .color(p.text_muted),
                                        );
                                        return;
                                    }

                                    // Быстрые кнопки действия при ошибке подключения или отсутствии ответа сервера
                                    if matches!(app.phase, ConnectionPhase::Failed(_)) {
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if primary_button(ui, p, "Повторить").clicked() {
                                                app.start_connect();
                                            }
                                            if secondary_button(ui, p, "Другой сервер").clicked() {
                                                app.page = Page::Servers;
                                            }
                                            if secondary_button(ui, p, "Логи").clicked() {
                                                app.page = Page::Logs;
                                            }
                                        });
                                        ui.add_space(10.0);
                                    } else if is_verify_failed {
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if primary_button(ui, p, "Найти лучший").clicked() {
                                                app.start_smart_best_search();
                                            }
                                            if secondary_button(ui, p, "Проверить ещё").clicked() {
                                                app.retry_verify_connection();
                                            }
                                            if secondary_button(ui, p, "Логи").clicked() {
                                                app.page = Page::Logs;
                                            }
                                        });
                                        ui.add_space(10.0);
                                    } else {
                                        ui.add_space(22.0);
                                    }

                                    // Режим работы
                                    let mode_items = [
                                        ("TUN", false),
                                        ("tun2proxy", !has_t2p),
                                        ("Прокси", false),
                                    ];
                                    let mode_sel = match app.data.settings.tunnel_mode {
                                        TunnelMode::TunNative => 0,
                                        TunnelMode::Tun2Proxy => 1,
                                        TunnelMode::SystemProxy => 2,
                                    };
                                    if let Some(idx) = segmented_control(
                                        ui,
                                        "dash_mode",
                                        p,
                                        &mode_items,
                                        mode_sel,
                                        320.0,
                                        32.0,
                                    ) {
                                        let next = match idx {
                                            0 => TunnelMode::TunNative,
                                            1 => TunnelMode::Tun2Proxy,
                                            _ => TunnelMode::SystemProxy,
                                        };
                                        app.logger.info(
                                            LogCategory::Ui,
                                            "Смена режима",
                                            format!("Выбран режим: {}", next.label()),
                                            None,
                                        );
                                        app.data.settings.tunnel_mode = next;
                                        app.save();
                                        if app.phase.is_connected() {
                                            app.toast("Режим применится при следующем подключении");
                                        }
                                    }

                                    ui.add_space(5.0);
                                    let mode_desc = match app.data.settings.tunnel_mode {
                                        TunnelMode::TunNative => {
                                            "Весь трафик системы напрямую через ядро"
                                        }
                                        TunnelMode::Tun2Proxy => {
                                            "Виртуальный адаптер поверх локального SOCKS5"
                                        }
                                        TunnelMode::SystemProxy => {
                                            "Только браузеры и программы с прокси системы"
                                        }
                                    };
                                    ui.label(
                                        RichText::new(mode_desc).size(11.5).color(p.text_muted),
                                    );

                                    ui.add_space(10.0);

                                    // Выбор ядра
                                    let core_items = [("Xray", !has_xray), ("sing-box", !has_sb)];
                                    let core_sel = match app.data.settings.core {
                                        CoreKind::Xray => 0,
                                        CoreKind::SingBox => 1,
                                    };
                                    if let Some(idx) = segmented_control(
                                        ui,
                                        "dash_core",
                                        p,
                                        &core_items,
                                        core_sel,
                                        196.0,
                                        30.0,
                                    ) {
                                        let next = match idx {
                                            0 => CoreKind::Xray,
                                            _ => CoreKind::SingBox,
                                        };
                                        app.logger.info(
                                            LogCategory::Ui,
                                            "Смена ядра",
                                            format!("Основное ядро: {}", next.label()),
                                            None,
                                        );
                                        app.data.settings.core = next;
                                        app.save();
                                        let srv_eff = app
                                            .active_server()
                                            .map(|s| s.effective_core(next))
                                            .unwrap_or(next);
                                        if srv_eff != next {
                                            app.toast(&format!(
                                                "Этот JSON-сервер работает только через {}",
                                                srv_eff.label()
                                            ));
                                        } else if app.phase.is_connected() {
                                            app.toast("Ядро применится при следующем подключении");
                                        }
                                    }
                                    ui.add_space(4.0);
                                    if effective_core != app.data.settings.core {
                                        ui.label(
                                            RichText::new(format!(
                                                "Этот JSON-сервер в формате {} — запустится через {}",
                                                effective_core.label(),
                                                effective_core.label()
                                            ))
                                            .size(11.0)
                                            .color(p.warning),
                                        );
                                    } else {
                                        let core_desc = match app.data.settings.core {
                                            CoreKind::Xray => {
                                                "Лучше для JSON-подписок из Telegram-ботов"
                                            }
                                            CoreKind::SingBox => {
                                                "Поддерживает исключение программ в TUN-режиме"
                                            }
                                        };
                                        ui.label(
                                            RichText::new(core_desc).size(11.0).color(p.text_muted),
                                        );
                                    }
                                });
                            });
                    },
                );

                // ПРАВАЯ КОЛОНКА — Быстрый старт (или Текущий сервер)
                ui.allocate_ui_with_layout(
                    vec2(right_w, main_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::Frame::new()
                            .fill(p.glass_fill)
                            .stroke(Stroke::new(1.0_f32, p.hairline))
                            .corner_radius(CornerRadius::same(RADIUS_CARD))
                            .inner_margin(Margin::same(20))
                            .show(ui, |ui| {
                                ui.set_min_size(vec2(right_w - 40.0, main_h - 40.0));
                                ui.set_max_width(right_w - 40.0);

                                if !cores_ready || !has_servers || !has_active {
                                    render_onboarding_card(
                                        app,
                                        ui,
                                        p,
                                        cores_ready,
                                        has_servers,
                                        has_active,
                                        downloading_any,
                                    );
                                } else {
                                    render_active_server_card(app, ui, p);
                                }
                            });
                    },
                );
            });

            ui.add_space(12.0);

            // 4. Нижняя полоса — 3 ровные компактные карточки (76px)
            let card_h = 76.0_f32;
            let col_w = (avail_w - gap * 2.0) / 3.0;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;

                // Подписки
                let (r1, resp1) = ui.allocate_exact_size(vec2(col_w, card_h), Sense::click());
                draw_stat_glass_card(ui.painter(), r1, p, resp1.hovered());
                ui.painter().text(
                    Pos2::new(r1.left() + 14.0, r1.top() + 19.0),
                    Align2::LEFT_CENTER,
                    "Подписки",
                    FontId::proportional(11.5),
                    p.text_muted,
                );
                let sub_count = app.data.subscriptions.len();
                let srv_count = app.data.servers.len();
                if sub_count == 0 {
                    ui.painter().text(
                        Pos2::new(r1.left() + 14.0, r1.top() + 41.0),
                        Align2::LEFT_CENTER,
                        "0 подписок",
                        FontId::proportional(14.5),
                        p.text_primary,
                    );
                    ui.painter().text(
                        Pos2::new(r1.left() + 14.0, r1.top() + 60.0),
                        Align2::LEFT_CENTER,
                        "Добавить →",
                        FontId::proportional(11.5),
                        p.accent,
                    );
                } else {
                    ui.painter().text(
                        Pos2::new(r1.left() + 14.0, r1.top() + 41.0),
                        Align2::LEFT_CENTER,
                        format!("{sub_count} {}", plural_sub(sub_count)),
                        FontId::proportional(14.5),
                        p.text_primary,
                    );
                    ui.painter().text(
                        Pos2::new(r1.left() + 14.0, r1.top() + 60.0),
                        Align2::LEFT_CENTER,
                        format!("{srv_count} {} →", plural_srv(srv_count)),
                        FontId::monospace(11.0),
                        p.text_secondary,
                    );
                }
                if resp1.clicked() {
                    if sub_count == 0 {
                        app.show_add_sub = true;
                    }
                    app.page = Page::Subscriptions;
                }

                // Маршрутизация
                let (r2, resp2) = ui.allocate_exact_size(vec2(col_w, card_h), Sense::click());
                draw_stat_glass_card(ui.painter(), r2, p, resp2.hovered());
                ui.painter().text(
                    Pos2::new(r2.left() + 14.0, r2.top() + 19.0),
                    Align2::LEFT_CENTER,
                    "Маршрутизация",
                    FontId::proportional(11.5),
                    p.text_muted,
                );
                ui.painter().text(
                    Pos2::new(r2.left() + 14.0, r2.top() + 41.0),
                    Align2::LEFT_CENTER,
                    app.data.settings.routing_preset.label(),
                    FontId::proportional(14.0),
                    p.text_primary,
                );
                ui.painter().text(
                    Pos2::new(r2.left() + 14.0, r2.top() + 60.0),
                    Align2::LEFT_CENTER,
                    format!(
                        "Правил: {} · Искл.: {}",
                        app.data.settings.custom_rules.len(),
                        app.data.settings.excluded_processes.len()
                    ),
                    FontId::monospace(11.0),
                    p.text_secondary,
                );
                let prof_info = app
                    .data
                    .settings
                    .active_app_profile()
                    .map(|pr| format!("Профиль исключений: {} ({})", pr.name, pr.processes.len()))
                    .unwrap_or_default();
                if resp2.on_hover_text(prof_info).clicked() {
                    app.page = Page::Routing;
                }

                // Локальные порты
                let (r3, resp3) = ui.allocate_exact_size(vec2(col_w, card_h), Sense::click());
                draw_stat_glass_card(ui.painter(), r3, p, resp3.hovered());
                ui.painter().text(
                    Pos2::new(r3.left() + 14.0, r3.top() + 19.0),
                    Align2::LEFT_CENTER,
                    "Локальные порты",
                    FontId::proportional(11.5),
                    p.text_muted,
                );
                ui.painter().text(
                    Pos2::new(r3.left() + 14.0, r3.top() + 41.0),
                    Align2::LEFT_CENTER,
                    format!("SOCKS {}", app.data.settings.socks_port),
                    FontId::monospace(14.5),
                    p.text_primary,
                );
                ui.painter().text(
                    Pos2::new(r3.left() + 14.0, r3.top() + 60.0),
                    Align2::LEFT_CENTER,
                    format!(
                        "HTTP {} · MTU {}",
                        app.data.settings.http_port, app.data.settings.mtu
                    ),
                    FontId::monospace(11.0),
                    p.text_secondary,
                );
                if resp3.clicked() {
                    app.page = Page::Settings;
                }
            });
        });
}

fn render_onboarding_card(
    app: &mut FloweryApp,
    ui: &mut egui::Ui,
    p: &Palette,
    cores_ready: bool,
    has_servers: bool,
    has_active: bool,
    downloading_any: bool,
) {
    let done_count = (cores_ready as u8) + (has_servers as u8) + (has_active as u8);

    ui.horizontal(|ui| {
        ui.label(RichText::new("Быстрый старт").size(15.5).color(p.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{done_count} / 3"))
                    .monospace()
                    .size(12.0)
                    .color(p.text_muted),
            );
        });
    });

    ui.add_space(4.0);
    ui.label(
        RichText::new("Выполни три шага, чтобы подключиться")
            .size(12.0)
            .color(p.text_secondary),
    );
    ui.add_space(16.0);

    // Прогресс загрузки ядер (если идёт)
    let download_frac: Option<f32> = if downloading_any {
        let mut total_bytes = 0u64;
        let mut dl_bytes = 0u64;
        for pr in app.update_progress.values() {
            if let Some(t) = pr.total {
                total_bytes += t;
                dl_bytes += pr.downloaded.min(t);
            }
        }
        if total_bytes > 0 {
            Some((dl_bytes as f32 / total_bytes as f32).clamp(0.0, 1.0))
        } else {
            Some(0.0)
        }
    } else {
        None
    };

    // Шаг 1
    let mut act1 = false;
    draw_step_row(
        ui,
        p,
        1,
        "Скачать ядра",
        if downloading_any {
            "Загрузка с GitHub…"
        } else if cores_ready {
            "Ядра установлены"
        } else {
            "Xray, sing-box, tun2proxy"
        },
        cores_ready,
        true,
        if downloading_any {
            Some("Прогресс")
        } else if !cores_ready {
            Some("Скачать всё")
        } else {
            None
        },
        download_frac,
        || act1 = true,
    );
    if act1 {
        if downloading_any {
            app.page = Page::Settings;
        } else {
            app.download_all_components();
            app.toast("Начата загрузка ядер с GitHub");
        }
    }

    ui.add_space(10.0);

    // Шаг 2
    let mut act2 = false;
    draw_step_row(
        ui,
        p,
        2,
        "Подписка бота",
        if has_servers {
            "Серверы загружены"
        } else {
            "Ссылка https:// из Telegram"
        },
        has_servers,
        true,
        if !has_servers { Some("Добавить") } else { None },
        None,
        || act2 = true,
    );
    if act2 {
        app.show_add_sub = true;
        app.page = Page::Subscriptions;
    }

    ui.add_space(10.0);

    // Шаг 3
    let mut act3 = false;
    draw_step_row(
        ui,
        p,
        3,
        "Выбрать сервер",
        if has_active {
            "Сервер выбран"
        } else if has_servers {
            "Открой список серверов"
        } else {
            "Появится после шага 2"
        },
        has_active,
        has_servers,
        if !has_active { Some("Выбрать") } else { None },
        None,
        || act3 = true,
    );
    if act3 {
        app.page = Page::Servers;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_step_row(
    ui: &mut egui::Ui,
    p: &Palette,
    num: u8,
    title: &str,
    subtitle: &str,
    done: bool,
    enabled: bool,
    button_label: Option<&str>,
    progress: Option<f32>,
    mut on_click: impl FnMut(),
) {
    let row_h = 78.0_f32;
    let fill = if done { p.trough_bg } else { p.raised_bg };
    let border = if done { p.hairline } else { p.hairline_strong };

    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL + 1), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL + 1),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    let mut inner = ui.new_child(
        egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 12.0))),
    );
    inner.horizontal_centered(|ui| {
        // Круглый номер / галочка
        let (badge_rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        let badge_bg = if done {
            p.positive
        } else if enabled {
            p.accent_soft
        } else {
            p.trough_bg
        };
        let badge_fg = if done {
            p.accent_text
        } else if enabled {
            p.accent
        } else {
            p.text_muted
        };
        ui.painter()
            .circle_filled(badge_rect.center(), 12.0, badge_bg);
        ui.painter().text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            if done { "✓".to_string() } else { num.to_string() },
            FontId::proportional(12.0),
            badge_fg,
        );

        ui.add_space(6.0);

        // Текстовая колонка слева (с резервом ширины под кнопку справа — никогда не наедет!)
        let btn_reserve = if button_label.is_some() { 108.0 } else { 0.0 };
        let text_w = (ui.available_width() - btn_reserve).max(80.0);
        ui.allocate_ui_with_layout(
            vec2(text_w, 54.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.add_space(if progress.is_some() { 2.0 } else { 8.0 });
                ui.add(
                    egui::Label::new(
                        RichText::new(title).size(13.5).color(if done {
                            p.text_secondary
                        } else if enabled {
                            p.text_primary
                        } else {
                            p.text_muted
                        }),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(RichText::new(subtitle).size(11.5).color(p.text_muted))
                        .truncate(),
                );
                if let Some(frac) = progress {
                    ui.add_space(5.0);
                    let (bar, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), p.trough_bg);
                    let fill_rect =
                        egui::Rect::from_min_size(bar.min, vec2(bar.width() * frac, 4.0));
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(2), p.accent);
                }
            },
        );

        if let Some(label) = button_label {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn = egui::Button::new(RichText::new(label).size(12.0).color(if enabled {
                    p.accent_text
                } else {
                    p.text_muted
                }))
                .fill(if enabled { p.accent } else { p.trough_bg })
                .stroke(if enabled {
                    Stroke::NONE
                } else {
                    Stroke::new(1.0_f32, p.hairline)
                })
                .corner_radius(CornerRadius::same(RADIUS_CONTROL - 1))
                .min_size(vec2(88.0, 30.0));
                if ui.add_enabled(enabled, btn).clicked() {
                    on_click();
                }
            });
        }
    });
}

fn render_active_server_card(app: &mut FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    let Some(srv) = app.active_server().cloned() else {
        return;
    };

    // Заголовок сервера с флагом и пингом справа
    ui.horizontal(|ui| {
        ui.label(RichText::new("Текущий сервер").size(12.0).color(p.text_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (ping_str, ping_color) = if let Some(u) = srv.last_url_ping_ms {
                let col = if u < 300 {
                    p.positive
                } else if u < 800 {
                    p.warning
                } else {
                    p.negative
                };
                (format!("{u} мс"), col)
            } else if srv.last_ping_error.is_some() {
                ("ошибка".into(), p.negative)
            } else if let Some(t) = srv.last_tcp_ping_ms {
                (format!("~{t} мс"), p.text_secondary)
            } else {
                ("—".into(), p.text_muted)
            };
            let ping_tip = match (srv.last_url_ping_ms, srv.last_tcp_ping_ms, &srv.last_ping_error) {
                (Some(u), Some(t), _) => format!(
                    "HTTP 204 (реальный через весь маршрут): {u} мс\nTCP до входа: {t} мс"
                ),
                (Some(u), None, _) => format!("HTTP 204 (реальный через весь маршрут): {u} мс"),
                (None, Some(t), Some(err)) => {
                    format!("TCP до входа: {t} мс\nHTTP 204 не прошёл: {err}")
                }
                (None, None, Some(err)) => format!("Ошибка пинга: {err}"),
                (None, Some(t), None) => format!("TCP до входа: {t} мс (ещё не проверено HTTP 204)"),
                (None, None, None) => "Последний измеренный отклик сервера".into(),
            };
            ui.label(RichText::new(ping_str).monospace().size(13.0).color(ping_color))
                .on_hover_text(ping_tip);
        });
    });

    ui.add_space(4.0);
    let (flag_code, clean_name) = split_flag_and_name(srv.display_title());
    ui.horizontal(|ui| {
        if let Some(code) = flag_code {
            let (fr, _) = ui.allocate_exact_size(vec2(22.0, 14.0), Sense::hover());
            draw_flag(ui.painter(), fr, code, p.hairline_strong);
        }
        ui.add(
            egui::Label::new(RichText::new(clean_name).size(16.0).color(p.text_primary)).truncate(),
        );
    });
    ui.label(
        RichText::new(format!("{} · {}:{}", srv.subtitle(), srv.address, srv.port))
            .monospace()
            .size(11.0)
            .color(p.text_muted),
    );

    ui.add_space(10.0);

    // Блок проверки реального IP и страны (до / после VPN)
    let mut check_ip = false;
    egui::Frame::new()
        .fill(p.trough_bg)
        .stroke(Stroke::new(1.0_f32, p.hairline))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Твой IP").size(11.5).color(p.text_muted));
                if app.phase.is_connected() {
                    if let (Some(d), Some(v)) = (&app.direct_ip, &app.vpn_ip) {
                        let hidden = d.ip != v.ip;
                        let badge_txt = if hidden { "IP скрыт" } else { "Не изменился!" };
                        let badge_col = if hidden { p.positive } else { p.negative };
                        let tip = if hidden {
                            format!("Без VPN: {} → Через VPN: {}", d.ip, v.ip)
                        } else {
                            format!("IP совпал ({}) — проверь режим или правила маршрутизации", v.ip)
                        };
                        ui.label(RichText::new(badge_txt).size(11.0).color(badge_col))
                            .on_hover_text(tip);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lbl = if app.ip_checking {
                        "…"
                    } else if app.ip_error.is_some() {
                        "Повторить"
                    } else {
                        "Проверить"
                    };
                    if ui.add_enabled(!app.ip_checking, egui::Button::new(RichText::new(lbl).size(11.0)).frame(false)).clicked() {
                        check_ip = true;
                    }
                });
            });
            ui.add_space(3.0);
            if app.phase.is_connected() {
                if let Some(v) = &app.vpn_ip {
                    let line_resp = ui.horizontal(|ui| {
                        if let Some(code) = v.country_code {
                            let (fr, _) = ui.allocate_exact_size(vec2(16.0, 11.0), Sense::hover());
                            draw_flag(ui.painter(), fr, code, p.hairline_strong);
                        }
                        ui.label(RichText::new(&v.ip).monospace().size(12.5).color(p.text_primary));
                        if !v.country.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&v.country).size(11.5).color(p.text_secondary)).truncate());
                        }
                    }).response;
                    if let Some(d) = &app.direct_ip {
                        if d.ip == v.ip {
                            line_resp.on_hover_text("Трафик идёт напрямую мимо VPN — проверь режим или правила");
                        } else {
                            line_resp.on_hover_text(format!("До VPN был IP: {}", d.ip));
                        }
                    }
                } else if let Some(err) = &app.ip_error {
                    ui.add(
                        egui::Label::new(RichText::new(format!("Не удалось проверить IP: {err}")).size(11.0).color(p.negative))
                            .truncate(),
                    )
                    .on_hover_text(err);
                } else {
                    ui.label(
                        RichText::new(if app.ip_checking {
                            "Определяем внешний IP через VPN…"
                        } else {
                            "Нажми «Проверить», чтобы увидеть IP через VPN"
                        })
                        .size(11.5)
                        .color(p.text_secondary),
                    );
                }
            } else if let Some(d) = &app.direct_ip {
                ui.horizontal(|ui| {
                    if let Some(code) = d.country_code {
                        let (fr, _) = ui.allocate_exact_size(vec2(16.0, 11.0), Sense::hover());
                        draw_flag(ui.painter(), fr, code, p.hairline_strong);
                    }
                    ui.label(RichText::new(&d.ip).monospace().size(12.5).color(p.text_primary));
                    ui.label(RichText::new("без VPN").size(11.0).color(p.text_muted));
                });
            } else if let Some(err) = &app.ip_error {
                ui.add(
                    egui::Label::new(RichText::new("IP без VPN не определён").size(11.5).color(p.warning))
                        .truncate(),
                )
                .on_hover_text(err);
            } else {
                ui.label(
                    RichText::new(if app.ip_checking {
                        "Определение IP…"
                    } else {
                        "Нажми «Проверить», чтобы узнать свой IP"
                    })
                    .size(11.5)
                    .color(p.text_muted),
                );
            }
        });
    if check_ip {
        if app.phase.is_connected() {
            app.check_vpn_ip();
        } else {
            app.check_direct_ip();
        }
    }

    ui.add_space(10.0);

    // Живой график скорости и счётчик трафика за сессию (TUN)
    egui::Frame::new()
        .fill(p.trough_bg)
        .stroke(Stroke::new(1.0_f32, p.hairline))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("↓ {}", format_speed(app.rx_bps)))
                        .monospace()
                        .size(12.0)
                        .color(p.accent),
                );
                ui.label(RichText::new("·").color(p.text_muted));
                ui.label(
                    RichText::new(format!("↑ {}", format_speed(app.tx_bps)))
                        .monospace()
                        .size(12.0)
                        .color(p.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let total = app.session_rx.saturating_add(app.session_tx);
                    ui.label(
                        RichText::new(format!("Сессия: {}", crate::core::subscription::format_bytes(total)))
                            .monospace()
                            .size(11.0)
                            .color(p.text_muted),
                    );
                });
            });
            ui.add_space(6.0);
            let (g_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
            // Спокойная сетка
            ui.painter().line_segment(
                [Pos2::new(g_rect.left(), g_rect.center().y), Pos2::new(g_rect.right(), g_rect.center().y)],
                Stroke::new(1.0_f32, p.hairline),
            );
            if app.speed_history.len() >= 2 {
                let max_v = app
                    .speed_history
                    .iter()
                    .flat_map(|(rx, tx)| [*rx, *tx])
                    .fold(64.0 * 1024.0_f32, f32::max);
                let n = app.speed_history.len().max(2);
                let mut rx_pts = Vec::with_capacity(n);
                let mut tx_pts = Vec::with_capacity(n);
                for (i, (rx, tx)) in app.speed_history.iter().enumerate() {
                    let x = g_rect.left() + (i as f32 / (n - 1) as f32) * g_rect.width();
                    let y_rx = g_rect.bottom() - ((*rx / max_v).clamp(0.0, 1.0) * (g_rect.height() - 4.0) + 2.0);
                    let y_tx = g_rect.bottom() - ((*tx / max_v).clamp(0.0, 1.0) * (g_rect.height() - 4.0) + 2.0);
                    rx_pts.push(Pos2::new(x, y_rx));
                    tx_pts.push(Pos2::new(x, y_tx));
                }
                for pair in tx_pts.windows(2) {
                    ui.painter().line_segment([pair[0], pair[1]], Stroke::new(1.1_f32, p.text_muted));
                }
                for pair in rx_pts.windows(2) {
                    ui.painter().line_segment([pair[0], pair[1]], Stroke::new(1.6_f32, p.accent));
                }
            } else {
                let msg = if !app.phase.is_connected() {
                    "Подключись, чтобы увидеть скорость в реальном времени"
                } else if !app.data.settings.tunnel_mode.is_tun() {
                    "График доступен в TUN-режиме"
                } else {
                    "Собираем данные трафика…"
                };
                ui.painter().text(
                    g_rect.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(11.0),
                    p.text_muted,
                );
            }
        });

    ui.add_space(12.0);
    let mut do_find_best = false;
    let mut do_cancel = false;
    let mut open_servers = false;
    ui.horizontal(|ui| {
        if app.ping_running {
            let progress_label = format!("{} {}/{}", app.ping_stage, app.ping_done, app.ping_total);
            ui.label(RichText::new(progress_label).monospace().size(12.0).color(p.accent));
            if secondary_button(ui, p, "Остановить").clicked() {
                do_cancel = true;
            }
        } else {
            let btn = egui::Button::new(
                RichText::new("Найти лучший")
                    .size(12.5)
                    .color(p.accent_text),
            )
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(vec2(0.0, 32.0));
            if ui
                .add(btn)
                .on_hover_text("TCP-отсев → реальный HTTP 204 для топ-24 → автовыбор лучшего")
                .clicked()
            {
                do_find_best = true;
            }
            if secondary_button(ui, p, "Сменить сервер").clicked() {
                open_servers = true;
            }
        }
    });
    if do_find_best {
        app.start_smart_best_search();
    }
    if do_cancel {
        app.cancel_ping();
    }
    if open_servers {
        app.page = Page::Servers;
    }
    let _ = primary_button;
}

fn render_connect_steps(app: &FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    let active_idx: usize = match app.phase {
        ConnectionPhase::CheckingBinaries | ConnectionPhase::GeneratingConfig => 0,
        ConnectionPhase::StartingCore => 1,
        ConnectionPhase::StartingTun | ConnectionPhase::ApplyingProxy => 2,
        ConnectionPhase::VerifyingConnection => 3,
        _ => 0,
    };
    let core_label = app
        .active_server()
        .map(|s| s.effective_core(app.data.settings.core).label())
        .unwrap_or_else(|| app.data.settings.core.label());
    let step3_label = match app.data.settings.tunnel_mode {
        TunnelMode::TunNative | TunnelMode::Tun2Proxy => {
            format!("Адаптер {}", app.data.settings.tun_interface_name)
        }
        TunnelMode::SystemProxy => "Системный прокси Windows".to_string(),
    };
    let steps = [
        "Подготовка конфига".to_string(),
        format!("Запуск {core_label}"),
        step3_label,
        "Проверка интернета".to_string(),
    ];

    egui::Frame::new()
        .fill(p.trough_bg)
        .stroke(Stroke::new(1.0_f32, p.hairline))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(292.0);
            for (i, label) in steps.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    if i < active_idx {
                        ui.painter().circle_filled(dot_r.center(), 6.0, p.positive);
                        ui.painter().text(
                            dot_r.center(),
                            Align2::CENTER_CENTER,
                            "✓",
                            FontId::proportional(9.5),
                            p.accent_text,
                        );
                    } else if i == active_idx {
                        ui.painter().circle_filled(dot_r.center(), 4.5, p.accent);
                    } else {
                        ui.painter().circle_stroke(
                            dot_r.center(),
                            4.5,
                            Stroke::new(1.0_f32, p.hairline_strong),
                        );
                    }
                    let color = if i < active_idx {
                        p.text_secondary
                    } else if i == active_idx {
                        p.text_primary
                    } else {
                        p.text_muted
                    };
                    let state_tag = if i < active_idx {
                        "готово"
                    } else if i == active_idx {
                        "сейчас"
                    } else {
                        ""
                    };
                    ui.label(RichText::new(label).size(11.5).color(color));
                    if !state_tag.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(state_tag)
                                    .size(10.5)
                                    .color(if i == active_idx { p.accent } else { p.text_muted }),
                            );
                        });
                    }
                });
                if i + 1 < steps.len() {
                    ui.add_space(2.0);
                }
            }
        });
}

fn draw_spinner_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    sweep: f32,
    color: egui::Color32,
    stroke_w: f32,
) {
    let segs = 28usize;
    let pts: Vec<Pos2> = (0..=segs)
        .map(|i| {
            let a = start_angle + (i as f32 / segs as f32) * sweep;
            Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(stroke_w, color)));
}

fn format_speed(bps: f32) -> String {
    if bps >= 1024.0 * 1024.0 {
        format!("{:.1} МБ/с", bps / (1024.0 * 1024.0))
    } else if bps >= 1024.0 {
        format!("{:.0} КБ/с", bps / 1024.0)
    } else {
        format!("{:.0} Б/с", bps.max(0.0))
    }
}

fn draw_stat_glass_card(painter: &egui::Painter, rect: egui::Rect, p: &Palette, hovered: bool) {
    let fill = if hovered {
        p.glass_fill_strong
    } else {
        p.glass_fill
    };
    let border = if hovered {
        p.hairline_strong
    } else {
        p.hairline
    };
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CARD), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CARD),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
}

fn plural_sub(n: usize) -> &'static str {
    match (n % 10, n % 100) {
        (1, x) if x != 11 => "подписка",
        (2..=4, x) if !(12..=14).contains(&x) => "подписки",
        _ => "подписок",
    }
}

fn plural_srv(n: usize) -> &'static str {
    match (n % 10, n % 100) {
        (1, x) if x != 11 => "сервер",
        (2..=4, x) if !(12..=14).contains(&x) => "сервера",
        _ => "серверов",
    }
}
