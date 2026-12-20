use egui::{vec2, CornerRadius, RichText, ScrollArea, Sense, Stroke, StrokeKind};
use uuid::Uuid;

use crate::app::FloweryApp;
use crate::core::logger::LogCategory;
use crate::core::models::{CoreKind, RoutingPreset, RoutingRule, RuleAction, TunnelMode};
use crate::icons::{draw_icon, Icon};
use crate::platform::proc_list::list_running_processes;
use crate::theme::{glass_card, primary_button, secondary_button, Palette, RADIUS_BADGE, RADIUS_CONTROL};

pub fn render_routing(app: &mut FloweryApp, ui: &mut egui::Ui, p: &Palette) {
    ui.label(RichText::new("Маршрутизация").size(24.0).color(p.text_primary));
    ui.label(
        RichText::new("Выбери, какие сайты и программы идут через VPN, а какие напрямую. Применяется при следующем подключении.")
            .size(13.0)
            .color(p.text_secondary),
    );
    ui.add_space(14.0);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. Основные пресеты
            ui.columns(3, |cols| {
                let presets = [
                    (RoutingPreset::AllVpn, "Весь трафик", "Все сайты и приложения идут через VPN, кроме LAN"),
                    (RoutingPreset::BypassRuLan, "Обход РФ и LAN", "Российские домены (.ru/.рф) и локальные сети напрямую"),
                    (RoutingPreset::ProxyListOnly, "Только список", "Напрямую всё, кроме правил со статусом «Через VPN»"),
                ];
                for (i, (preset, title, desc)) in presets.iter().enumerate() {
                    let selected = app.data.settings.routing_preset == *preset;
                    let resp = egui::Frame::new()
                        .fill(if selected { p.raised_bg } else { p.glass_fill })
                        .stroke(Stroke::new(1.0_f32, if selected { p.accent } else { p.hairline }))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(14)
                        .show(&mut cols[i], |ui| {
                            ui.set_min_height(64.0);
                            ui.label(RichText::new(*title).size(14.5).color(p.text_primary));
                            ui.add_space(4.0);
                            ui.label(RichText::new(*desc).size(12.0).color(p.text_secondary));
                        })
                        .response;
                    let click_resp = cols[i].interact(
                        resp.rect,
                        cols[i].id().with(("preset", i)),
                        Sense::click(),
                    );
                    if click_resp.clicked() && !selected {
                        app.data.settings.routing_preset = *preset;
                        app.logger.info(
                            LogCategory::Routing,
                            "Смена пресета маршрутизации",
                            format!("Выбран пресет «{}»", preset.label()),
                            None,
                        );
                        app.save();
                    }
                }
            });

            ui.add_space(12.0);

            // 2. Пользовательские правила доменов/IP
            glass_card(ui, p, 16, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Свои правила для сайтов").size(15.0).color(p.text_primary));
                ui.label(
                    RichText::new("Просто впиши домен (например youtube.com) и выбери действие. Для точного совпадения или IP: full:ya.ru, ip:1.1.1.1/32")
                        .size(12.0)
                        .color(p.text_muted),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.new_rule_pattern)
                            .hint_text("youtube.com / full:ya.ru / ip:1.1.1.1/32")
                            .desired_width(360.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    egui::ComboBox::from_id_salt("new_rule_action")
                        .selected_text(app.new_rule_action.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.new_rule_action, RuleAction::Direct, RuleAction::Direct.label());
                            ui.selectable_value(&mut app.new_rule_action, RuleAction::Proxy, RuleAction::Proxy.label());
                            ui.selectable_value(&mut app.new_rule_action, RuleAction::Block, RuleAction::Block.label());
                        });
                    if primary_button(ui, p, "Добавить").clicked() {
                        let pat = app.new_rule_pattern.trim().to_string();
                        if !pat.is_empty() {
                            app.data.settings.custom_rules.push(RoutingRule {
                                id: Uuid::new_v4(),
                                enabled: true,
                                pattern: pat.clone(),
                                action: app.new_rule_action,
                                note: String::new(),
                            });
                            app.logger.info(
                                LogCategory::Routing,
                                "Добавлено правило",
                                format!("{pat} → {}", app.new_rule_action.label()),
                                None,
                            );
                            app.new_rule_pattern.clear();
                            app.save();
                        }
                    }
                });

                ui.add_space(8.0);
                let mut delete_rule_id = None;
                let mut changed = false;

                for rule in &mut app.data.settings.custom_rules {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(RADIUS_CONTROL), p.raised_bg);
                    ui.painter().rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0_f32, p.hairline), StrokeKind::Inside);

                    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(10.0, 4.0))));
                    child_ui.horizontal(|ui| {
                        if ui.checkbox(&mut rule.enabled, "").changed() {
                            changed = true;
                        }
                        ui.label(RichText::new(&rule.pattern).monospace().size(12.5).color(p.text_primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (dr, dresp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                            draw_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(dr.center(), vec2(14.0, 14.0)),
                                Icon::Trash,
                                if dresp.hovered() { p.negative } else { p.text_muted },
                            );
                            if dresp.clicked() {
                                delete_rule_id = Some(rule.id);
                            }
                            let color = match rule.action {
                                RuleAction::Direct => p.positive,
                                RuleAction::Proxy => p.accent,
                                RuleAction::Block => p.negative,
                            };
                            ui.label(RichText::new(rule.action.label()).size(12.0).color(color));
                        });
                    });
                    ui.add_space(4.0);
                }

                if let Some(id) = delete_rule_id {
                    app.data.settings.custom_rules.retain(|r| r.id != id);
                    app.logger.info(LogCategory::Routing, "Удалено правило", "Пользовательское правило удалено", None);
                    changed = true;
                }
                if changed {
                    app.save();
                }
            });

            ui.add_space(12.0);

            // 3. Исключение приложений с выбором из запущенных процессов Windows
            let proc_supported = app.data.settings.core == CoreKind::SingBox
                && app.data.settings.tunnel_mode == TunnelMode::TunNative;

            glass_card(ui, p, 16, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Исключение приложений (напрямую мимо VPN)").size(15.0).color(p.text_primary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !proc_supported && secondary_button(ui, p, "Включить sing-box TUN").clicked() {
                            app.data.settings.core = CoreKind::SingBox;
                            app.data.settings.tunnel_mode = TunnelMode::TunNative;
                            app.logger.info(
                                LogCategory::Routing,
                                "Переключение на sing-box TUN",
                                "Активирована поддержка исключения процессов",
                                None,
                            );
                            app.save();
                        }
                    });
                });

                if !proc_supported {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        draw_icon(ui.painter(), ir, Icon::Alert, p.warning);
                        ui.label(
                            RichText::new("Исключение по процессу работает только в режиме «sing-box · TUN (нативный)». Список сохраняется и применится при переключении.")
                                .size(12.0)
                                .color(p.warning),
                        );
                    });
                }

                ui.add_space(8.0);
                // Профили списков приложений (Игры / Работа / Основной и т.д.)
                app.data.settings.ensure_app_profiles();
                let active_pid = app.data.settings.active_app_profile_id;
                let profile_items: Vec<(Uuid, String, usize)> = app
                    .data
                    .settings
                    .app_profiles
                    .iter()
                    .map(|pr| (pr.id, pr.name.clone(), pr.processes.len()))
                    .collect();
                let mut switch_profile_id = None;
                let mut delete_profile_id = None;

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Профиль:").size(12.0).color(p.text_muted));
                    for (pid, pname, count) in &profile_items {
                        let sel = active_pid == Some(*pid);
                        let btn = egui::Button::new(
                            RichText::new(format!("{pname} ({count})"))
                                .size(12.0)
                                .color(if sel { p.accent_text } else { p.text_secondary }),
                        )
                        .fill(if sel { p.accent } else { p.raised_bg })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(RADIUS_BADGE));
                        if ui.add(btn).clicked() && !sel {
                            switch_profile_id = Some(*pid);
                        }
                    }
                    if ui.small_button("+ Новый").clicked() {
                        app.show_app_profile_input = true;
                        app.app_profile_rename_mode = false;
                        app.app_profile_name_input.clear();
                    }
                    if ui.small_button("Переименовать").clicked() {
                        app.show_app_profile_input = true;
                        app.app_profile_rename_mode = true;
                        app.app_profile_name_input = app
                            .data
                            .settings
                            .active_app_profile()
                            .map(|pr| pr.name.clone())
                            .unwrap_or_default();
                    }
                    if profile_items.len() > 1 && ui.small_button("Удалить").clicked() {
                        delete_profile_id = active_pid;
                    }
                });

                if let Some(pid) = switch_profile_id {
                    app.data.settings.select_app_profile(pid);
                    let pname = app
                        .data
                        .settings
                        .active_app_profile()
                        .map(|pr| pr.name.clone())
                        .unwrap_or_default();
                    app.logger.info(
                        LogCategory::Routing,
                        "Смена профиля приложений",
                        format!("Выбран профиль «{pname}»"),
                        None,
                    );
                    app.save();
                }
                if let Some(pid) = delete_profile_id {
                    if app.data.settings.delete_app_profile(pid) {
                        app.logger.info(
                            LogCategory::Routing,
                            "Удалён профиль приложений",
                            "Активным стал первый оставшийся профиль",
                            None,
                        );
                        app.save();
                    }
                }

                if app.show_app_profile_input {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut app.app_profile_name_input)
                                .hint_text("Например: Игры, Работа, Стримы")
                                .desired_width(220.0),
                        );
                        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if primary_button(ui, p, "Сохранить").clicked() || enter {
                            let val = app.app_profile_name_input.trim().to_string();
                            if !val.is_empty() {
                                if app.app_profile_rename_mode {
                                    if let Some(pr) = app.data.settings.active_app_profile_mut() {
                                        pr.name = val.clone();
                                    }
                                    app.logger.info(
                                        LogCategory::Routing,
                                        "Переименован профиль приложений",
                                        val,
                                        None,
                                    );
                                } else {
                                    app.data.settings.create_app_profile(val.clone());
                                    app.logger.info(
                                        LogCategory::Routing,
                                        "Создан профиль приложений",
                                        format!("«{val}»"),
                                        None,
                                    );
                                }
                                app.save();
                            }
                            app.show_app_profile_input = false;
                        }
                        if secondary_button(ui, p, "Отмена").clicked() || esc {
                            app.show_app_profile_input = false;
                        }
                    });
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.new_proc_input)
                            .hint_text("steam.exe или полный путь")
                            .desired_width(240.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    if primary_button(ui, p, "Добавить").clicked() {
                        let val = app.new_proc_input.trim().to_string();
                        if !val.is_empty() {
                            let added = if let Some(pr) = app.data.settings.active_app_profile_mut() {
                                if !pr.processes.contains(&val) {
                                    pr.processes.push(val.clone());
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            if added {
                                app.data.settings.sync_excluded_from_active_profile();
                                app.logger.info(LogCategory::Routing, "Исключён процесс", format!("{val} напрямую"), None);
                                app.new_proc_input.clear();
                                app.save();
                            }
                        }
                    }
                    if secondary_button(ui, p, "Из запущенных…").clicked() {
                        app.show_proc_picker = !app.show_proc_picker;
                        if app.show_proc_picker {
                            app.running_procs = list_running_processes();
                        }
                    }
                    if secondary_button(ui, p, "Выбрать .exe…").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Исполняемый файл", &["exe"])
                            .pick_file()
                        {
                            let s = path.display().to_string();
                            let added = if let Some(pr) = app.data.settings.active_app_profile_mut() {
                                if !pr.processes.contains(&s) {
                                    pr.processes.push(s.clone());
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            if added {
                                app.data.settings.sync_excluded_from_active_profile();
                                app.logger.info(LogCategory::Routing, "Исключён процесс", format!("Выбран файл {s}"), None);
                                app.save();
                            }
                        }
                    }
                });

                // Встроенный выбор из запущенных программ Windows
                if app.show_proc_picker {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(p.trough_bg)
                        .stroke(Stroke::new(1.0_f32, p.hairline))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.proc_picker_search)
                                        .hint_text("Фильтр запущенных программ…")
                                        .desired_width(240.0),
                                );
                                if ui.small_button("Обновить").clicked() {
                                    app.running_procs = list_running_processes();
                                }
                                if ui.small_button("Закрыть").clicked() {
                                    app.show_proc_picker = false;
                                }
                            });
                            ui.add_space(6.0);
                            let q = app.proc_picker_search.trim().to_lowercase();
                            let filtered: Vec<&String> = app
                                .running_procs
                                .iter()
                                .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
                                .take(60)
                                .collect();
                            let mut picked = None;
                            if filtered.is_empty() {
                                ui.label(
                                    RichText::new("Ничего не найдено — попробуй другой фильтр или «Обновить»")
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                            } else {
                                ScrollArea::vertical()
                                    .id_salt("proc_picker_scroll")
                                    .max_height(130.0)
                                    .show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            for name in filtered {
                                                let already = app.data.settings.excluded_processes.contains(name);
                                                let btn = egui::Button::new(
                                                    RichText::new(name)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(if already { p.positive } else { p.text_primary }),
                                                )
                                                .fill(p.raised_bg)
                                                .corner_radius(CornerRadius::same(RADIUS_BADGE));
                                                if ui
                                                    .add_enabled(!already, btn)
                                                    .on_hover_text(if already { "Уже в исключениях" } else { "Нажми, чтобы пустить мимо VPN" })
                                                    .clicked()
                                                {
                                                    picked = Some(name.clone());
                                                }
                                            }
                                        });
                                    });
                            }
                            if let Some(p_name) = picked {
                                if let Some(pr) = app.data.settings.active_app_profile_mut() {
                                    if !pr.processes.contains(&p_name) {
                                        pr.processes.push(p_name.clone());
                                    }
                                }
                                app.data.settings.sync_excluded_from_active_profile();
                                app.logger.info(LogCategory::Routing, "Исключён процесс", format!("Выбран из списка: {p_name}"), None);
                                app.save();
                            }
                        });
                }

                ui.add_space(8.0);
                let mut remove_idx = None;
                for (i, proc_name) in app.data.settings.excluded_processes.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(proc_name).monospace().size(12.5).color(p.text_primary));
                        if ui.small_button("Убрать").clicked() {
                            remove_idx = Some(i);
                        }
                    });
                }
                if let Some(i) = remove_idx {
                    let removed = if let Some(pr) = app.data.settings.active_app_profile_mut() {
                        (i < pr.processes.len()).then(|| pr.processes.remove(i))
                    } else {
                        None
                    };
                    if let Some(removed) = removed {
                        app.data.settings.sync_excluded_from_active_profile();
                        app.logger.info(LogCategory::Routing, "Процесс убран из исключений", removed, None);
                        app.save();
                    }
                }
            });
        });
}
