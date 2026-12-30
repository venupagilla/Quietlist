use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Sense, Stroke, Ui};

use crate::core::Priority;

use super::theme::Palette;

/// Circular progress ring wrapping the iconic yellow list badge.
/// Sweeps from 12 o'clock based on `displayed_ratio` (`completed / total`).
pub fn progress_list_badge(
    ui: &mut Ui,
    palette: Palette,
    displayed_ratio: f32,
    tooltip: &str,
) -> egui::Response {
    let size = 38.0_f32;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let center = rect.center();
    let ring_r = size * 0.5 - 2.0;
    let disc_r = 14.0_f32;

    if response.hovered() {
        painter.circle_filled(
            center,
            ring_r + 2.0,
            Color32::from_rgba_unmultiplied(
                palette.badge_yellow.r(),
                palette.badge_yellow.g(),
                palette.badge_yellow.b(),
                36,
            ),
        );
    }

    // Thin 2.0px track ring around the badge.
    let track_color = if response.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 72)
    } else {
        palette.badge_track
    };
    painter.circle_stroke(center, ring_r, Stroke::new(2.0_f32, track_color));

    // Active yellow progress arc proportional to completed / total.
    let ratio = displayed_ratio.clamp(0.0, 1.0);
    if ratio > 0.005 {
        let arc_color = if ratio >= 0.999 {
            palette.accent_done
        } else {
            palette.badge_yellow
        };
        let segments = ((ratio * 44.0).ceil() as usize).max(6);
        let pts: Vec<egui::Pos2> = (0..=segments)
            .map(|i| {
                let a = -FRAC_PI_2 + (i as f32 / segments as f32) * ratio * TAU;
                pos2(center.x + ring_r * a.cos(), center.y + ring_r * a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(2.2_f32, arc_color)));
    }

    // Inner yellow list disc.
    painter.circle_filled(
        center,
        if response.is_pointer_button_down_on() {
            disc_r - 0.8
        } else {
            disc_r
        },
        palette.badge_yellow,
    );
    let g = palette.badge_glyph;
    for dy in [-4.4_f32, 0.0, 4.4] {
        painter.circle_filled(pos2(center.x - 5.6, center.y + dy), 1.25, g);
        painter.line_segment(
            [
                pos2(center.x - 2.5, center.y + dy),
                pos2(center.x + 6.0, center.y + dy),
            ],
            Stroke::new(1.85_f32, g),
        );
    }

    response.on_hover_text(tooltip)
}

/// Compact 17px circular checkbox with a crisp 1.5px stroke.
pub fn circular_checkbox(
    ui: &mut Ui,
    palette: Palette,
    fill_t: f32,
    alpha_mul: f32,
) -> egui::Response {
    let size = 18.0_f32;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let painter = ui.painter();
    let center = rect.center();
    let radius = 7.4_f32;
    let t = fill_t.clamp(0.0, 1.0);
    let a = alpha_mul.clamp(0.0, 1.0);

    let idle_ring = if response.hovered() {
        palette.accent_done
    } else {
        palette.checkbox_idle
    };

    if t < 0.99 && response.hovered() {
        painter.circle_filled(center, radius, palette.surface_hover);
    }

    let ring_color = Color32::from_rgba_unmultiplied(
        lerp_u8(idle_ring.r(), palette.accent_done.r(), t),
        lerp_u8(idle_ring.g(), palette.accent_done.g(), t),
        lerp_u8(idle_ring.b(), palette.accent_done.b(), t),
        (lerp_u8(idle_ring.a(), 255, t) as f32 * a).round() as u8,
    );
    painter.circle_stroke(center, radius, Stroke::new(1.5_f32, ring_color));

    if t > 0.04 {
        let check_color = Color32::from_rgba_unmultiplied(
            palette.accent_done.r(),
            palette.accent_done.g(),
            palette.accent_done.b(),
            (t * 255.0 * a).round() as u8,
        );
        let p1 = pos2(center.x - 3.1, center.y + 0.1);
        let p2 = pos2(center.x - 0.8, center.y + 2.5);
        let p3 = pos2(center.x + 3.4, center.y - 2.2);
        painter.add(egui::Shape::line(
            vec![p1, p2, p3],
            Stroke::new(1.65_f32, check_color),
        ));
    }

    response
}

