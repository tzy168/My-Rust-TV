use crate::drawing::ToolKind;
use egui::{
    Align2, Color32, FontId, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, Ui, Vec2,
    Visuals,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }

    pub fn next_label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "白天",
            ThemeMode::Light => "夜晚",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CandleStyle {
    #[default]
    Solid,
    Hollow,
}

impl CandleStyle {
    pub fn toggle(self) -> Self {
        match self {
            CandleStyle::Solid => CandleStyle::Hollow,
            CandleStyle::Hollow => CandleStyle::Solid,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub plot_bg: Color32,
    pub panel_bg: Color32,
    pub surface_bg: Color32,
    pub hover_bg: Color32,
    pub active_fill: Color32,
    pub active_text: Color32,
    pub border: Color32,
    pub grid: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub bull: Color32,
    pub bear: Color32,
    pub crosshair: Color32,
    pub crosshair_badge_bg: Color32,
    pub crosshair_badge_fg: Color32,
    pub hud_bg: Color32,
    pub watermark: Color32,
    pub position_entry_line: Color32,
    pub position_label_bg: Color32,
    pub position_label_fg: Color32,
    pub magnet_ring: Color32,
    pub handle_fill: Color32,
    pub handle_stroke: Color32,
}

impl ThemePalette {
    pub fn dark() -> Self {
        Self {
            plot_bg: Color32::from_rgb(14, 17, 23),
            panel_bg: Color32::from_rgb(19, 23, 34),
            surface_bg: Color32::from_rgb(26, 31, 46),
            hover_bg: Color32::from_rgb(35, 42, 59),
            active_fill: Color32::from_rgba_unmultiplied(41, 98, 255, 48),
            active_text: Color32::from_rgb(96, 165, 250),
            border: Color32::from_rgb(31, 37, 51),
            grid: Color32::from_rgb(23, 28, 40),
            text_primary: Color32::from_rgb(230, 234, 242),
            text_secondary: Color32::from_rgb(139, 148, 167),
            text_muted: Color32::from_rgb(93, 102, 122),
            bull: Color32::from_rgb(14, 203, 129),
            bear: Color32::from_rgb(246, 70, 93),
            crosshair: Color32::from_rgba_unmultiplied(148, 163, 184, 115),
            crosshair_badge_bg: Color32::from_rgb(43, 51, 72),
            crosshair_badge_fg: Color32::from_rgb(241, 245, 249),
            hud_bg: Color32::from_rgba_unmultiplied(19, 23, 34, 208),
            watermark: Color32::from_rgba_unmultiplied(255, 255, 255, 9),
            position_entry_line: Color32::from_rgb(148, 163, 184),
            position_label_bg: Color32::from_rgba_unmultiplied(14, 17, 23, 215),
            position_label_fg: Color32::from_rgb(241, 245, 249),
            magnet_ring: Color32::from_rgb(34, 211, 238),
            handle_fill: Color32::WHITE,
            handle_stroke: Color32::from_rgb(41, 98, 255),
        }
    }

    pub fn light() -> Self {
        Self {
            plot_bg: Color32::WHITE,
            panel_bg: Color32::from_rgb(248, 250, 252),
            surface_bg: Color32::from_rgb(241, 245, 249),
            hover_bg: Color32::from_rgb(226, 232, 240),
            active_fill: Color32::from_rgba_unmultiplied(37, 99, 235, 32),
            active_text: Color32::from_rgb(37, 99, 235),
            border: Color32::from_rgb(226, 232, 240),
            grid: Color32::from_rgb(241, 245, 249),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_secondary: Color32::from_rgb(71, 85, 105),
            text_muted: Color32::from_rgb(148, 163, 184),
            bull: Color32::from_rgb(8, 153, 129),
            bear: Color32::from_rgb(229, 57, 53),
            crosshair: Color32::from_rgba_unmultiplied(71, 85, 105, 115),
            crosshair_badge_bg: Color32::from_rgb(30, 41, 59),
            crosshair_badge_fg: Color32::WHITE,
            hud_bg: Color32::from_rgba_unmultiplied(248, 250, 252, 228),
            watermark: Color32::from_rgba_unmultiplied(15, 23, 42, 10),
            position_entry_line: Color32::from_rgb(71, 85, 105),
            position_label_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 232),
            position_label_fg: Color32::from_rgb(15, 23, 42),
            magnet_ring: Color32::from_rgb(2, 132, 199),
            handle_fill: Color32::WHITE,
            handle_stroke: Color32::from_rgb(37, 99, 235),
        }
    }

    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }
}

