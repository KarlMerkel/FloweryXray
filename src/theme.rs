use egui::{
    vec2, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Margin, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Visuals,
};

use crate::core::models::ThemeMode;

/// Токены Liquid Glass (по навыку /unslop — спокойная графитовая шкала,
/// без нарисованных градиентных пятен, неоновых свечений и серых полос сверху).
#[derive(Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub sidebar_bg: Color32,
    pub main_bg: Color32,
    pub glass_fill: Color32,
    pub glass_fill_strong: Color32,
    pub trough_bg: Color32,
    pub raised_bg: Color32,
    pub hover_bg: Color32,
    pub nav_active_bg: Color32,
    pub nav_hover_bg: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub positive: Color32,
    pub warning: Color32,
    pub negative: Color32,
    pub negative_soft: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                is_dark: true,
                sidebar_bg: Color32::from_rgba_unmultiplied(13, 14, 17, 178),
                main_bg: Color32::from_rgba_unmultiplied(18, 19, 23, 212),
                glass_fill: Color32::from_rgba_unmultiplied(28, 30, 35, 218),
                glass_fill_strong: Color32::from_rgba_unmultiplied(36, 39, 46, 228),
                trough_bg: Color32::from_rgba_unmultiplied(14, 15, 19, 200),
                raised_bg: Color32::from_rgba_unmultiplied(44, 47, 55, 235),
                hover_bg: Color32::from_rgba_unmultiplied(52, 56, 65, 238),
                nav_active_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
                nav_hover_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 8),
                hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                hairline_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 32),
                text_primary: Color32::from_rgb(237, 237, 237),
                text_secondary: Color32::from_rgb(161, 161, 166),
                text_muted: Color32::from_rgb(126, 130, 140),
                accent: Color32::from_rgb(86, 182, 230),
                accent_text: Color32::from_rgb(10, 18, 24),
                accent_soft: Color32::from_rgba_unmultiplied(86, 182, 230, 28),
                positive: Color32::from_rgb(76, 195, 138),
                warning: Color32::from_rgb(240, 165, 46),
                negative: Color32::from_rgb(229, 72, 77),
                negative_soft: Color32::from_rgba_unmultiplied(229, 72, 77, 26),
            },
            ThemeMode::Light => Self {
                is_dark: false,
                sidebar_bg: Color32::from_rgba_unmultiplied(242, 244, 247, 196),
                main_bg: Color32::from_rgba_unmultiplied(248, 249, 251, 218),
                glass_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 224),
                glass_fill_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 242),
                trough_bg: Color32::from_rgba_unmultiplied(228, 231, 237, 200),
                raised_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 245),
                hover_bg: Color32::from_rgba_unmultiplied(236, 239, 245, 240),
                nav_active_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 10),
                nav_hover_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 5),
                hairline: Color32::from_rgba_unmultiplied(18, 20, 24, 18),
                hairline_strong: Color32::from_rgba_unmultiplied(18, 20, 24, 34),
                text_primary: Color32::from_rgb(23, 23, 23),
                text_secondary: Color32::from_rgb(82, 82, 82),
                text_muted: Color32::from_rgb(115, 115, 115),
                accent: Color32::from_rgb(24, 132, 184),
                accent_text: Color32::WHITE,
                accent_soft: Color32::from_rgba_unmultiplied(24, 132, 184, 24),
                positive: Color32::from_rgb(22, 163, 74),
                warning: Color32::from_rgb(198, 128, 10),
                negative: Color32::from_rgb(220, 44, 48),
                negative_soft: Color32::from_rgba_unmultiplied(220, 44, 48, 24),
            },
        }
    }
}

pub const RADIUS_PANEL: u8 = 16;
pub const RADIUS_CARD: u8 = 14;
pub const RADIUS_CONTROL: u8 = 9;
pub const RADIUS_BADGE: u8 = 6;

