use crate::drawing::ToolKind;
use egui::{
    Color32, FontId, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, Ui, Vec2, Visuals,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CandleColorScheme {
    #[default]
    Color,
    Monochrome,
}

#[derive(Debug, Clone, Copy)]
pub struct CandleColors {
    pub bull_fill: Color32,
    pub bull_stroke: Color32,
    pub bear_fill: Color32,
    pub bear_stroke: Color32,
    pub bull_vol: Color32,
    pub bear_vol: Color32,
    pub hud_bull: Color32,
    pub hud_bear: Color32,
    pub live_bull: Color32,
    pub live_bear: Color32,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub plot_bg: Color32,
    pub panel_bg: Color32,
    pub surface_bg: Color32,
    pub input_bg: Color32,
    pub hover_bg: Color32,
    pub active_fill: Color32,
    pub active_text: Color32,
    pub accent: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub grid: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub bull: Color32,
    pub bear: Color32,
    pub warning: Color32,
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
            plot_bg: Color32::from_rgb(19, 23, 34),
            panel_bg: Color32::from_rgb(19, 23, 34),
            surface_bg: Color32::from_rgb(30, 34, 45),
            input_bg: Color32::from_rgb(24, 28, 39),
            hover_bg: Color32::from_rgb(42, 46, 57),
            active_fill: Color32::from_rgba_unmultiplied(41, 98, 255, 42),
            active_text: Color32::from_rgb(41, 98, 255),
            accent: Color32::from_rgb(41, 98, 255),
            border: Color32::from_rgb(42, 46, 57),
            border_strong: Color32::from_rgb(67, 70, 81),
            grid: Color32::from_rgb(30, 34, 45),
            text_primary: Color32::from_rgb(209, 212, 220),
            text_secondary: Color32::from_rgb(134, 137, 147),
            text_muted: Color32::from_rgb(93, 96, 107),
            bull: Color32::from_rgb(8, 153, 129),
            bear: Color32::from_rgb(242, 54, 69),
            warning: Color32::from_rgb(245, 158, 11),
            crosshair: Color32::from_rgba_unmultiplied(120, 123, 134, 140),
            crosshair_badge_bg: Color32::from_rgb(54, 60, 78),
            crosshair_badge_fg: Color32::from_rgb(240, 243, 250),
            hud_bg: Color32::from_rgba_unmultiplied(19, 23, 34, 185),
            watermark: Color32::from_rgba_unmultiplied(209, 212, 220, 11),
            position_entry_line: Color32::from_rgb(120, 123, 134),
            position_label_bg: Color32::from_rgba_unmultiplied(19, 23, 34, 225),
            position_label_fg: Color32::from_rgb(209, 212, 220),
            magnet_ring: Color32::from_rgb(41, 98, 255),
            handle_fill: Color32::from_rgb(19, 23, 34),
            handle_stroke: Color32::from_rgb(41, 98, 255),
        }
    }

    pub fn light() -> Self {
        Self {
            plot_bg: Color32::WHITE,
            panel_bg: Color32::WHITE,
            surface_bg: Color32::from_rgb(244, 246, 251),
            input_bg: Color32::WHITE,
            hover_bg: Color32::from_rgb(235, 239, 247),
            active_fill: Color32::from_rgba_unmultiplied(41, 98, 255, 26),
            active_text: Color32::from_rgb(41, 98, 255),
            accent: Color32::from_rgb(41, 98, 255),
            border: Color32::from_rgb(228, 232, 240),
            border_strong: Color32::from_rgb(196, 201, 212),
            grid: Color32::from_rgb(242, 244, 249),
            text_primary: Color32::from_rgb(19, 23, 34),
            text_secondary: Color32::from_rgb(106, 109, 120),
            text_muted: Color32::from_rgb(149, 152, 161),
            bull: Color32::from_rgb(8, 153, 129),
            bear: Color32::from_rgb(242, 54, 69),
            warning: Color32::from_rgb(217, 119, 6),
            crosshair: Color32::from_rgba_unmultiplied(120, 123, 134, 130),
            crosshair_badge_bg: Color32::from_rgb(19, 23, 34),
            crosshair_badge_fg: Color32::WHITE,
            hud_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 205),
            watermark: Color32::from_rgba_unmultiplied(19, 23, 34, 10),
            position_entry_line: Color32::from_rgb(106, 109, 120),
            position_label_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 235),
            position_label_fg: Color32::from_rgb(19, 23, 34),
            magnet_ring: Color32::from_rgb(41, 98, 255),
            handle_fill: Color32::WHITE,
            handle_stroke: Color32::from_rgb(41, 98, 255),
        }
    }

    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn candle_colors(&self, scheme: CandleColorScheme) -> CandleColors {
        match scheme {
            CandleColorScheme::Color => CandleColors {
                bull_fill: self.bull,
                bull_stroke: self.bull,
                bear_fill: self.bear,
                bear_stroke: self.bear,
                bull_vol: Color32::from_rgba_unmultiplied(
                    self.bull.r(),
                    self.bull.g(),
                    self.bull.b(),
                    56,
                ),
                bear_vol: Color32::from_rgba_unmultiplied(
                    self.bear.r(),
                    self.bear.g(),
                    self.bear.b(),
                    56,
                ),
                hud_bull: self.bull,
                hud_bear: self.bear,
                live_bull: self.bull,
                live_bear: self.bear,
            },
            CandleColorScheme::Monochrome => {
                if self.plot_bg.r() < 128 {
                    let bull = Color32::from_rgb(240, 243, 248);
                    let bear = Color32::from_rgb(102, 108, 122);
                    let bear_stroke = Color32::from_rgb(128, 134, 148);
                    CandleColors {
                        bull_fill: bull,
                        bull_stroke: bull,
                        bear_fill: bear,
                        bear_stroke,
                        bull_vol: Color32::from_rgba_unmultiplied(240, 243, 248, 56),
                        bear_vol: Color32::from_rgba_unmultiplied(110, 116, 130, 56),
                        hud_bull: bull,
                        hud_bear: Color32::from_rgb(152, 158, 172),
                        live_bull: Color32::from_rgb(232, 236, 244),
                        live_bear: Color32::from_rgb(112, 118, 132),
                    }
                } else {
                    let ink = Color32::from_rgb(24, 27, 34);
                    CandleColors {
                        bull_fill: Color32::WHITE,
                        bull_stroke: ink,
                        bear_fill: ink,
                        bear_stroke: ink,
                        bull_vol: Color32::from_rgba_unmultiplied(140, 146, 158, 52),
                        bear_vol: Color32::from_rgba_unmultiplied(24, 27, 34, 56),
                        hud_bull: ink,
                        hud_bear: Color32::from_rgb(112, 117, 128),
                        live_bull: Color32::from_rgb(82, 87, 98),
                        live_bear: ink,
                    }
                }
            }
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
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.menu_rounding = Rounding::same(10.0);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 22.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(
            0,
            0,
            0,
            if mode == ThemeMode::Dark { 110 } else { 28 },
        ),
    };
    visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 12.0),
        blur: 32.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(
            0,
            0,
            0,
            if mode == ThemeMode::Dark { 140 } else { 38 },
        ),
    };
    visuals.extreme_bg_color = p.input_bg;
    visuals.faint_bg_color = p.surface_bg;
    visuals.selection.bg_fill = p.active_fill;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.panel_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = p.input_bg;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = p.hover_bg;
    visuals.widgets.hovered.weak_bg_fill = p.hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);

    visuals.widgets.active.bg_fill = p.active_fill;
    visuals.widgets.active.weak_bg_fill = p.active_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.rounding = Rounding::same(6.0);

    visuals.widgets.open.bg_fill = p.hover_bg;
    visuals.widgets.open.weak_bg_fill = p.hover_bg;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.open.rounding = Rounding::same(6.0);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 6.0);
    style.spacing.button_padding = Vec2::new(9.0, 5.0);
    style.spacing.interact_size = Vec2::new(36.0, 26.0);
    style.spacing.window_margin = egui::Margin::same(16.0);
    style.spacing.menu_margin = egui::Margin::same(8.0);
    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn pill_button(ui: &mut Ui, label: &str, selected: bool, p: &ThemePalette) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.0),
        Color32::PLACEHOLDER,
    );
    let text_size = galley.size();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_size.x + 14.0, 26.0), Sense::click());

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
        let fg = if selected {
            p.active_text
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter()
            .galley(rect.center() - text_size * 0.5, galley, fg);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn accent_button(
    ui: &mut Ui,
    label: &str,
    width: f32,
    height: f32,
    p: &ThemePalette,
) -> Response {
    let resp = ui.add_sized(
        Vec2::new(width, height),
        egui::Button::new(
            egui::RichText::new(label)
                .size(12.0)
                .color(Color32::WHITE)
                .strong(),
        )
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(7.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn ghost_button(
    ui: &mut Ui,
    label: &str,
    width: f32,
    height: f32,
    p: &ThemePalette,
) -> Response {
    let resp = ui.add_sized(
        Vec2::new(width, height),
        egui::Button::new(egui::RichText::new(label).size(12.0).color(p.text_primary))
            .fill(p.surface_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(7.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn top_icon_button(
    ui: &mut Ui,
    selected: bool,
    tooltip: &str,
    p: &ThemePalette,
    draw_icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            p.active_fill
        } else if resp.hovered() {
            p.hover_bg
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, Rounding::same(7.0), bg);
        }
        let fg = if selected {
            p.active_text
        } else if resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
        draw_icon(ui.painter(), icon_rect, fg);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

pub fn underline_tab(ui: &mut Ui, label: &str, selected: bool, p: &ThemePalette) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.5),
        Color32::PLACEHOLDER,
    );
    let text_size = galley.size();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_size.x + 16.0, 30.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fg = if selected || resp.hovered() {
            p.text_primary
        } else {
            p.text_secondary
        };
        ui.painter().galley(
            Pos2::new(
                rect.center().x - text_size.x * 0.5,
                rect.center().y - text_size.y * 0.5 - 1.5,
            ),
            galley,
            fg,
        );
        if selected {
            let pill = Rect::from_min_max(
                Pos2::new(rect.left() + 6.0, rect.bottom() - 3.0),
                Pos2::new(rect.right() - 6.0, rect.bottom() - 0.5),
            );
            ui.painter()
                .rect_filled(pill, Rounding::same(1.5), p.accent);
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn tv_input_field(
    ui: &mut Ui,
    id_salt: &str,
    text: &mut String,
    hint: &str,
    password: bool,
    monospace: bool,
    p: &ThemePalette,
) -> Response {
    let id = ui.make_persistent_id(id_salt);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let frame = egui::Frame::none()
        .fill(p.input_bg)
        .stroke(Stroke::new(
            if focused { 1.2_f32 } else { 1.0_f32 },
            if focused { p.accent } else { p.border },
        ))
        .rounding(Rounding::same(7.0))
        .inner_margin(egui::Margin::ZERO);
    frame
        .show(ui, |ui| {
            let font = if monospace {
                FontId::monospace(12.5)
            } else {
                FontId::proportional(12.5)
            };
            let margin = egui::Margin::symmetric(10.0, 6.0);
            let inner_w = (ui.available_width() - margin.sum().x).max(24.0);
            ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .frame(false)
                    .margin(margin)
                    .password(password)
                    .desired_width(inner_w)
                    .min_size(Vec2::new(0.0, 28.0))
                    .font(font)
                    .text_color(p.text_primary)
                    .hint_text(hint),
            )
        })
        .inner
}

pub fn tv_pasteable_input_field_with_response(
    ui: &mut Ui,
    id_salt: &str,
    text: &mut String,
    hint: &str,
    password: bool,
    monospace: bool,
    p: &ThemePalette,
) -> (Response, Option<bool>) {
    #[cfg(target_os = "android")]
    {
        let mut pasted = None;
        let btn_w = 54.0;
        let input_w = (ui.available_width() - btn_w - 6.0).max(80.0);
        let input_resp = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let resp = ui
                    .allocate_ui_with_layout(
                        Vec2::new(input_w, 28.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(input_w);
                            tv_input_field(ui, id_salt, text, hint, password, monospace, p)
                        },
                    )
                    .inner;
                if ghost_button(ui, "粘贴", btn_w, 28.0, p).clicked() {
                    match crate::clipboard::read_text() {
                        Some(clip) if !clip.trim().is_empty() => {
                            *text = clip.trim().to_string();
                            pasted = Some(true);
                        }
                        _ => pasted = Some(false),
                    }
                }
                resp
            })
            .inner;
        (input_resp, pasted)
    }
    #[cfg(not(target_os = "android"))]
    {
        let resp = tv_input_field(ui, id_salt, text, hint, password, monospace, p);
        (resp, None)
    }
}

pub fn tv_pasteable_input_field(
    ui: &mut Ui,
    id_salt: &str,
    text: &mut String,
    hint: &str,
    password: bool,
    monospace: bool,
    p: &ThemePalette,
) -> Option<bool> {
    tv_pasteable_input_field_with_response(ui, id_salt, text, hint, password, monospace, p).1
}

pub fn tv_inline_number_field(
    ui: &mut Ui,
    id_salt: &str,
    prefix: &str,
    text: &mut String,
    hint: &str,
    suffix: Option<&str>,
    p: &ThemePalette,
) -> (Response, bool) {
    let id = ui.make_persistent_id(id_salt);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let mut suffix_clicked = false;
    let frame = egui::Frame::none()
        .fill(p.input_bg)
        .stroke(Stroke::new(
            if focused { 1.2_f32 } else { 1.0_f32 },
            if focused { p.accent } else { p.border },
        ))
        .rounding(Rounding::same(7.0))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0));
    let inner = frame
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    egui::RichText::new(prefix)
                        .size(11.5)
                        .color(p.text_secondary),
                );
                let suffix_w = suffix
                    .map(|s| s.chars().count() as f32 * 10.5 + 8.0)
                    .unwrap_or(0.0);
                let edit_w = (ui.available_width() - suffix_w).max(40.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id)
                        .frame(false)
                        .horizontal_align(egui::Align::RIGHT)
                        .desired_width(edit_w)
                        .font(FontId::monospace(12.0))
                        .text_color(p.text_primary)
                        .hint_text(hint),
                );
                if let Some(suf) = suffix {
                    let sresp = ui.add(
                        egui::Button::new(egui::RichText::new(suf).size(11.0).color(p.active_text))
                            .frame(false),
                    );
                    if sresp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    suffix_clicked = sresp.clicked();
                }
                resp
            })
            .inner
        })
        .inner;
    (inner, suffix_clicked)
}