pub fn contrast_fg(bg: Color32) -> Color32 {
    let luma = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if luma > 155.0 {
        Color32::from_rgb(15, 23, 42)
    } else {
        Color32::WHITE
    }
}

pub fn apply_egui_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = ThemePalette::from_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    visuals.panel_fill = p.panel_bg;
    visuals.window_fill = p.panel_bg;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_rounding = Rounding::same(8.0);
    visuals.extreme_bg_color = p.surface_bg;
    visuals.selection.bg_fill = p.active_fill;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.active_text);

    visuals.widgets.noninteractive.bg_fill = p.panel_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = p.surface_bg;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = p.hover_bg;
    visuals.widgets.hovered.weak_bg_fill = p.hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);

    visuals.widgets.active.bg_fill = p.active_fill;
    visuals.widgets.active.weak_bg_fill = p.active_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.active_text);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.active_text);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn pill_button(ui: &mut Ui, label: &str, selected: bool, p: &ThemePalette) -> Response {
    let font = FontId::proportional(12.0);
    let text_color = if selected {
        p.active_text
    } else {
        p.text_secondary
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), text_color);
    let desired = Vec2::new(galley.size().x + 14.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let bg = if selected {
            p.active_fill
        } else if resp.hovered() {
            p.hover_bg
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
        }
        if selected {
            ui.painter().rect_stroke(
                rect,
                Rounding::same(6.0),
                Stroke::new(1.0_f32, p.active_text.linear_multiply(0.5)),
            );
        }
        let fg = if selected {
            p.active_text
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    }
    resp
}

pub fn toolbar_divider(ui: &mut Ui, p: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, 26.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let x = rect.center().x;
        let cy = rect.center().y;
        ui.painter().line_segment(
            [Pos2::new(x, cy - 8.0), Pos2::new(x, cy + 8.0)],
            Stroke::new(1.0_f32, p.border),
        );
    }
}

pub fn rail_icon_button(
    ui: &mut Ui,
    selected: bool,
    enabled: bool,
    tooltip: &str,
    p: &ThemePalette,
    draw_icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 34.0), sense);
    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if selected {
            p.active_fill
        } else if resp.hovered() {
            p.hover_bg
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, Rounding::same(7.0), bg);
        }
        if selected && enabled {
            ui.painter().rect_stroke(
                rect,
                Rounding::same(7.0),
                Stroke::new(1.0_f32, p.active_text.linear_multiply(0.55)),
            );
        }
        let fg = if !enabled {
            p.text_muted
        } else if selected {
            p.active_text
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        draw_icon(ui.painter(), icon_rect, fg);
    }
    resp.on_hover_text(tooltip)
}