pub fn setup_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let ui_candidates: &[&str] = if cfg!(windows) {
        &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\SegUIVar.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/Library/Fonts/Arial.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
    };
    for path in ui_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_ui".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "sys_ui".to_owned());
            break;
        }
    }

    let mono_candidates: &[&str] = if cfg!(windows) {
        &[
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\consola.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/Supplemental/Courier New.ttf",
            "/System/Library/Fonts/Monaco.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        ]
    };
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_mono".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "sys_mono".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &Context, mode: ThemeMode) {
    let p = Palette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    visuals.window_fill = Color32::TRANSPARENT;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.override_text_color = Some(p.text_primary);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.glass_fill;
    visuals.widgets.noninteractive.weak_bg_fill = p.glass_fill;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = p.raised_bg;
    visuals.widgets.inactive.weak_bg_fill = p.glass_fill_strong;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = p.hover_bg;
    visuals.widgets.hovered.weak_bg_fill = p.hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.hairline_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.window_corner_radius = CornerRadius::same(RADIUS_PANEL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_CARD);
    visuals.window_stroke = Stroke::new(1.0_f32, p.hairline);
    visuals.striped = false;

    ctx.set_visuals(visuals);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.window_margin = Margin::same(0);
        s.spacing.interact_size = vec2(32.0, 30.0);
        s.interaction.tooltip_delay = 0.35;
    });
}

/// Чистая матовая карточка Liquid Glass: спокойная полупрозрачная заливка и тонкий контур.
pub fn glass_card<R>(
    ui: &mut egui::Ui,
    p: &Palette,
    padding: i8,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(p.glass_fill)
        .stroke(Stroke::new(1.0_f32, p.hairline))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(padding))
        .show(ui, add_contents)
}

pub fn status_dot(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    painter.circle_filled(center, radius, color);
}

pub fn primary_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(p.accent_text).size(13.0))
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(vec2(0.0, 32.0));
    ui.add(btn)
}

pub fn secondary_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(p.text_primary).size(12.5))
        .fill(p.glass_fill_strong)
        .stroke(Stroke::new(1.0_f32, p.hairline))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(vec2(0.0, 30.0));
    let r = ui.add(btn);
    if r.hovered() {
        ui.painter().rect_stroke(
            r.rect,
            CornerRadius::same(RADIUS_CONTROL),
            Stroke::new(1.0_f32, p.hairline_strong),
            StrokeKind::Inside,
        );
    }
    r
}

/// Единый сегментированный переключатель в стиле macOS / Windows 11.
/// Возвращает индекс нажатого сегмента, если пользователь переключил.
pub fn segmented_control(
    ui: &mut egui::Ui,
    id_salt: &str,
    p: &Palette,
    items: &[(&str, bool)],
    selected: usize,
    total_width: f32,
    height: f32,
) -> Option<usize> {
    let count = items.len().max(1);
    let pad = 3.0_f32;
    let w = total_width.min(ui.available_width()).max(120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());

    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL + 2), p.trough_bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL + 2),
        Stroke::new(1.0_f32, p.hairline),
        StrokeKind::Inside,
    );

    let seg_w = (rect.width() - pad * 2.0) / count as f32;
    let seg_h = rect.height() - pad * 2.0;
    let mut clicked = None;

    for (i, (label, has_dot_warn)) in items.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad + i as f32 * seg_w, rect.top() + pad),
            vec2(seg_w, seg_h),
        );
        let resp = ui.interact(seg_rect, ui.id().with((id_salt, i)), Sense::click());
        let is_sel = i == selected;

        if is_sel {
            ui.painter()
                .rect_filled(seg_rect, CornerRadius::same(RADIUS_CONTROL - 1), p.raised_bg);
            ui.painter().rect_stroke(
                seg_rect,
                CornerRadius::same(RADIUS_CONTROL - 1),
                Stroke::new(1.0_f32, p.hairline_strong),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(
                seg_rect,
                CornerRadius::same(RADIUS_CONTROL - 1),
                Color32::from_rgba_unmultiplied(255, 255, 255, if p.is_dark { 10 } else { 80 }),
            );
        }

        let text_color = if is_sel || resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };

        let label_offset = if *has_dot_warn { 5.0 } else { 0.0 };
        let galley = ui.painter().layout_no_wrap(
            (*label).to_string(),
            FontId::proportional(12.5),
            text_color,
        );
        let text_x = seg_rect.center().x + label_offset;
        ui.painter().text(
            Pos2::new(text_x, seg_rect.center().y),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(12.5),
            text_color,
        );

        if *has_dot_warn {
            let dot_pos = Pos2::new(
                text_x - galley.size().x * 0.5 - 7.0,
                seg_rect.center().y,
            );
            ui.painter().circle_filled(dot_pos, 2.5, p.warning);
        }

        if resp.clicked() && !is_sel {
            clicked = Some(i);
        }
    }

    clicked
}