pub fn toolbar_divider(ui: &mut Ui, p: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 26.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let x = rect.center().x;
        let cy = rect.center().y;
        ui.painter().line_segment(
            [Pos2::new(x, cy - 9.0), Pos2::new(x, cy + 9.0)],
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
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 32.0), sense);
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
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

pub fn draw_tool_icon(
    painter: &egui::Painter,
    r: Rect,
    fg: Color32,
    tool: ToolKind,
    p: &ThemePalette,
) {
    let s = Stroke::new(1.4_f32, fg);
    match tool {
        ToolKind::Cursor => {
            let c = r.center();
            painter.line_segment(
                [
                    Pos2::new(r.left() + 1.0, c.y),
                    Pos2::new(r.right() - 1.0, c.y),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, r.top() + 1.0),
                    Pos2::new(c.x, r.bottom() - 1.0),
                ],
                s,
            );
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
                &[
                    Pos2::new(box_r.left() + 2.0, cy),
                    Pos2::new(box_r.right() - 2.0, cy),
                ],
                Stroke::new(1.0_f32, fg),
                2.5,
                2.0,
            ));
        }
        ToolKind::LongPosition | ToolKind::ShortPosition => {
            let is_long = tool == ToolKind::LongPosition;
            let split_y = r.center().y + if is_long { 1.5 } else { -1.5 };
            let (top_c, bot_c) = if is_long {
                (p.bull, p.bear)
            } else {
                (p.bear, p.bull)
            };
            let top = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, r.top() + 1.5),
                Pos2::new(r.right() - 1.5, split_y),
            );
            let bot = Rect::from_min_max(
                Pos2::new(r.left() + 1.5, split_y),
                Pos2::new(r.right() - 1.5, r.bottom() - 1.5),
            );
            for (rect, col) in [(top, top_c), (bot, bot_c)] {
                painter.rect_filled(rect, 1.0, col.linear_multiply(0.45));
                painter.rect_stroke(rect, 1.0, Stroke::new(1.1_f32, col));
            }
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

