use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Power,
    Dashboard,
    Servers,
    Sub,
    Route,
    Logs,
    Settings,
    Trash,
    Search,
    Alert,
    Download,
    Sun,
    Moon,
    Broom,
}

/// Рисует единый набор минималистичных линейных иконок (Lucide-стиль, stroke 1.5, без эмодзи).
pub fn draw_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let st = Stroke::new(1.5_f32, color);
    let pt = |x: f32, y: f32| Pos2::new(c.x + x * s, c.y + y * s);

    match icon {
        Icon::Power => {
            painter.line_segment([pt(0.0, -0.78), pt(0.0, -0.08)], st);
            draw_arc(painter, c, s * 0.66, -0.95, 4.10, st);
        }
        Icon::Dashboard => {
            painter.circle_stroke(c, s * 0.72, st);
            painter.circle_filled(c, s * 0.22, color);
        }
        Icon::Servers => {
            for y in [-0.44, 0.28] {
                painter.rect_stroke(
                    Rect::from_center_size(pt(0.0, y), Vec2::new(s * 1.44, s * 0.48)),
                    2.5,
                    st,
                    egui::StrokeKind::Middle,
                );
                painter.circle_filled(pt(-0.42, y), 1.3, color);
            }
        }
        Icon::Sub => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(s * 1.32, s * 1.42)),
                2.5,
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([pt(-0.34, -0.28), pt(0.34, -0.28)], st);
            painter.line_segment([pt(-0.34, 0.05), pt(0.34, 0.05)], st);
            painter.line_segment([pt(-0.34, 0.36), pt(0.10, 0.36)], st);
        }
        Icon::Route => {
            painter.circle_stroke(pt(-0.48, -0.40), s * 0.22, st);
            painter.circle_stroke(pt(0.48, 0.40), s * 0.22, st);
            painter.line_segment([pt(-0.24, -0.40), pt(0.28, -0.40)], st);
            painter.line_segment([pt(0.28, -0.40), pt(-0.28, 0.40)], st);
            painter.line_segment([pt(-0.28, 0.40), pt(0.24, 0.40)], st);
        }
        Icon::Logs => {
            painter.line_segment([pt(-0.58, -0.40), pt(-0.20, -0.02)], st);
            painter.line_segment([pt(-0.20, -0.02), pt(-0.58, 0.36)], st);
            painter.line_segment([pt(0.02, 0.38), pt(0.58, 0.38)], st);
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.30, st);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = a.sin_cos();
                painter.line_segment(
                    [pt(cs * 0.50, sn * 0.50), pt(cs * 0.78, sn * 0.78)],
                    st,
                );
            }
        }
        Icon::Trash => {
            painter.line_segment([pt(-0.60, -0.42), pt(0.60, -0.42)], st);
            painter.line_segment([pt(-0.22, -0.42), pt(-0.18, -0.68)], st);
            painter.line_segment([pt(-0.18, -0.68), pt(0.18, -0.68)], st);
            painter.line_segment([pt(0.18, -0.68), pt(0.22, -0.42)], st);
            painter.line_segment([pt(-0.44, -0.42), pt(-0.36, 0.65)], st);
            painter.line_segment([pt(-0.36, 0.65), pt(0.36, 0.65)], st);
            painter.line_segment([pt(0.36, 0.65), pt(0.44, -0.42)], st);
        }
        Icon::Search => {
            painter.circle_stroke(pt(-0.14, -0.14), s * 0.46, st);
            painter.line_segment([pt(0.20, 0.20), pt(0.66, 0.66)], st);
        }
        Icon::Alert => {
            painter.line_segment([pt(0.0, -0.66), pt(0.66, 0.56)], st);
            painter.line_segment([pt(0.66, 0.56), pt(-0.66, 0.56)], st);
            painter.line_segment([pt(-0.66, 0.56), pt(0.0, -0.66)], st);
            painter.line_segment([pt(0.0, -0.22), pt(0.0, 0.16)], st);
            painter.circle_filled(pt(0.0, 0.36), 1.2, color);
        }
        Icon::Download => {
            painter.line_segment([pt(0.0, -0.64), pt(0.0, 0.24)], st);
            painter.line_segment([pt(-0.34, -0.06), pt(0.0, 0.28)], st);
            painter.line_segment([pt(0.34, -0.06), pt(0.0, 0.28)], st);
            painter.line_segment([pt(-0.60, 0.56), pt(0.60, 0.56)], st);
        }
        Icon::Sun => {
            // Заполненное солнце + короткие лучи (отличается от шестерёнки настроек)
            painter.circle_filled(c, s * 0.36, color);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = a.sin_cos();
                painter.line_segment([pt(cs * 0.58, sn * 0.58), pt(cs * 0.80, sn * 0.80)], Stroke::new(1.3_f32, color));
            }
        }
        Icon::Moon => {
            draw_arc(painter, c, s * 0.58, 0.65, 4.75, st);
            draw_arc(painter, pt(0.28, -0.20), s * 0.44, 1.4, 4.0, st);
        }
        Icon::Broom => {
            painter.line_segment([pt(-0.54, -0.54), pt(0.20, 0.20)], st);
            painter.line_segment([pt(0.04, 0.36), pt(0.36, 0.04)], st);
            painter.line_segment([pt(0.04, 0.36), pt(0.40, 0.64)], st);
            painter.line_segment([pt(0.36, 0.04), pt(0.64, 0.40)], st);
            painter.line_segment([pt(0.40, 0.64), pt(0.64, 0.40)], st);
        }
    }
}

fn draw_arc(painter: &Painter, center: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
    let segs = 22;
    let pts: Vec<Pos2> = (0..=segs)
        .map(|i| {
            let a = start + sweep * (i as f32 / segs as f32);
            Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
        })
        .collect();
    for pair in pts.windows(2) {
        painter.line_segment([pair[0], pair[1]], stroke);
    }
}
