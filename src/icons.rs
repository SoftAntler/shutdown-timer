use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Power,
    Restart,
    Sleep,
    Hibernate,
    Clock,
    Schedule,
    Download,
    Shield,
    Tray,
    Play,
    Stop,
    Alert,
    Check,
}

pub fn draw_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let center = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let stroke_w = (r * 0.22).clamp(1.4, 2.6);
    let stroke = Stroke::new(stroke_w, color);

    match kind {
        IconKind::Power => {
            draw_arc(painter, center, r * 0.88, -FRAC_PI_2 + 0.58, -FRAC_PI_2 + TAU - 0.58, 28, stroke);
            painter.line_segment(
                [Pos2::new(center.x, center.y - r * 1.02), Pos2::new(center.x, center.y - r * 0.08)],
                stroke,
            );
        }
        IconKind::Restart => {
            let ar = r * 0.84;
            let start = 0.45;
            let end = TAU - 0.65;
            draw_arc(painter, center, ar, start, end, 32, stroke);
            let tip = Pos2::new(center.x + ar * end.cos(), center.y + ar * end.sin());
            let back = Vec2::new(end.sin(), -end.cos());
            let head = r * 0.44;
            let wing_a = rotate_vec(back, 0.72) * head;
            let wing_b = rotate_vec(back, -0.58) * head;
            painter.line_segment([tip, tip + wing_a], stroke);
            painter.line_segment([tip, tip + wing_b], stroke);
        }
        IconKind::Sleep => {
            let outer_r = r * 0.90;
            let offset = Vec2::new(r * 0.46, -r * 0.36);
            let inner_center = center + offset;
            let inner_r = r * 0.76;
            let d = offset.length();
            let a = (outer_r * outer_r - inner_r * inner_r + d * d) / (2.0 * d);
            let h = (outer_r * outer_r - a * a).max(0.0).sqrt();
            let u = offset / d;
            let perp = Vec2::new(-u.y, u.x);
            let mid = center + u * a;
            let p1 = mid + perp * h;
            let p2 = mid - perp * h;

            let o_start = (p1.y - center.y).atan2(p1.x - center.x);
            let mut o_end = (p2.y - center.y).atan2(p2.x - center.x);
            if o_end <= o_start {
                o_end += TAU;
            }

            let i_start = (p2.y - inner_center.y).atan2(p2.x - inner_center.x);
            let mut i_end = (p1.y - inner_center.y).atan2(p1.x - inner_center.x);
            if i_end >= i_start {
                i_end -= TAU;
            }
            if (i_start - i_end) > PI {
                i_end += TAU;
            }

            let mut pts = Vec::with_capacity(34);
            for i in 0..=20 {
                let t = i as f32 / 20.0;
                let ang = o_start + (o_end - o_start) * t;
                pts.push(Pos2::new(center.x + outer_r * ang.cos(), center.y + outer_r * ang.sin()));
            }
            for i in 1..14 {
                let t = i as f32 / 14.0;
                let ang = i_start + (i_end - i_start) * t;
                pts.push(Pos2::new(
                    inner_center.x + inner_r * ang.cos(),
                    inner_center.y + inner_r * ang.sin(),
                ));
            }
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Hibernate => {
            for i in 0..3 {
                let angle = i as f32 * (PI / 3.0);
                let dir = Vec2::new(angle.cos(), angle.sin());
                let p1 = center - dir * (r * 0.95);
                let p2 = center + dir * (r * 0.95);
                painter.line_segment([p1, p2], stroke);
                let perp = Vec2::new(-dir.y, dir.x);
                for sign in [-1.0_f32, 1.0_f32] {
                    let base = center + dir * (sign * r * 0.56);
                    let tip_a = center + dir * (sign * r * 0.85) + perp * (r * 0.26);
                    let tip_b = center + dir * (sign * r * 0.85) - perp * (r * 0.26);
                    painter.line_segment([base, tip_a], Stroke::new(stroke_w * 0.82, color));
                    painter.line_segment([base, tip_b], Stroke::new(stroke_w * 0.82, color));
                }
            }
        }
        IconKind::Clock => {
            painter.circle_stroke(center, r * 0.92, stroke);
            painter.line_segment([center, Pos2::new(center.x, center.y - r * 0.52)], stroke);
            painter.line_segment([center, Pos2::new(center.x + r * 0.42, center.y + r * 0.12)], stroke);
        }
        IconKind::Schedule => {
            let box_rect = Rect::from_center_size(
                Pos2::new(center.x, center.y + r * 0.08),
                Vec2::new(r * 1.78, r * 1.56),
            );
            painter.rect_stroke(box_rect, r * 0.28, stroke, egui::StrokeKind::Middle);
            let bar_y = box_rect.top() + r * 0.48;
            painter.line_segment(
                [Pos2::new(box_rect.left(), bar_y), Pos2::new(box_rect.right(), bar_y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x - r * 0.42, box_rect.top() - r * 0.26), Pos2::new(center.x - r * 0.42, box_rect.top() + r * 0.16)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x + r * 0.42, box_rect.top() - r * 0.26), Pos2::new(center.x + r * 0.42, box_rect.top() + r * 0.16)],
                stroke,
            );
            painter.circle_filled(Pos2::new(center.x, center.y + r * 0.34), r * 0.18, color);
        }
        IconKind::Download => {
            painter.line_segment(
                [Pos2::new(center.x, center.y - r * 0.9), Pos2::new(center.x, center.y + r * 0.35)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x - r * 0.45, center.y - r * 0.05), Pos2::new(center.x, center.y + r * 0.4)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x + r * 0.45, center.y - r * 0.05), Pos2::new(center.x, center.y + r * 0.4)],
                stroke,
            );
            let y = center.y + r * 0.82;
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x - r * 0.85, y - r * 0.3),
                    Pos2::new(center.x - r * 0.85, y),
                    Pos2::new(center.x + r * 0.85, y),
                    Pos2::new(center.x + r * 0.85, y - r * 0.3),
                ],
                stroke,
            ));
        }
        IconKind::Shield => {
            let pts = vec![
                Pos2::new(center.x, center.y - r * 0.95),
                Pos2::new(center.x + r * 0.78, center.y - r * 0.58),
                Pos2::new(center.x + r * 0.72, center.y + r * 0.15),
                Pos2::new(center.x, center.y + r * 0.96),
                Pos2::new(center.x - r * 0.72, center.y + r * 0.15),
                Pos2::new(center.x - r * 0.78, center.y - r * 0.58),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Tray => {
            let box_rect = Rect::from_center_size(center, Vec2::new(r * 1.8, r * 1.55));
            painter.rect_stroke(box_rect, r * 0.25, stroke, egui::StrokeKind::Middle);
            let line_y = box_rect.bottom() - r * 0.42;
            painter.line_segment(
                [Pos2::new(box_rect.left() + r * 0.25, line_y), Pos2::new(box_rect.right() - r * 0.25, line_y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x, box_rect.top() + r * 0.25), Pos2::new(center.x, line_y - r * 0.22)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x - r * 0.3, line_y - r * 0.5), Pos2::new(center.x, line_y - r * 0.2)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x + r * 0.3, line_y - r * 0.5), Pos2::new(center.x, line_y - r * 0.2)],
                stroke,
            );
        }
        IconKind::Play => {
            let pts = vec![
                Pos2::new(center.x - r * 0.52, center.y - r * 0.72),
                Pos2::new(center.x + r * 0.78, center.y),
                Pos2::new(center.x - r * 0.52, center.y + r * 0.72),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Stop => {
            let sq = Rect::from_center_size(center, Vec2::splat(r * 1.25));
            painter.rect_filled(sq, r * 0.22, color);
        }
        IconKind::Alert => {
            let pts = vec![
                Pos2::new(center.x, center.y - r * 0.9),
                Pos2::new(center.x + r * 0.92, center.y + r * 0.78),
                Pos2::new(center.x - r * 0.92, center.y + r * 0.78),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.line_segment(
                [Pos2::new(center.x, center.y - r * 0.26), Pos2::new(center.x, center.y + r * 0.26)],
                stroke,
            );
            painter.circle_filled(Pos2::new(center.x, center.y + r * 0.52), stroke_w * 0.55, color);
        }
        IconKind::Check => {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(center.x - r * 0.7, center.y + r * 0.05),
                    Pos2::new(center.x - r * 0.15, center.y + r * 0.58),
                    Pos2::new(center.x + r * 0.76, center.y - r * 0.52),
                ],
                stroke,
            ));
        }
    }
}

pub fn draw_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    segments: usize,
    stroke: Stroke,
) {
    let segs = segments.max(4);
    let mut points = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let angle = start_angle + (end_angle - start_angle) * t;
        points.push(Pos2::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }
    painter.add(egui::Shape::line(points, stroke));
}

fn rotate_vec(v: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}