pub fn draw_tool_icon(painter: &egui::Painter, r: Rect, fg: Color32, tool: ToolKind, p: &ThemePalette) {
    let s = Stroke::new(1.4_f32, fg);
    match tool {
        ToolKind::Cursor => {
            let c = r.center();
            painter.line_segment([Pos2::new(r.left() + 1.0, c.y), Pos2::new(r.right() - 1.0, c.y)], s);
            painter.line_segment([Pos2::new(c.x, r.top() + 1.0), Pos2::new(c.x, r.bottom() - 1.0)], s);
            painter.circle_filled(c, 1.8, fg);
        }
        ToolKind::HorizontalLine => {
            let cy = r.center().y;
            painter.line_segment([Pos2::new(r.left(), cy), Pos2::new(r.right(), cy)], s);
            painter.circle_filled(Pos2::new(r.center().x, cy), 2.3, fg);
        }
        ToolKind::TrendLine => {
            let a = Pos2::new(r.left() + 2.0, r.bottom() - 2.0);
            let b = Pos2::new(r.right() - 2.0, r.top() + 2.0);
            painter.line_segment([a, b], s);
            painter.circle_filled(a, 2.2, fg);
            painter.circle_filled(b, 2.2, fg);
        }
        ToolKind::Rectangle => {
            let box_r = r.shrink(1.5);
            painter.rect_stroke(box_r, 1.5, s);
            let cy = box_r.center().y;
            painter.extend(Shape::dashed_line(
                &[Pos2::new(box_r.left() + 2.0, cy), Pos2::new(box_r.right() - 2.0, cy)],
                Stroke::new(1.0_f32, fg),
                2.5,
                2.0,
            ));
        }
        ToolKind::LongPosition => {
            let top = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, r.top() + 1.5),
                Pos2::new(r.right() - 1.5, r.center().y + 1.5),
            );
            let bot = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, r.center().y + 1.5),
                Pos2::new(r.right() - 1.5, r.bottom() - 1.5),
            );
            painter.rect_filled(top, 1.0, p.bull.linear_multiply(0.45));
            painter.rect_stroke(top, 1.0, Stroke::new(1.1_f32, p.bull));
            painter.rect_filled(bot, 1.0, p.bear.linear_multiply(0.45));
            painter.rect_stroke(bot, 1.0, Stroke::new(1.1_f32, p.bear));
        }
        ToolKind::ShortPosition => {
            let top = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, r.top() + 1.5),
                Pos2::new(r.right() - 1.5, r.center().y - 1.5),
            );
            let bot = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, r.center().y - 1.5),
                Pos2::new(r.right() - 1.5, r.bottom() - 1.5),
            );
            painter.rect_filled(top, 1.0, p.bear.linear_multiply(0.45));
            painter.rect_stroke(top, 1.0, Stroke::new(1.1_f32, p.bear));
            painter.rect_filled(bot, 1.0, p.bull.linear_multiply(0.45));
            painter.rect_stroke(bot, 1.0, Stroke::new(1.1_f32, p.bull));
        }
        ToolKind::Measure => {
            let box_r = Rect::from_min_max(
                Pos2::new(r.left() + 1.0, r.center().y - 4.0),
                Pos2::new(r.right() - 1.0, r.center().y + 4.0),
            );
            painter.rect_stroke(box_r, 1.0, s);
            for i in 1..=3 {
                let x = box_r.left() + (box_r.width() * i as f32 / 4.0);
                let h = if i == 2 { 4.5 } else { 3.0 };
                painter.line_segment(
                    [Pos2::new(x, box_r.top()), Pos2::new(x, box_r.top() + h)],
                    Stroke::new(1.1_f32, fg),
                );
            }
        }
    }
}

pub fn draw_undo_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.4_f32, fg);
    let left = Pos2::new(r.left() + 2.0, r.center().y - 2.0);
    let right = Pos2::new(r.right() - 2.0, r.center().y - 2.0);
    painter.line_segment([left, right], s);
    painter.line_segment([right, Pos2::new(right.x, r.bottom() - 2.5)], s);
    painter.line_segment([left, Pos2::new(left.x + 4.0, left.y - 3.5)], s);
    painter.line_segment([left, Pos2::new(left.x + 4.0, left.y + 3.5)], s);
}

pub fn draw_redo_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.4_f32, fg);
    let left = Pos2::new(r.left() + 2.0, r.center().y - 2.0);
    let right = Pos2::new(r.right() - 2.0, r.center().y - 2.0);
    painter.line_segment([left, right], s);
    painter.line_segment([left, Pos2::new(left.x, r.bottom() - 2.5)], s);
    painter.line_segment([right, Pos2::new(right.x - 4.0, right.y - 3.5)], s);
    painter.line_segment([right, Pos2::new(right.x - 4.0, right.y + 3.5)], s);
}

pub fn draw_trash_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let top_y = r.top() + 3.5;
    painter.line_segment([Pos2::new(r.left() + 2.0, top_y), Pos2::new(r.right() - 2.0, top_y)], s);
    painter.line_segment(
        [
            Pos2::new(r.center().x - 2.5, top_y - 2.0),
            Pos2::new(r.center().x + 2.5, top_y - 2.0),
        ],
        s,
    );
    let body = Rect::from_min_max(
        Pos2::new(r.left() + 3.5, top_y),
        Pos2::new(r.right() - 3.5, r.bottom() - 1.5),
    );
    painter.rect_stroke(body, 1.0, s);
}