fn draw_history_arrow(painter: &egui::Painter, r: Rect, fg: Color32, left_arrow: bool) {
    let s = Stroke::new(1.4_f32, fg);
    let y = r.center().y - 2.0;
    let left = Pos2::new(r.left() + 2.0, y);
    let right = Pos2::new(r.right() - 2.0, y);
    painter.line_segment([left, right], s);
    let (tip, tail, dx) = if left_arrow {
        (left, right, 4.0)
    } else {
        (right, left, -4.0)
    };
    painter.line_segment([tail, Pos2::new(tail.x, r.bottom() - 2.5)], s);
    painter.line_segment([tip, Pos2::new(tip.x + dx, tip.y - 3.5)], s);
    painter.line_segment([tip, Pos2::new(tip.x + dx, tip.y + 3.5)], s);
}

pub fn draw_undo_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    draw_history_arrow(painter, r, fg, true);
}

pub fn draw_redo_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    draw_history_arrow(painter, r, fg, false);
}

pub fn draw_trash_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let top_y = r.top() + 3.5;
    painter.line_segment(
        [
            Pos2::new(r.left() + 2.0, top_y),
            Pos2::new(r.right() - 2.0, top_y),
        ],
        s,
    );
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

pub fn draw_search_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.5_f32, fg);
    let c = Pos2::new(r.left() + r.width() * 0.42, r.top() + r.height() * 0.42);
    let rad = r.width() * 0.28;
    painter.circle_stroke(c, rad, s);
    let dir = Vec2::new(0.707, 0.707);
    painter.line_segment(
        [c + dir * rad, Pos2::new(r.right() - 1.0, r.bottom() - 1.0)],
        s,
    );
}

