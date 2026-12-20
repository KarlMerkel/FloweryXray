use egui::{vec2, CornerRadius, Margin, RichText, Sense, Stroke};

use crate::app::FloweryApp;
use crate::core::logger::LogCategory;
use crate::core::models::ThemeMode;
use crate::icons::{draw_icon, Icon};
use crate::theme::{status_dot, Palette, RADIUS_CONTROL};
use crate::ui::Page;

pub fn render_sidebar(app: &mut FloweryApp, ctx: &egui::Context, p: &Palette) {
    let panel = egui::Frame::new()
        .fill(p.sidebar_bg)
        .inner_margin(Margin::symmetric(12, 16));

    egui::SidePanel::left("sidebar")
        .exact_width(216.0)
        .resizable(false)
        .frame(panel)
        .show(ctx, |ui| {
            // Тихая разделительная линия справа
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    egui::pos2(rect.right() + 12.0, rect.top() - 16.0),
                    egui::pos2(rect.right() + 12.0, rect.bottom() + 16.0),
                ],
                Stroke::new(1.0_f32, p.hairline),
            );

            // Логотип (чистая типографика + живая точка статуса)
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                let (dot_rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                let dot_color = if app.phase.is_connected() {
                    match app.verify_state {
                        crate::app::VerifyState::Checking => p.accent,
                        crate::app::VerifyState::Failed(_) => p.warning,
                        _ => p.positive,
                    }
                } else if app.phase.is_busy() {
                    p.accent
                } else if matches!(app.phase, crate::core::models::ConnectionPhase::Failed(_)) {
                    p.negative
                } else {
                    p.text_muted
                };
                status_dot(ui.painter(), dot_rect.center(), 4.0, dot_color);
                ui.add_space(4.0);
                ui.label(
                    RichText::new("FloweryXray")
                        .size(16.0)
                        .strong()
                        .color(p.text_primary),
                );
            });

            ui.add_space(20.0);

            let items = [
                (Page::Dashboard, Icon::Dashboard, "Подключение", None),
                (
                    Page::Servers,
                    Icon::Servers,
                    "Серверы",
                    Some(app.data.servers.len().to_string()),
                ),
                (
                    Page::Subscriptions,
                    Icon::Sub,
                    "Подписки",
                    Some(app.data.subscriptions.len().to_string()),
                ),
                (Page::Routing, Icon::Route, "Маршрутизация", None),
                (
                    Page::Logs,
                    Icon::Logs,
                    "Логи и ошибки",
                    app.error_count_badge(),
                ),
                (Page::Settings, Icon::Settings, "Настройки", None),
            ];

            for (page, icon, label, badge) in items {
                let selected = app.page == page;
                let (row_rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());

                let bg = if selected {
                    p.nav_active_bg
                } else if resp.hovered() {
                    p.nav_hover_bg
                } else {
                    egui::Color32::TRANSPARENT
                };

                if bg != egui::Color32::TRANSPARENT {
                    ui.painter()
                        .rect_filled(row_rect, CornerRadius::same(RADIUS_CONTROL), bg);
                }
                if selected {
                    // Аккуратная вертикальная акцентная полоска 3x16px слева без тяжёлой рамки
                    let bar = egui::Rect::from_center_size(
                        egui::pos2(row_rect.left() + 3.0, row_rect.center().y),
                        vec2(3.0, 16.0),
                    );
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), p.accent);
                }

                let icon_color = if selected { p.text_primary } else { p.text_muted };
                let text_color = if selected || resp.hovered() {
                    p.text_primary
                } else {
                    p.text_secondary
                };

                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(row_rect.left() + 20.0, row_rect.center().y),
                    vec2(16.0, 16.0),
                );
                draw_icon(ui.painter(), icon_rect, icon, icon_color);

                ui.painter().text(
                    egui::pos2(row_rect.left() + 38.0, row_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(13.5),
                    text_color,
                );

                if let Some(b) = badge {
                    let b_color = if page == Page::Logs {
                        p.negative
                    } else {
                        p.text_muted
                    };
                    ui.painter().text(
                        egui::pos2(row_rect.right() - 10.0, row_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        b,
                        egui::FontId::monospace(11.5),
                        b_color,
                    );
                }

                if resp.clicked() && app.page != page {
                    app.logger.trace(
                        LogCategory::Ui,
                        "Навигация",
                        format!("Открыт раздел «{label}»"),
                    );
                    app.page = page;
                }
                ui.add_space(2.0);
            }

            // Нижняя строка: статус прав + переключатель темы
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(2.0);
                let (foot_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        egui::pos2(foot_rect.left(), foot_rect.top() - 6.0),
                        egui::pos2(foot_rect.right(), foot_rect.top() - 6.0),
                    ],
                    Stroke::new(1.0_f32, p.hairline),
                );

                let priv_text = if app.is_admin {
                    "Администратор"
                } else {
                    "Без прав админа"
                };
                let priv_color = if app.is_admin { p.text_muted } else { p.warning };
                ui.painter().text(
                    egui::pos2(foot_rect.left() + 8.0, foot_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    priv_text,
                    egui::FontId::proportional(12.0),
                    priv_color,
                );

                let theme_btn = egui::Rect::from_center_size(
                    egui::pos2(foot_rect.right() - 16.0, foot_rect.center().y),
                    vec2(28.0, 28.0),
                );
                let resp = ui.interact(theme_btn, ui.id().with("theme_toggle"), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(
                        theme_btn,
                        CornerRadius::same(RADIUS_CONTROL),
                        p.hover_bg,
                    );
                }
                let theme_icon = match app.data.settings.theme {
                    ThemeMode::Dark => Icon::Sun,
                    ThemeMode::Light => Icon::Moon,
                };
                draw_icon(
                    ui.painter(),
                    egui::Rect::from_center_size(theme_btn.center(), vec2(15.0, 15.0)),
                    theme_icon,
                    p.text_secondary,
                );
                if resp.on_hover_text("Переключить тему (Тёмная / Светлая)").clicked() {
                    app.toggle_theme(ctx);
                }
            });
        });
}
