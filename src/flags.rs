use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

/// Извлекает двухбуквенный код страны (ISO 3166-1 alpha-2) из regional-indicator флага emoji
/// (например, `🇷🇺` -> `"RU"`, `🇩🇪` -> `"DE"`, `🇪🇺` -> `"EU"`) и возвращает очищенное название.
pub fn split_flag_and_name(name: &str) -> (Option<[u8; 2]>, String) {
    let chars: Vec<char> = name.chars().collect();
    let mut flag: Option<[u8; 2]> = None;
    let mut out = String::with_capacity(name.len());
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if let Some(a) = ri_to_ascii(c) {
            if i + 1 < chars.len() {
                if let Some(b) = ri_to_ascii(chars[i + 1]) {
                    if flag.is_none() {
                        flag = Some([a, b]);
                    }
                    // Пропускаем пару regional indicators (сами флаги рисуем вектором)
                    i += 2;
                    // Убираем пробел сразу после первого флага
                    if i < chars.len() && chars[i] == ' ' && out.is_empty() {
                        i += 1;
                    }
                    continue;
                }
            }
        }
        // Также убираем variation selector, если остался от emoji
        if c == '\u{fe0f}' || c == '\u{200d}' {
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }

    // Если в имени не было emoji-флага — аккуратно пробуем угадать по названию страны
    if flag.is_none() {
        flag = guess_country_from_name(name);
    }

    let cleaned = out.trim().replace("  ", " ");
    let final_name = if cleaned.is_empty() {
        name.trim().to_string()
    } else {
        cleaned
    };
    (flag, final_name)
}

fn ri_to_ascii(c: char) -> Option<u8> {
    let code = c as u32;
    if (0x1F1E6..=0x1F1FF).contains(&code) {
        Some((b'A') + (code - 0x1F1E6) as u8)
    } else {
        None
    }
}

fn guess_country_from_name(name: &str) -> Option<[u8; 2]> {
    let low = name.to_lowercase();
    let table: &[(&str, [u8; 2])] = &[
        ("россия", *b"RU"),
        ("moscow", *b"RU"),
        ("германия", *b"DE"),
        ("frankfurt", *b"DE"),
        ("нидерланды", *b"NL"),
        ("amsterdam", *b"NL"),
        ("польша", *b"PL"),
        ("warsaw", *b"PL"),
        ("швеция", *b"SE"),
        ("stockholm", *b"SE"),
        ("англия", *b"GB"),
        ("лондон", *b"GB"),
        ("сша", *b"US"),
        ("new-york", *b"US"),
        ("seattle", *b"US"),
        ("chicago", *b"US"),
        ("дания", *b"DK"),
        ("copenhagen", *b"DK"),
        ("литва", *b"LT"),
        ("канада", *b"CA"),
        ("toronto", *b"CA"),
        ("франция", *b"FR"),
        ("беларусь", *b"BY"),
        ("minsk", *b"BY"),
        ("испания", *b"ES"),
        ("madrid", *b"ES"),
        ("индия", *b"IN"),
        ("mumbai", *b"IN"),
        ("норвегия", *b"NO"),
        ("oslo", *b"NO"),
        ("казахстан", *b"KZ"),
        ("almaty", *b"KZ"),
        ("швейцария", *b"CH"),
        ("zurich", *b"CH"),
        ("турция", *b"TR"),
        ("istanbul", *b"TR"),
        ("италия", *b"IT"),
        ("rome", *b"IT"),
        ("бельгия", *b"BE"),
        ("brussels", *b"BE"),
        ("болгария", *b"BG"),
        ("sofia", *b"BG"),
        ("эстония", *b"EE"),
        ("tallinn", *b"EE"),
        ("латвия", *b"LV"),
        ("riga", *b"LV"),
        ("чехия", *b"CZ"),
        ("prague", *b"CZ"),
        ("румыния", *b"RO"),
        ("bucharest", *b"RO"),
        ("венгрия", *b"HU"),
        ("budapest", *b"HU"),
        ("словакия", *b"SK"),
        ("bratislava", *b"SK"),
        ("сингапур", *b"SG"),
        ("гонконг", *b"HK"),
        ("япония", *b"JP"),
        ("tokyo", *b"JP"),
        ("финляндия", *b"FI"),
        ("украина", *b"UA"),
        ("европа", *b"EU"),
    ];
    for &(kw, code) in table {
        if low.contains(kw) {
            return Some(code);
        }
    }
    None
}