/// Small 5-6px vertical pagination indicator dots tucked cleanly on the right edge.
pub fn page_dots(
    ui: &mut Ui,
    palette: Palette,
    current_page: usize,
    total_pages: usize,
) -> Option<usize> {
    let mut clicked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let count = total_pages.max(1).min(5);
        for page in 0..count {
            let is_active = page == current_page.min(count.saturating_sub(1));
            let (rect, resp) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::click());
            let c = rect.center();
            if is_active {
                ui.painter().circle_filled(c, 2.75, palette.text_primary);
            } else {
                let col = if resp.hovered() {
                    palette.text_primary
                } else {
                    palette.dot_inactive
                };
                ui.painter().circle_stroke(c, 2.6, Stroke::new(1.1_f32, col));
            }
            if resp.clicked() && !is_active {
                clicked = Some(page);
            }
        }
    });
    clicked
}

/// Subtle `+` icon button shown on hover in the top-right corner of the card.
pub fn add_circle_button_at(
    ui: &mut Ui,
    rect: egui::Rect,
    palette: Palette,
    id: egui::Id,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.circle_filled(rect.center(), 9.0, palette.surface_hover);
    }
    let color = if response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    let c = rect.center();
    let d = 3.8_f32;
    painter.line_segment(
        [pos2(c.x - d, c.y), pos2(c.x + d, c.y)],
        Stroke::new(1.4_f32, color),
    );
    painter.line_segment(
        [pos2(c.x, c.y - d), pos2(c.x, c.y + d)],
        Stroke::new(1.4_f32, color),
    );
    response.on_hover_text("New task (Ctrl+Alt+Space or N)")
}

/// Subtle 6-dot drag grip painted in a floating margin rect so checkboxes stay razor-aligned.
pub fn drag_handle_at(
    ui: &mut Ui,
    rect: egui::Rect,
    palette: Palette,
    id: egui::Id,
    visible: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::drag());
    if visible {
        let c = rect.center();
        let color = if response.hovered() || response.dragged() {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        for row in [-3.4_f32, 0.0, 3.4] {
            for col in [-1.4_f32, 1.4] {
                ui.painter()
                    .circle_filled(pos2(c.x + col, c.y + row), 0.85, color);
            }
        }
    }
    response.on_hover_text("Drag to reorder")
}

/// Vector right-arrow submit button (avoids missing Unicode glyphs in system fonts).
pub fn submit_arrow_button(ui: &mut Ui, palette: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.circle_filled(rect.center(), 8.5, palette.surface_hover);
    }
    let color = if response.hovered() {
        palette.accent_done
    } else {
        Color32::from_rgba_unmultiplied(
            palette.accent_done.r(),
            palette.accent_done.g(),
            palette.accent_done.b(),
            215,
        )
    };
    let c = rect.center();
    painter.line_segment(
        [pos2(c.x - 4.2, c.y), pos2(c.x + 4.0, c.y)],
        Stroke::new(1.6_f32, color),
    );
    painter.line_segment(
        [pos2(c.x + 0.8, c.y - 3.3), pos2(c.x + 4.2, c.y)],
        Stroke::new(1.6_f32, color),
    );
    painter.line_segment(
        [pos2(c.x + 0.8, c.y + 3.3), pos2(c.x + 4.2, c.y)],
        Stroke::new(1.6_f32, color),
    );
    response.on_hover_text("Add task (Enter)")
}

/// Compact delete-on-hover `×` icon button.
pub fn delete_icon_button(ui: &mut Ui, palette: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 107, 107, 42),
        );
    }
    let color = if response.hovered() {
        palette.danger
    } else {
        palette.text_secondary
    };
    let c = rect.center();
    let d = 3.2_f32;
    painter.line_segment(
        [pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)],
        Stroke::new(1.3_f32, color),
    );
    painter.line_segment(
        [pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)],
        Stroke::new(1.3_f32, color),
    );
    response.on_hover_text("Delete task")
}

/// Priority flag toggle button inside the quick-add input bar.
pub fn priority_flag_button(ui: &mut Ui, palette: Palette, priority: Priority) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(5), palette.surface_hover);
    }
    let color = Palette::priority_color(priority).unwrap_or(palette.text_secondary);
    let c = rect.center();
    let pole_x = c.x - 2.8;
    painter.line_segment(
        [pos2(pole_x, c.y + 4.4), pos2(pole_x, c.y - 4.4)],
        Stroke::new(1.3_f32, color),
    );
    let flag_pts = vec![
        pos2(pole_x, c.y - 4.2),
        pos2(pole_x + 6.4, c.y - 1.9),
        pos2(pole_x, c.y + 0.6),
    ];
    if priority == Priority::None {
        painter.add(egui::Shape::closed_line(flag_pts, Stroke::new(1.1_f32, color)));
    } else {
        painter.add(egui::Shape::convex_polygon(flag_pts, color, Stroke::NONE));
    }
    response.on_hover_text(format!(
        "Priority: {} (click to cycle, or type !high / !med / !low)",
        priority.label()
    ))
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let v = a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0);
    v.round().clamp(0.0, 255.0) as u8
}
