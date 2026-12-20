use egui::{vec2, CornerRadius, Pos2, RichText, ScrollArea, Sense, Stroke, StrokeKind};

use crate::app::{FloweryApp, ServerFilter};
use crate::core::logger::LogCategory;
use crate::core::models::CoreKind;
use crate::flags::{draw_flag, split_flag_and_name};
use crate::icons::{draw_icon, Icon};
use crate::theme::{glass_card, primary_button, secondary_button, Palette, RADIUS_BADGE, RADIUS_CONTROL};

pub fn render_servers(app: &mut FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Серверы").size(24.0).color(p.text_primary));
        ui.label(
            RichText::new(if app.ping_running {
                format!(
                    "{} · {} {}/{}",
                    app.data.servers.len(),
                    app.ping_stage,
                    app.ping_done,
                    app.ping_total
                )
            } else {
                format!("{}", app.data.servers.len())
            })
            .monospace()
            .size(14.0)
            .color(if app.ping_running { p.accent } else { p.text_muted }),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.ping_running {
                if secondary_button(ui, p, "Остановить").clicked() {
                    app.cancel_ping();
                }
            } else if primary_button(ui, p, "Найти лучший")
                .on_hover_text("1) Быстрый TCP-отсев всех серверов → 2) Реальный HTTP 204 для топ-24 → 3) Автовыбор лучшего")
                .clicked()
            {
                app.start_smart_best_search();
            }
            if secondary_button(ui, p, "Сортировать").clicked() {
                app.sort_servers_by_ping();
            }
            if secondary_button(ui, p, "Добавить URI").clicked() {
                app.show_add_uri = !app.show_add_uri;
            }
        });
    });

    ui.add_space(10.0);

    // Ручной импорт ссылки (vless://, vmess://, trojan://, ss://, hy2://)
    if app.show_add_uri {
        glass_card(ui, p, 16, |ui| {
            ui.label(RichText::new("Вставь ссылку сервера (или несколько построчно)").size(13.0).color(p.text_secondary));
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::multiline(&mut app.add_uri_input)
                    .hint_text("vless://... или hysteria2://...")
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .font(egui::TextStyle::Monospace),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary_button(ui, p, "Импортировать").clicked() {
                    let text = std::mem::take(&mut app.add_uri_input);
                    app.import_manual_uris(&text);
                    app.show_add_uri = false;
                }
                if secondary_button(ui, p, "Отмена").clicked() {
                    app.show_add_uri = false;
                }
            });
        });
        ui.add_space(10.0);
    }

    // Панель переименования выбранного сервера
    if let Some(rid) = app.renaming_server_id {
        glass_card(ui, p, 12, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Новое имя:").size(12.5).color(p.text_secondary));
                let edit_resp = ui.add(
                    egui::TextEdit::singleline(&mut app.rename_input)
                        .hint_text("Например: Мой быстрый Пражский")
                        .desired_width(260.0),
                );
                let enter_pressed =
                    edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if primary_button(ui, p, "Сохранить").clicked() || enter_pressed {
                    let val = app.rename_input.trim().to_string();
                    if let Some(s) = app.data.servers.iter_mut().find(|x| x.id == rid) {
                        s.custom_name = (!val.is_empty()).then_some(val);
                    }
                    app.renaming_server_id = None;
                    app.save();
                }
                if secondary_button(ui, p, "Сбросить").clicked() {
                    if let Some(s) = app.data.servers.iter_mut().find(|x| x.id == rid) {
                        s.custom_name = None;
                    }
                    app.renaming_server_id = None;
                    app.save();
                }
                if secondary_button(ui, p, "Отмена").clicked() || esc_pressed {
                    app.renaming_server_id = None;
                }
            });
        });
        ui.add_space(8.0);
    }

    // Поиск + быстрые фильтры (Все / Избранное / Рабочие / VLESS / Hysteria) + скрытие ошибок
    let total_count = app.data.servers.len();
    let fav_count = app.data.servers.iter().filter(|s| s.favorite).count();
    let working_count = app
        .data
        .servers
        .iter()
        .filter(|s| {
            s.last_url_ping_ms.is_some()
                || (s.last_tcp_ping_ms.is_some() && s.last_ping_error.is_none())
        })
        .count();
    let dead_count = app
        .data
        .servers
        .iter()
        .filter(|s| s.last_ping_error.is_some())
        .count();
    glass_card(ui, p, 10, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let (ir, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
            draw_icon(ui.painter(), ir, Icon::Search, p.text_muted);
            ui.add(
                egui::TextEdit::singleline(&mut app.server_search)
                    .hint_text("Поиск по имени, стране или адресу")
                    .frame(false)
                    .desired_width(190.0),
            );
            ui.separator();
            let chips = [
                (ServerFilter::All, format!("Все ({total_count})")),
                (ServerFilter::Favorites, if fav_count > 0 { format!("Избранное ({fav_count})") } else { "Избранное".into() }),
                (ServerFilter::Working, if working_count > 0 { format!("Рабочие ({working_count})") } else { "Рабочие".into() }),
                (ServerFilter::Vless, "VLESS".into()),
                (ServerFilter::Hysteria, "Hysteria".into()),
            ];
            for (flt, label) in chips {
                let sel = app.server_filter == flt;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.0)
                        .color(if sel { p.accent_text } else { p.text_secondary }),
                )
                .fill(if sel { p.accent } else { p.raised_bg })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(RADIUS_BADGE));
                if ui.add(btn).clicked() {
                    app.server_filter = flt;
                }
            }
            if dead_count > 0 {
                ui.separator();
                ui.checkbox(
                    &mut app.hide_dead_servers,
                    RichText::new(format!("Скрыть ошибки ({dead_count})"))
                        .size(12.0)
                        .color(p.text_secondary),
                )
                .on_hover_text("Временно спрятать серверы, которые не ответили при проверке пинга");
            }
        });
    });

    ui.add_space(4.0);
    ui.label(
        RichText::new("Двойной клик — подключить · Правый клик — избранное, переименование, копировать адрес")
            .size(11.0)
            .color(p.text_muted),
    );
    ui.add_space(6.0);

    let query = app.server_search.trim().to_lowercase();
    let filter = app.server_filter;
    let hide_dead = app.hide_dead_servers;
    let active_id = app.data.settings.active_server_id;
    let global_core = app.data.settings.core;

    let visible_indices: Vec<usize> = app
        .data
        .servers
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            if hide_dead && s.last_ping_error.is_some() {
                return false;
            }
            let match_filter = match filter {
                ServerFilter::All => true,
                ServerFilter::Favorites => s.favorite,
                ServerFilter::Working => {
                    s.last_url_ping_ms.is_some()
                        || (s.last_tcp_ping_ms.is_some() && s.last_ping_error.is_none())
                }
                ServerFilter::Vless => {
                    let sub = s.subtitle().to_lowercase();
                    s.protocol == crate::core::models::Protocol::Vless || sub.contains("vless")
                }
                ServerFilter::Hysteria => {
                    let sub = s.subtitle().to_lowercase();
                    let name = s.name.to_lowercase();
                    s.protocol == crate::core::models::Protocol::Hysteria2
                        || sub.contains("hysteria")
                        || name.contains("hysteria")
                }
            };
            if !match_filter {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            s.display_title().to_lowercase().contains(&query)
                || s.name.to_lowercase().contains(&query)
                || s.address.to_lowercase().contains(&query)
                || s.subtitle().to_lowercase().contains(&query)
        })
        .map(|(i, _)| i)
        .collect();

    if visible_indices.is_empty() {
        glass_card(ui, p, 24, |ui| {
            ui.vertical_centered(|ui| {
                let empty_msg = match filter {
                    ServerFilter::Favorites => "Нет избранных серверов — нажми на звёздочку рядом с нужным сервером",
                    ServerFilter::Working => "Нет проверенных рабочих серверов — нажми «Найти лучший»",
                    _ => "Подходящих серверов не найдено",
                };
                ui.label(RichText::new(empty_msg).size(13.5).color(p.text_secondary));
            });
        });
        return;
    }

    let mut select_id = None;
    let mut connect_id = None;
    let mut ping_one_id = None;
    let mut delete_id = None;
    let mut fav_idx = None;
    let mut start_rename = None;
    let mut copy_addr = None;
    let mut cycle_core_idx = None;
    let is_connected_any = app.phase.is_connected();

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for idx in visible_indices {
                let s = &app.data.servers[idx];
                let is_active = active_id == Some(s.id);
                let is_live = is_active && is_connected_any;
                let (row_rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());

                let bg = if is_active {
                    p.raised_bg
                } else if resp.hovered() {
                    p.hover_bg
                } else {
                    p.glass_fill
                };

                let stroke_color = if is_live {
                    p.positive
                } else if is_active {
                    p.accent
                } else {
                    p.hairline
                };
                ui.painter()
                    .rect_filled(row_rect, CornerRadius::same(RADIUS_CONTROL), bg);
                ui.painter().rect_stroke(
                    row_rect,
                    CornerRadius::same(RADIUS_CONTROL),
                    Stroke::new(1.0_f32, stroke_color),
                    StrokeKind::Inside,
                );

                // Кнопка звёздочки (Избранное)
                let star_rect = egui::Rect::from_center_size(
                    egui::pos2(row_rect.left() + 18.0, row_rect.center().y),
                    vec2(22.0, 22.0),
                );
                let star_resp = ui.interact(star_rect, ui.id().with(("fav_srv", s.id)), Sense::click());
                let star_hovered = star_resp.hovered();
                draw_star(
                    ui.painter(),
                    star_rect.center(),
                    6.2,
                    s.favorite,
                    if s.favorite {
                        p.warning
                    } else if star_hovered {
                        p.text_secondary
                    } else {
                        p.text_muted
                    },
                );
                if star_resp.on_hover_text(if s.favorite { "Убрать из избранного" } else { "Добавить в избранное" }).clicked() {
                    fav_idx = Some(idx);
                }

                // Флаг страны + имя и мета
                let title_src = s.display_title();
                let (flag_code, display_name) = split_flag_and_name(title_src);
                let flag_fallback = if flag_code.is_none() {
                    split_flag_and_name(&s.name).0
                } else {
                    flag_code
                };
                let text_left = if let Some(code) = flag_fallback {
                    let flag_rect = egui::Rect::from_center_size(
                        egui::pos2(row_rect.left() + 44.0, row_rect.top() + 17.0),
                        vec2(20.0, 13.0),
                    );
                    draw_flag(ui.painter(), flag_rect, code, p.hairline_strong);
                    row_rect.left() + 62.0
                } else {
                    row_rect.left() + 34.0
                };
                let text_clip = egui::Rect::from_min_max(
                    egui::pos2(text_left, row_rect.top()),
                    egui::pos2((row_rect.right() - 200.0).max(text_left + 40.0), row_rect.bottom()),
                );
                let text_painter = ui.painter().with_clip_rect(text_clip);
                text_painter.text(
                    egui::pos2(text_left, row_rect.top() + 17.0),
                    egui::Align2::LEFT_CENTER,
                    display_name,
                    egui::FontId::proportional(13.5),
                    p.text_primary,
                );
                let meta = format!("{} · {}:{}", s.subtitle(), s.address, s.port);
                text_painter.text(
                    egui::pos2(text_left, row_rect.top() + 34.0),
                    egui::Align2::LEFT_CENTER,
                    meta,
                    egui::FontId::monospace(11.0),
                    p.text_muted,
                );

                // Пинг справа
                let (ping_text, ping_color) = if let Some(u) = s.last_url_ping_ms {
                    let col = if u < 300 {
                        p.positive
                    } else if u < 800 {
                        p.warning
                    } else {
                        p.negative
                    };
                    (format!("{u} мс"), col)
                } else if let Some(err) = &s.last_ping_error {
                    let short = if err.to_lowercase().contains("таймаут") {
                        "таймаут"
                    } else if err.to_lowercase().contains("сброс") {
                        "сброс"
                    } else {
                        "ошибка"
                    };
                    (short.to_string(), p.negative)
                } else if let Some(t) = s.last_tcp_ping_ms {
                    let col = if t < 120 {
                        p.text_secondary
                    } else if t < 280 {
                        p.warning
                    } else {
                        p.negative
                    };
                    (format!("~{t} мс"), col)
                } else {
                    ("—".to_string(), p.text_muted)
                };
                ui.painter().text(
                    egui::pos2(row_rect.right() - 138.0, row_rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    ping_text,
                    egui::FontId::monospace(12.5),
                    ping_color,
                );
                let ping_tip = match (s.last_url_ping_ms, s.last_tcp_ping_ms, &s.last_ping_error) {
                    (Some(u), Some(t), _) => format!(
                        "HTTP 204 (реальный через весь маршрут): {u} мс\nTCP до входа: {t} мс\n(Некоторые клиенты показывают только TCP, поэтому цифра там ниже)"
                    ),
                    (Some(u), None, _) => {
                        format!("HTTP 204 (реальный через весь маршрут): {u} мс")
                    }
                    (None, Some(t), Some(err)) => {
                        format!("TCP до входа: {t} мс\nHTTP 204 не прошёл: {err}")
                    }
                    (None, None, Some(err)) => format!("Ошибка пинга: {err}"),
                    (None, Some(t), None) => format!(
                        "TCP до входа: {t} мс (не проверено HTTP 204 — нажми «Найти лучший» или ПКМ)"
                    ),
                    (None, None, None) => "Ещё не проверялся (нажми «Найти лучший» или ПКМ)".into(),
                };
                let ping_rect = egui::Rect::from_min_max(
                    egui::pos2(row_rect.right() - 196.0, row_rect.top() + 8.0),
                    egui::pos2(row_rect.right() - 132.0, row_rect.bottom() - 8.0),
                );
                ui.interact(ping_rect, ui.id().with(("ping_tip", s.id)), Sense::hover())
                    .on_hover_text(ping_tip);

                // Переключатель ядра на сервере (Авто / Xray / sing-box)
                let core_btn_rect = egui::Rect::from_center_size(
                    egui::pos2(row_rect.right() - 88.0, row_rect.center().y),
                    vec2(72.0, 24.0),
                );
                let core_resp = ui.interact(
                    core_btn_rect,
                    ui.id().with(("core_ov", s.id)),
                    Sense::click(),
                );
                let core_label = match s.core_override {
                    None => format!("Авто ({})", s.effective_core(global_core).label()),
                    Some(c) => c.label().to_string(),
                };
                ui.painter().rect_filled(
                    core_btn_rect,
                    CornerRadius::same(RADIUS_BADGE),
                    if core_resp.hovered() { p.hover_bg } else { p.raised_bg },
                );
                ui.painter().text(
                    core_btn_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    core_label,
                    egui::FontId::proportional(10.5),
                    if s.core_override.is_some() { p.accent } else { p.text_secondary },
                );
                let core_hovered = core_resp.hovered();
                if core_resp.on_hover_text("Нажми, чтобы сменить ядро только для этого сервера").clicked() {
                    cycle_core_idx = Some(idx);
                }

                // Кнопка удаления
                let del_rect = egui::Rect::from_center_size(
                    egui::pos2(row_rect.right() - 24.0, row_rect.center().y),
                    vec2(26.0, 26.0),
                );
                let del_resp = ui.interact(del_rect, ui.id().with(("del_srv", s.id)), Sense::click());
                draw_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(del_rect.center(), vec2(14.0, 14.0)),
                    Icon::Trash,
                    if del_resp.hovered() { p.negative } else { p.text_muted },
                );

                // Контекстное меню по правому клику
                let sid = s.id;
                let s_fav = s.favorite;
                let s_addr = format!("{}:{}", s.address, s.port);
                let s_title_cur = s.display_title().to_string();
                resp.context_menu(|ui| {
                    if ui.button("Подключиться").clicked() {
                        connect_id = Some(sid);
                        ui.close_menu();
                    }
                    if ui.add_enabled(!app.ping_running, egui::Button::new("Проверить пинг (HTTP 204)")).clicked() {
                        ping_one_id = Some(sid);
                        ui.close_menu();
                    }
                    if ui.button(if s_fav { "Убрать из избранного" } else { "Добавить в избранное" }).clicked() {
                        fav_idx = Some(idx);
                        ui.close_menu();
                    }
                    if ui.button("Переименовать").clicked() {
                        start_rename = Some((sid, s_title_cur.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Скопировать адрес").clicked() {
                        copy_addr = Some(s_addr.clone());
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Удалить").clicked() {
                        delete_id = Some(sid);
                        ui.close_menu();
                    }
                });

                if del_resp.clicked() {
                    delete_id = Some(s.id);
                } else if resp.double_clicked() {
                    connect_id = Some(s.id);
                } else if resp.clicked() && !core_hovered && !star_hovered {
                    select_id = Some(s.id);
                }

                if let Some(err) = &s.last_ping_error {
                    resp.on_hover_text(format!("Ошибка пинга: {err} (ПКМ — меню)"));
                }

                ui.add_space(4.0);
            }
        });

    if let Some(idx) = fav_idx {
        let srv = &mut app.data.servers[idx];
        srv.favorite = !srv.favorite;
        app.logger.info(
            LogCategory::Ui,
            "Избранное",
            format!("«{}»: {}", srv.display_title(), if srv.favorite { "добавлен" } else { "убран" }),
            None,
        );
        app.save();
    }
    if let Some((sid, cur_name)) = start_rename {
        app.renaming_server_id = Some(sid);
        app.rename_input = cur_name;
    }
    if let Some(addr) = copy_addr {
        ui.ctx().copy_text(addr);
        app.toast("Адрес скопирован");
    }
    if let Some(idx) = cycle_core_idx {
        let srv = &mut app.data.servers[idx];
        srv.core_override = match srv.core_override {
            None => Some(CoreKind::Xray),
            Some(CoreKind::Xray) => Some(CoreKind::SingBox),
            Some(CoreKind::SingBox) => None,
        };
        let label = match srv.core_override {
            None => format!("Авто ({})", srv.effective_core(global_core).label()),
            Some(c) => c.label().to_string(),
        };
        let title = srv.display_title().to_string();
        app.logger.info(
            LogCategory::Ui,
            "Ядро для сервера",
            format!("«{title}» → {label}"),
            None,
        );
        app.toast(&format!("Ядро для «{title}»: {label}"));
        app.save();
    }
    if let Some(id) = select_id {
        app.select_server(id);
    }
    if let Some(id) = connect_id {
        app.select_server(id);
        app.start_connect();
    }
    if let Some(id) = ping_one_id {
        app.start_ping_single(id);
    }
    if let Some(id) = delete_id {
        app.data.servers.retain(|s| s.id != id);
        if app.data.settings.active_server_id == Some(id) {
            app.data.settings.active_server_id = None;
        }
        app.logger.info(LogCategory::Ui, "Удаление сервера", "Сервер удалён из списка", None);
        app.save();
    }
}

/// Рисует чёткую векторную 5-конечную звёздочку (без emoji).
fn draw_star(painter: &egui::Painter, center: Pos2, outer_r: f32, filled: bool, color: egui::Color32) {
    let inner_r = outer_r * 0.45;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        pts.push(Pos2::new(center.x + angle.cos() * r, center.y + angle.sin() * r));
    }
    if filled {
        painter.add(egui::Shape::convex_polygon(pts.clone(), color, Stroke::NONE));
    } else {
        for i in 0..10 {
            painter.line_segment([pts[i], pts[(i + 1) % 10]], Stroke::new(1.2_f32, color));
        }
    }
}