/// Рисует чёткий векторный флаг страны (соотношение 3:2, скругление 2.5px, тихий контур).
pub fn draw_flag(painter: &Painter, rect: Rect, code: [u8; 2], border: Color32) {
    let r = CornerRadius::same(2);
    let c = |rgb: (u8, u8, u8)| Color32::from_rgb(rgb.0, rgb.1, rgb.2);

    let white = c((245, 245, 247));
    let red = c((214, 52, 58));
    let dark_red = c((178, 34, 42));
    let blue = c((32, 86, 178));
    let navy = c((18, 42, 108));
    let sky = c((74, 158, 224));
    let yellow = c((238, 198, 44));
    let green = c((34, 148, 78));
    let orange = c((235, 134, 38));
    let black = c((28, 28, 32));

    let h_stripes = |colors: &[Color32]| {
        let sh = rect.height() / colors.len() as f32;
        for (i, &col) in colors.iter().enumerate() {
            let sr = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + i as f32 * sh),
                Vec2::new(rect.width(), sh + 0.4),
            );
            painter.rect_filled(sr, CornerRadius::ZERO, col);
        }
    };

    let v_stripes = |colors: &[Color32]| {
        let sw = rect.width() / colors.len() as f32;
        for (i, &col) in colors.iter().enumerate() {
            let sr = Rect::from_min_size(
                Pos2::new(rect.left() + i as f32 * sw, rect.top()),
                Vec2::new(sw + 0.4, rect.height()),
            );
            painter.rect_filled(sr, CornerRadius::ZERO, col);
        }
    };

    let nordic_cross = |bg: Color32, cross: Color32, fimbriation: Option<Color32>| {
        painter.rect_filled(rect, r, bg);
        let vx = rect.left() + rect.width() * 0.32;
        let hy = rect.center().y;
        if let Some(f) = fimbriation {
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(vx, rect.center().y), Vec2::new(rect.height() * 0.30, rect.height())),
                CornerRadius::ZERO,
                f,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(rect.center().x, hy), Vec2::new(rect.width(), rect.height() * 0.30)),
                CornerRadius::ZERO,
                f,
            );
        }
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(vx, rect.center().y), Vec2::new(rect.height() * 0.17, rect.height())),
            CornerRadius::ZERO,
            cross,
        );
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(rect.center().x, hy), Vec2::new(rect.width(), rect.height() * 0.17)),
            CornerRadius::ZERO,
            cross,
        );
    };

    match &code {
        b"RU" => h_stripes(&[white, blue, red]),
        b"DE" => h_stripes(&[black, red, yellow]),
        b"NL" => h_stripes(&[red, white, blue]),
        b"PL" => h_stripes(&[white, red]),
        b"HU" => h_stripes(&[red, white, green]),
        b"BG" => h_stripes(&[white, green, red]),
        b"EE" => h_stripes(&[sky, black, white]),
        b"LT" => h_stripes(&[yellow, green, red]),
        b"LV" => {
            painter.rect_filled(rect, r, dark_red);
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.width(), rect.height() * 0.22)),
                CornerRadius::ZERO,
                white,
            );
        }
        b"AT" => h_stripes(&[red, white, red]),
        b"ES" => {
            h_stripes(&[red, yellow, yellow, red]);
        }
        b"UA" => h_stripes(&[blue, yellow]),
        b"IN" => h_stripes(&[orange, white, green]),
        b"BY" => {
            h_stripes(&[red, red, green]);
            painter.rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.18, rect.height())),
                CornerRadius::ZERO,
                white,
            );
        }
        b"FR" => v_stripes(&[blue, white, red]),
        b"IT" => v_stripes(&[green, white, red]),
        b"BE" => v_stripes(&[black, yellow, red]),
        b"RO" => v_stripes(&[navy, yellow, red]),
        b"IE" => v_stripes(&[green, white, orange]),
        b"CA" => {
            v_stripes(&[red, white, white, red]);
            painter.circle_filled(rect.center(), rect.height() * 0.20, red);
        }
        b"CH" => {
            painter.rect_filled(rect, r, red);
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.height() * 0.56, rect.height() * 0.18)),
                CornerRadius::ZERO,
                white,
            );
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.height() * 0.18, rect.height() * 0.56)),
                CornerRadius::ZERO,
                white,
            );
        }
        b"SE" => nordic_cross(blue, yellow, None),
        b"DK" => nordic_cross(red, white, None),
        b"FI" => nordic_cross(white, blue, None),
        b"NO" => nordic_cross(red, navy, Some(white)),
        b"GB" => {
            painter.rect_filled(rect, r, navy);
            let st_w = Stroke::new(rect.height() * 0.22, white);
            let st_r = Stroke::new(rect.height() * 0.11, red);
            painter.line_segment([rect.left_top(), rect.right_bottom()], st_w);
            painter.line_segment([rect.right_top(), rect.left_bottom()], st_w);
            painter.line_segment([rect.left_top(), rect.right_bottom()], st_r);
            painter.line_segment([rect.right_top(), rect.left_bottom()], st_r);
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.height() * 0.30, rect.height())),
                CornerRadius::ZERO,
                white,
            );
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.width(), rect.height() * 0.30)),
                CornerRadius::ZERO,
                white,
            );
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.height() * 0.17, rect.height())),
                CornerRadius::ZERO,
                red,
            );
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::new(rect.width(), rect.height() * 0.17)),
                CornerRadius::ZERO,
                red,
            );
        }
        b"US" => {
            h_stripes(&[red, white, red, white, red, white, red]);
            let canton = Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.45, rect.height() * 0.54));
            painter.rect_filled(canton, CornerRadius::ZERO, navy);
            for gx in 0..3 {
                for gy in 0..2 {
                    let px = canton.left() + canton.width() * (0.22 + gx as f32 * 0.28);
                    let py = canton.top() + canton.height() * (0.30 + gy as f32 * 0.40);
                    painter.circle_filled(Pos2::new(px, py), 0.75, white);
                }
            }
        }
        b"CZ" => {
            h_stripes(&[white, red]);
            let tri = vec![rect.left_top(), Pos2::new(rect.left() + rect.width() * 0.46, rect.center().y), rect.left_bottom()];
            painter.add(egui::Shape::convex_polygon(tri, blue, Stroke::NONE));
        }
        b"SK" => {
            h_stripes(&[white, blue, red]);
            let shield = Rect::from_center_size(
                Pos2::new(rect.left() + rect.width() * 0.28, rect.center().y),
                Vec2::new(rect.height() * 0.36, rect.height() * 0.46),
            );
            painter.rect_filled(shield, CornerRadius::same(1), red);
        }
        b"EU" => {
            painter.rect_filled(rect, r, navy);
            let cr = rect.height() * 0.28;
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                painter.circle_filled(
                    Pos2::new(rect.center().x + a.cos() * cr, rect.center().y + a.sin() * cr),
                    0.9,
                    yellow,
                );
            }
        }
        b"KZ" => {
            painter.rect_filled(rect, r, sky);
            painter.circle_filled(rect.center(), rect.height() * 0.22, yellow);
        }
        b"TR" => {
            painter.rect_filled(rect, r, red);
            let cx = rect.left() + rect.width() * 0.42;
            painter.circle_filled(Pos2::new(cx, rect.center().y), rect.height() * 0.26, white);
            painter.circle_filled(Pos2::new(cx + rect.height() * 0.10, rect.center().y), rect.height() * 0.21, red);
            painter.circle_filled(Pos2::new(cx + rect.height() * 0.32, rect.center().y), rect.height() * 0.08, white);
        }
        b"JP" => {
            painter.rect_filled(rect, r, white);
            painter.circle_filled(rect.center(), rect.height() * 0.28, red);
        }
        b"HK" => {
            painter.rect_filled(rect, r, red);
            painter.circle_filled(rect.center(), rect.height() * 0.22, white);
        }
        b"SG" => {
            h_stripes(&[red, white]);
            painter.circle_filled(
                Pos2::new(rect.left() + rect.width() * 0.24, rect.top() + rect.height() * 0.26),
                rect.height() * 0.16,
                white,
            );
            painter.circle_filled(
                Pos2::new(rect.left() + rect.width() * 0.29, rect.top() + rect.height() * 0.26),
                rect.height() * 0.13,
                red,
            );
        }
        _ => {
            painter.rect_filled(rect, r, Color32::from_rgb(56, 62, 74));
            let label = std::str::from_utf8(&code).unwrap_or("??");
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::monospace(7.5),
                white,
            );
        }
    }

    painter.rect_stroke(rect, r, Stroke::new(1.0_f32, border), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_regional_indicator_flags() {
        let (code, name) = split_flag_and_name("🇷🇺 Россия Moscow #4");
        assert_eq!(code, Some(*b"RU"));
        assert_eq!(name, "Россия Moscow #4");

        let (code2, name2) = split_flag_and_name("🇩🇪 Германия Frankfurt");
        assert_eq!(code2, Some(*b"DE"));
        assert_eq!(name2, "Германия Frankfurt");

        let (code3, name3) = split_flag_and_name("🇪🇺5G 🇳🇱 Обход белых списков #2");
        assert_eq!(code3, Some(*b"EU"));
        assert!(!name3.contains('🇪'));
    }
}
