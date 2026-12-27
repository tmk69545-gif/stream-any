use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

/// Crisp vector icons drawn directly via egui::Painter so Linux and Windows render identically
/// with zero missing-glyph boxes or font fallback tofu.
#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Home,
    Search,
    Library,
    Downloads,
    Settings,
    Extensions,
    Play,
    Pause,
    Back,
    Close,
    Heart,
    Plus,
    Check,
    ChevronRight,
    External,
    Refresh,
    Palette,
    Sliders,
    Info,
    Volume,
    VolumeMute,
    Fullscreen,
    Bolt,
    Folder,
    Trash,
    User,
    Tv,
    Film,
    Star,
}

pub fn draw_icon(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32, filled: bool) {
    let s = size * 0.5;
    let sw = (size * 0.09).clamp(1.25, 2.4);
    let st = Stroke::new(sw, color);
    let p = |x: f32, y: f32| Pos2::new(center.x + x * s, center.y + y * s);

    match icon {
        Icon::Home => {
            let roof = [p(-0.88, -0.05), p(0.0, -0.82), p(0.88, -0.05)];
            let body = [
                p(-0.62, -0.10),
                p(-0.62, 0.78),
                p(-0.20, 0.78),
                p(-0.20, 0.25),
                p(0.20, 0.25),
                p(0.20, 0.78),
                p(0.62, 0.78),
                p(0.62, -0.10),
            ];
            if filled {
                let house = vec![
                    p(0.0, -0.82),
                    p(0.82, -0.06),
                    p(0.62, -0.06),
                    p(0.62, 0.78),
                    p(-0.62, 0.78),
                    p(-0.62, -0.06),
                    p(-0.82, -0.06),
                ];
                painter.add(egui::Shape::convex_polygon(house, color, Stroke::NONE));
                painter.rect_filled(
                    Rect::from_min_max(p(-0.20, 0.22), p(0.20, 0.80)),
                    egui::CornerRadius::same(1),
                    Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                );
            } else {
                painter.line(roof.to_vec(), st);
                painter.line(body.to_vec(), st);
            }
        }
        Icon::Search => {
            let c = p(-0.14, -0.14);
            painter.circle_stroke(c, s * 0.56, Stroke::new(if filled { sw * 1.25 } else { sw }, color));
            painter.line_segment([p(0.26, 0.26), p(0.78, 0.78)], Stroke::new(if filled { sw * 1.3 } else { sw }, color));
        }
        Icon::Library => {
            if filled {
                painter.add(egui::Shape::convex_polygon(
                    vec![p(-0.56, -0.80), p(0.0, -0.80), p(0.0, 0.36), p(-0.56, 0.80)],
                    color,
                    Stroke::NONE,
                ));
                painter.add(egui::Shape::convex_polygon(
                    vec![p(0.0, -0.80), p(0.56, -0.80), p(0.56, 0.80), p(0.0, 0.36)],
                    color,
                    Stroke::NONE,
                ));
            } else {
                painter.line(
                    vec![
                        p(-0.56, -0.80),
                        p(0.56, -0.80),
                        p(0.56, 0.80),
                        p(0.0, 0.36),
                        p(-0.56, 0.80),
                        p(-0.56, -0.80),
                    ],
                    st,
                );
            }
        }
        Icon::Downloads => {
            let lw = if filled { sw * 1.25 } else { sw };
            let s2 = Stroke::new(lw, color);
            painter.line_segment([p(0.0, -0.78), p(0.0, 0.30)], s2);
            painter.line(vec![p(-0.46, -0.10), p(0.0, 0.36), p(0.46, -0.10)], s2);
            painter.line(vec![p(-0.74, 0.36), p(-0.74, 0.72), p(0.74, 0.72), p(0.74, 0.36)], s2);
        }
        Icon::Settings => {
            let r_outer = s * 0.68;
            let r_inner = s * 0.28;
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let a0 = p(a.cos() * 0.56, a.sin() * 0.56);
                let a1 = p(a.cos() * 0.90, a.sin() * 0.90);
                painter.line_segment([a0, a1], Stroke::new(sw * 1.35, color));
            }
            if filled {
                painter.circle_filled(center, r_outer, color);
                painter.circle_filled(center, r_inner * 1.15, Color32::from_rgba_unmultiplied(0, 0, 0, 140));
            } else {
                painter.circle_stroke(center, r_outer * 0.9, st);
                painter.circle_stroke(center, r_inner, st);
            }
        }
        Icon::Extensions => {
            let r = Rect::from_min_max(p(-0.68, -0.68), p(0.68, 0.68));
            let gap = s * 0.14;
            let hw = (r.width() - gap) * 0.5;
            let hh = (r.height() - gap) * 0.5;
            let boxes = [
                Rect::from_min_size(r.min, Vec2::new(hw, hh)),
                Rect::from_min_size(Pos2::new(r.min.x + hw + gap, r.min.y), Vec2::new(hw, hh)),
                Rect::from_min_size(Pos2::new(r.min.x, r.min.y + hh + gap), Vec2::new(hw, hh)),
                Rect::from_min_size(Pos2::new(r.min.x + hw + gap, r.min.y + hh + gap), Vec2::new(hw, hh)),
            ];
            for (i, b) in boxes.into_iter().enumerate() {
                if filled || i == 3 {
                    painter.rect_filled(b, egui::CornerRadius::same(2), color);
                } else {
                    painter.rect_stroke(b, egui::CornerRadius::same(2), st, egui::StrokeKind::Inside);
                }
            }
        }
        Icon::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.46, -0.74), p(0.76, 0.0), p(-0.46, 0.74)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(
                Rect::from_min_max(p(-0.56, -0.72), p(-0.16, 0.72)),
                egui::CornerRadius::same(2),
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.16, -0.72), p(0.56, 0.72)),
                egui::CornerRadius::same(2),
                color,
            );
        }
        Icon::Back => {
            painter.line(vec![p(0.30, -0.68), p(-0.38, 0.0), p(0.30, 0.68)], st);
        }
        Icon::Close => {
            painter.line_segment([p(-0.56, -0.56), p(0.56, 0.56)], st);
            painter.line_segment([p(0.56, -0.56), p(-0.56, 0.56)], st);
        }
        Icon::Heart => {
            let l = p(-0.34, -0.22);
            let r = p(0.34, -0.22);
            painter.circle_filled(l, s * 0.42, color);
            painter.circle_filled(r, s * 0.42, color);
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.71, -0.02), p(0.71, -0.02), p(0.0, 0.78)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Plus => {
            painter.line_segment([p(-0.68, 0.0), p(0.68, 0.0)], st);
            painter.line_segment([p(0.0, -0.68), p(0.0, 0.68)], st);
        }
        Icon::Check => {
            painter.line(vec![p(-0.68, 0.04), p(-0.16, 0.56), p(0.72, -0.52)], Stroke::new(sw * 1.15, color));
        }
        Icon::ChevronRight => {
            painter.line(vec![p(-0.24, -0.56), p(0.36, 0.0), p(-0.24, 0.56)], st);
        }
        Icon::External => {
            painter.line(vec![p(-0.10, -0.66), p(-0.70, -0.66), p(-0.70, 0.70), p(0.66, 0.70), p(0.66, 0.10)], st);
            painter.line_segment([p(-0.08, 0.08), p(0.72, -0.72)], st);
            painter.line(vec![p(0.22, -0.72), p(0.72, -0.72), p(0.72, -0.22)], st);
        }
        Icon::Refresh => {
            let steps = 20;
            let pts: Vec<Pos2> = (0..=steps)
                .map(|i| {
                    let a = -0.3 + (i as f32 / steps as f32) * 5.2;
                    p(a.cos() * 0.68, a.sin() * 0.68)
                })
                .collect();
            painter.line(pts, st);
            painter.line(vec![p(0.36, -0.44), p(0.72, -0.20), p(0.46, 0.14)], st);
        }
        Icon::Palette => {
            painter.circle_stroke(center, s * 0.74, st);
            painter.circle_filled(p(-0.28, -0.24), s * 0.16, color);
            painter.circle_filled(p(0.16, -0.30), s * 0.16, color);
            painter.circle_filled(p(0.32, 0.10), s * 0.16, color);
            painter.circle_filled(p(-0.14, 0.30), s * 0.16, color);
        }
        Icon::Sliders => {
            for (y, knob) in [(-0.52, -0.22), (0.0, 0.32), (0.52, -0.10)] {
                painter.line_segment([p(-0.78, y), p(0.78, y)], st);
                painter.circle_filled(p(knob, y), s * 0.22, color);
            }
        }
        Icon::Info => {
            painter.circle_stroke(center, s * 0.74, st);
            painter.circle_filled(p(0.0, -0.36), s * 0.12, color);
            painter.line_segment([p(0.0, -0.06), p(0.0, 0.44)], st);
        }
        Icon::Volume => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.74, -0.28), p(-0.34, -0.28), p(0.12, -0.68), p(0.12, 0.68), p(-0.34, 0.28), p(-0.74, 0.28)],
                color,
                Stroke::NONE,
            ));
            painter.line_segment([p(0.40, -0.28), p(0.46, 0.0)], st);
            painter.line_segment([p(0.46, 0.0), p(0.40, 0.28)], st);
            painter.line_segment([p(0.68, -0.52), p(0.78, 0.0)], st);
            painter.line_segment([p(0.78, 0.0), p(0.68, 0.52)], st);
        }
        Icon::VolumeMute => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.74, -0.28), p(-0.34, -0.28), p(0.12, -0.68), p(0.12, 0.68), p(-0.34, 0.28), p(-0.74, 0.28)],
                color,
                Stroke::NONE,
            ));
            painter.line_segment([p(0.36, -0.28), p(0.80, 0.28)], st);
            painter.line_segment([p(0.80, -0.28), p(0.36, 0.28)], st);
        }
        Icon::Fullscreen => {
            painter.line(vec![p(-0.72, -0.28), p(-0.72, -0.72), p(-0.28, -0.72)], st);
            painter.line(vec![p(0.28, -0.72), p(0.72, -0.72), p(0.72, -0.28)], st);
            painter.line(vec![p(0.72, 0.28), p(0.72, 0.72), p(0.28, 0.72)], st);
            painter.line(vec![p(-0.28, 0.72), p(-0.72, 0.72), p(-0.72, 0.28)], st);
        }
        Icon::Bolt => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(0.12, -0.82), p(-0.46, 0.12), p(0.08, 0.12)],
                color,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.08, -0.12), p(0.46, -0.12), p(-0.12, 0.82)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Folder => {
            painter.line(
                vec![
                    p(-0.78, -0.58),
                    p(-0.16, -0.58),
                    p(0.04, -0.34),
                    p(0.78, -0.34),
                    p(0.78, 0.62),
                    p(-0.78, 0.62),
                    p(-0.78, -0.58),
                ],
                st,
            );
        }
        Icon::Trash => {
            painter.line_segment([p(-0.68, -0.44), p(0.68, -0.44)], st);
            painter.line_segment([p(-0.24, -0.70), p(0.24, -0.70)], st);
            painter.line(vec![p(-0.50, -0.44), p(-0.42, 0.70), p(0.42, 0.70), p(0.50, -0.44)], st);
        }
        Icon::User => {
            painter.circle_stroke(p(0.0, -0.34), s * 0.34, st);
            painter.line(
                vec![p(-0.64, 0.68), p(-0.44, 0.24), p(0.0, 0.12), p(0.44, 0.24), p(0.64, 0.68)],
                st,
            );
        }
        Icon::Tv => {
            painter.rect_stroke(Rect::from_min_max(p(-0.80, -0.52), p(0.80, 0.44)), egui::CornerRadius::same(2), st, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.34, 0.70), p(0.34, 0.70)], st);
            painter.line_segment([p(0.0, 0.44), p(0.0, 0.70)], st);
        }
        Icon::Film => {
            painter.rect_stroke(Rect::from_min_max(p(-0.76, -0.62), p(0.76, 0.62)), egui::CornerRadius::same(2), st, egui::StrokeKind::Inside);
            painter.line_segment([p(-0.76, -0.18), p(0.76, -0.18)], st);
            painter.line_segment([p(-0.26, -0.62), p(-0.08, -0.18)], st);
            painter.line_segment([p(0.24, -0.62), p(0.42, -0.18)], st);
        }
        Icon::Star => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let angle = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 0.86 } else { 0.36 };
                pts.push(p(angle.cos() * r, angle.sin() * r));
            }
            if filled {
                // Draw 5 triangles from center to avoid concave polygon issues
                for i in 0..10 {
                    let next = (i + 1) % 10;
                    painter.add(egui::Shape::convex_polygon(
                        vec![center, pts[i], pts[next]],
                        color,
                        Stroke::NONE,
                    ));
                }
            } else {
                pts.push(pts[0]);
                painter.line(pts, st);
            }
        }
    }
}

pub fn icon_widget(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32, filled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw_icon(ui.painter(), rect.center(), size, icon, color, filled);
    resp
}