pub fn draw_settings_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let c = r.center();
    let outer = r.width() * 0.44;
    let inner = r.width() * 0.31;
    let s = Stroke::new(1.4_f32, fg);
    for i in 0..8 {
        let a = (i as f32) * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(a.cos(), a.sin());
        painter.line_segment([c + dir * inner, c + dir * outer], Stroke::new(2.0_f32, fg));
    }
    painter.circle_stroke(c, inner, s);
    painter.circle_stroke(c, r.width() * 0.14, s);
}

pub fn draw_candles_icon(painter: &egui::Painter, r: Rect, fg: Color32, hollow: bool) {
    let s = Stroke::new(1.2_f32, fg);
    let x1 = r.left() + r.width() * 0.3;
    let x2 = r.left() + r.width() * 0.7;
    painter.line_segment(
        [
            Pos2::new(x1, r.top() + 1.0),
            Pos2::new(x1, r.bottom() - 1.0),
        ],
        s,
    );
    let b1 = Rect::from_center_size(Pos2::new(x1, r.center().y + 1.0), Vec2::new(4.2, 6.5));
    if hollow {
        painter.rect_stroke(b1, 0.5, s);
    } else {
        painter.rect_filled(b1, 0.5, fg);
    }
    painter.line_segment(
        [
            Pos2::new(x2, r.top() + 1.5),
            Pos2::new(x2, r.bottom() - 2.0),
        ],
        s,
    );
    let b2 = Rect::from_center_size(Pos2::new(x2, r.center().y - 1.5), Vec2::new(4.2, 6.0));
    painter.rect_filled(b2, 0.5, fg);
}

pub fn draw_magnet_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.6_f32, fg);
    let cx = r.center().x;
    let half = r.width() * 0.32;
    let arch_y = r.bottom() - 4.8;
    let top_y = r.top() + 2.0;
    painter.line_segment(
        [Pos2::new(cx - half, top_y), Pos2::new(cx - half, arch_y)],
        s,
    );
    painter.line_segment(
        [Pos2::new(cx + half, top_y), Pos2::new(cx + half, arch_y)],
        s,
    );
    let mut pts = Vec::with_capacity(9);
    for i in 0..=8 {
        let a = std::f32::consts::PI * (1.0 - i as f32 / 8.0);
        pts.push(Pos2::new(
            cx + a.cos() * half,
            arch_y + a.sin() * (half * 0.85),
        ));
    }
    painter.add(Shape::line(pts, s));
    painter.line_segment(
        [
            Pos2::new(cx - half - 1.0, top_y + 2.5),
            Pos2::new(cx - half + 1.0, top_y + 2.5),
        ],
        Stroke::new(1.2_f32, fg),
    );
    painter.line_segment(
        [
            Pos2::new(cx + half - 1.0, top_y + 2.5),
            Pos2::new(cx + half + 1.0, top_y + 2.5),
        ],
        Stroke::new(1.2_f32, fg),
    );
}

pub fn draw_sun_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let c = r.center();
    let rad = r.width() * 0.22;
    painter.circle_stroke(c, rad, Stroke::new(1.3_f32, fg));
    for i in 0..8 {
        let a = (i as f32) * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(a.cos(), a.sin());
        painter.line_segment(
            [c + dir * (rad + 2.0), c + dir * (r.width() * 0.46)],
            Stroke::new(1.2_f32, fg),
        );
    }
}

pub fn draw_moon_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let c = r.center();
    let rad = r.width() * 0.38;
    let mut pts = Vec::with_capacity(17);
    for i in 0..=16 {
        let a = 0.75 + (i as f32 / 16.0) * 4.55;
        pts.push(c + Vec2::new(a.cos(), a.sin()) * rad);
    }
    painter.add(Shape::line(pts, Stroke::new(1.5_f32, fg)));
    let inner_c = c + Vec2::new(rad * 0.42, -rad * 0.28);
    let mut inner_pts = Vec::with_capacity(13);
    for i in 0..=12 {
        let a = 1.65 + (i as f32 / 12.0) * 2.95;
        inner_pts.push(inner_c + Vec2::new(a.cos(), a.sin()) * (rad * 0.72));
    }
    painter.add(Shape::line(inner_pts, Stroke::new(1.3_f32, fg)));
}

pub fn draw_reset_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let c = r.center();
    let rad = r.width() * 0.36;
    let s = Stroke::new(1.4_f32, fg);
    let mut pts = Vec::with_capacity(14);
    for i in 0..=13 {
        let a = -0.35 + (i as f32 / 13.0) * 5.05;
        pts.push(c + Vec2::new(a.cos(), a.sin()) * rad);
    }
    painter.add(Shape::line(pts, s));
    let tip = c + Vec2::new((-0.35f32).cos(), (-0.35f32).sin()) * rad;
    painter.line_segment([tip, tip + Vec2::new(-3.8, -0.8)], s);
    painter.line_segment([tip, tip + Vec2::new(0.2, -4.0)], s);
}

pub fn draw_chevron_down(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let cy = r.center().y + 0.5;
    let l = Pos2::new(r.center().x - 3.5, cy - 2.0);
    let m = Pos2::new(r.center().x, cy + 1.8);
    let ri = Pos2::new(r.center().x + 3.5, cy - 2.0);
    painter.line_segment([l, m], s);
    painter.line_segment([m, ri], s);
}

pub fn draw_close_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.5_f32, fg);
    let d = r.shrink(3.0);
    painter.line_segment([d.left_top(), d.right_bottom()], s);
    painter.line_segment([d.right_top(), d.left_bottom()], s);
}

#[cfg(target_os = "android")]
pub fn draw_rotate_screen_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let c = r.center();
    // Tilted rounded phone outline
    let phone = Rect::from_center_size(Pos2::new(c.x - 1.0, c.y + 1.0), Vec2::new(7.5, 10.5));
    painter.rect_stroke(phone, Rounding::same(1.8), s);
    painter.line_segment(
        [
            Pos2::new(phone.center().x - 1.2, phone.bottom() - 2.0),
            Pos2::new(phone.center().x + 1.2, phone.bottom() - 2.0),
        ],
        Stroke::new(1.2_f32, fg),
    );
    // Curved rotation arrow at top-right
    let arc_c = Pos2::new(c.x + 2.0, c.y - 1.5);
    let rad = 5.2;
    let mut pts = Vec::with_capacity(8);
    for i in 0..=7 {
        let a = -1.65 + (i as f32 / 7.0) * 1.45;
        pts.push(arc_c + Vec2::new(a.cos(), a.sin()) * rad);
    }
    painter.add(Shape::line(pts, s));
    let tip = arc_c + Vec2::new((-0.20f32).cos(), (-0.20f32).sin()) * rad;
    painter.line_segment([tip, tip + Vec2::new(-3.0, -1.0)], s);
    painter.line_segment([tip, tip + Vec2::new(-0.3, -3.1)], s);
}

pub fn draw_replay_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.4_f32, fg);
    let cy = r.center().y;
    let h = r.height() * 0.31;
    let cx = r.center().x;
    for dx in [-2.6_f32, 2.2_f32] {
        let tip_x = cx + dx - 2.4;
        let back_x = cx + dx + 2.0;
        painter.line_segment([Pos2::new(back_x, cy - h), Pos2::new(tip_x, cy)], s);
        painter.line_segment([Pos2::new(tip_x, cy), Pos2::new(back_x, cy + h)], s);
    }
}

pub fn draw_glossary_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let cx = r.center().x;
    let top = r.top() + 2.5;
    let bot = r.bottom() - 2.0;
    let left = r.left() + 1.5;
    let right = r.right() - 1.5;
    // Open book outline
    painter.add(Shape::line(
        vec![
            Pos2::new(cx, top + 1.2),
            Pos2::new(left, top),
            Pos2::new(left, bot - 1.0),
            Pos2::new(cx, bot),
            Pos2::new(right, bot - 1.0),
            Pos2::new(right, top),
            Pos2::new(cx, top + 1.2),
        ],
        s,
    ));
    painter.line_segment([Pos2::new(cx, top + 1.2), Pos2::new(cx, bot)], s);
}

pub fn draw_play_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let cy = r.center().y;
    let h = r.height() * 0.36;
    let l = r.center().x - r.width() * 0.22;
    let ri = r.center().x + r.width() * 0.28;
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(l, cy - h),
            Pos2::new(ri, cy),
            Pos2::new(l, cy + h),
        ],
        fg,
        Stroke::NONE,
    ));
}

pub fn draw_pause_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let cy = r.center().y;
    let h = r.height() * 0.66;
    let bar_w = 2.6_f32;
    let gap = 2.2_f32;
    let cx = r.center().x;
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cx - gap - bar_w * 0.5, cy), Vec2::new(bar_w, h)),
        Rounding::same(1.0),
        fg,
    );
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cx + gap + bar_w * 0.5, cy), Vec2::new(bar_w, h)),
        Rounding::same(1.0),
        fg,
    );
}

pub fn draw_step_back_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let cy = r.center().y;
    let h = r.height() * 0.34;
    let bar_x = r.center().x - 3.6;
    painter.line_segment(
        [Pos2::new(bar_x, cy - h), Pos2::new(bar_x, cy + h)],
        Stroke::new(1.6_f32, fg),
    );
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(bar_x + 1.2, cy),
            Pos2::new(bar_x + 7.2, cy - h),
            Pos2::new(bar_x + 7.2, cy + h),
        ],
        fg,
        Stroke::NONE,
    ));
}

pub fn draw_step_forward_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let cy = r.center().y;
    let h = r.height() * 0.34;
    let bar_x = r.center().x + 3.6;
    painter.line_segment(
        [Pos2::new(bar_x, cy - h), Pos2::new(bar_x, cy + h)],
        Stroke::new(1.6_f32, fg),
    );
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(bar_x - 1.2, cy),
            Pos2::new(bar_x - 7.2, cy - h),
            Pos2::new(bar_x - 7.2, cy + h),
        ],
        fg,
        Stroke::NONE,
    ));
}

pub fn draw_scissors_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let c = r.center();
    let rad = 2.1_f32;
    let left_top = Pos2::new(c.x - 3.6, c.y + 3.4);
    let right_bot = Pos2::new(c.x + 3.6, c.y + 3.4);
    painter.circle_stroke(left_top, rad, s);
    painter.circle_stroke(right_bot, rad, s);
    painter.line_segment(
        [
            Pos2::new(c.x - 2.2, c.y + 1.8),
            Pos2::new(c.x + 3.2, c.y - 4.8),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + 2.2, c.y + 1.8),
            Pos2::new(c.x - 3.2, c.y - 4.8),
        ],
        s,
    );
}

pub fn draw_shuffle_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.3_f32, fg);
    let l = r.left() + 1.8;
    let ri = r.right() - 2.0;
    let top = r.center().y - 3.4;
    let bot = r.center().y + 3.4;
    let mid_l = r.center().x - 1.8;
    let mid_r = r.center().x + 1.8;
    painter.add(Shape::line(
        vec![
            Pos2::new(l, top),
            Pos2::new(mid_l, top),
            Pos2::new(mid_r, bot),
            Pos2::new(ri, bot),
        ],
        s,
    ));
    painter.add(Shape::line(
        vec![
            Pos2::new(l, bot),
            Pos2::new(mid_l, bot),
            Pos2::new(mid_r, top),
            Pos2::new(ri, top),
        ],
        s,
    ));
    // Arrow tips
    painter.line_segment([Pos2::new(ri, top), Pos2::new(ri - 2.3, top - 1.8)], s);
    painter.line_segment([Pos2::new(ri, top), Pos2::new(ri - 2.3, top + 1.8)], s);
    painter.line_segment([Pos2::new(ri, bot), Pos2::new(ri - 2.3, bot - 1.8)], s);
    painter.line_segment([Pos2::new(ri, bot), Pos2::new(ri - 2.3, bot + 1.8)], s);
}

/// 保持绘图模式（连续画线）图标：铅笔 + 锁点/循环提示
pub fn draw_stay_drawing_icon(painter: &egui::Painter, r: Rect, fg: Color32) {
    let s = Stroke::new(1.35_f32, fg);
    // Diagonal pencil stroke
    let tip = Pos2::new(r.left() + 2.2, r.bottom() - 2.2);
    let end = Pos2::new(r.right() - 4.2, r.top() + 2.2);
    painter.line_segment([tip, end], s);
    painter.line_segment(
        [tip, Pos2::new(tip.x + 3.2, tip.y - 0.6)],
        Stroke::new(1.2_f32, fg),
    );
    painter.line_segment(
        [tip, Pos2::new(tip.x + 0.6, tip.y - 3.2)],
        Stroke::new(1.2_f32, fg),
    );
    // Small lock badge at bottom-right
    let lock = Rect::from_min_max(
        Pos2::new(r.right() - 6.2, r.bottom() - 5.6),
        Pos2::new(r.right() - 1.2, r.bottom() - 1.4),
    );
    painter.rect_stroke(lock, Rounding::same(1.0), Stroke::new(1.1_f32, fg));
    painter.line_segment(
        [
            Pos2::new(lock.left() + 1.2, lock.top()),
            Pos2::new(lock.left() + 1.2, lock.top() - 2.0),
        ],
        Stroke::new(1.1_f32, fg),
    );
    painter.line_segment(
        [
            Pos2::new(lock.right() - 1.2, lock.top()),
            Pos2::new(lock.right() - 1.2, lock.top() - 2.0),
        ],
        Stroke::new(1.1_f32, fg),
    );
    painter.line_segment(
        [
            Pos2::new(lock.left() + 1.2, lock.top() - 2.0),
            Pos2::new(lock.right() - 1.2, lock.top() - 2.0),
        ],
        Stroke::new(1.1_f32, fg),
    );
}
