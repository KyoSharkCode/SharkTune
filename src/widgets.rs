//! The pieces the screens are made of, with the look of SharkCut's own
//! (`Boton.qml`, `Chip.qml`, `Pestana.qml`): panels, buttons, chips, switches.

use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, StrokeKind,
    Ui,
};

use crate::theme;

/// Space between the border of a section and what it holds.
pub const PANEL_PADDING: f32 = 18.0;

#[derive(Clone, Copy, PartialEq)]
pub enum ButtonKind {
    /// The main action: raised, with the accent on border and text.
    Primary,
    /// Any other action: transparent with a quiet border.
    Plain,
}

/// A button with the style of the theme.
pub fn button(ui: &mut Ui, text: &str, kind: ButtonKind, enabled: bool) -> Response {
    let accent = match kind {
        ButtonKind::Primary => Some(theme::ACENTO),
        ButtonKind::Plain => None,
    };
    let color = accent.unwrap_or(theme::TEXTO);
    let font = if accent.is_some() {
        theme::bold(theme::TAM_TEXTO)
    } else {
        theme::body(theme::TAM_TEXTO)
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let size = vec2((galley.size().x + 28.0).max(72.0), 32.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let fade = if enabled { 1.0 } else { 0.4 };
        let fill = if enabled && response.is_pointer_button_down_on() {
            theme::BORDE
        } else if (enabled && response.hovered()) || accent.is_some() {
            theme::PANEL_ELEVADO
        } else {
            Color32::TRANSPARENT
        };
        let border = accent.unwrap_or(theme::BORDE).gamma_multiply(fade);
        ui.painter().rect(
            rect,
            theme::RADIO,
            fill.gamma_multiply(fade),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        let origin = rect.center() - galley.size() / 2.0;
        ui.painter()
            .galley_with_override_text_color(origin, galley, color.gamma_multiply(fade));
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A quiet action written as text, underlined under the pointer.
pub fn text_button(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_string(), theme::body(theme::TAM_TEXTO), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(4.0, 8.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let origin = rect.center() - galley.size() / 2.0;
        let (width, height) = (galley.size().x, galley.size().y);
        ui.painter().galley(origin, galley, color);
        if response.hovered() {
            let y = origin.y + height + 0.5;
            ui.painter().line_segment(
                [pos2(origin.x, y), pos2(origin.x + width, y)],
                Stroke::new(1.0, color),
            );
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A discreet label in capitals inside a bordered pill.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat {
        font_id: theme::bold(theme::TAM_TEXTO_PEQUENO),
        color,
        extra_letter_spacing: 1.0,
        ..Default::default()
    };
    job.append(&text.to_uppercase(), 0.0, format);
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(14.0, 6.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::from(rect.height() / 2.0);
        ui.painter().rect(
            rect,
            radius,
            theme::PANEL_ELEVADO,
            Stroke::new(1.0, theme::BORDE),
            StrokeKind::Inside,
        );
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    response
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(38.0, 20.0), sense);
    if enabled && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, ""));
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let fade = if enabled { 1.0 } else { 0.4 };
        let (track, border) = if *on {
            (theme::ACENTO.gamma_multiply(0.3), theme::ACENTO)
        } else {
            (theme::FONDO, theme::BORDE)
        };
        let radius = CornerRadius::from(rect.height() / 2.0);
        ui.painter().rect(
            rect,
            radius,
            track.gamma_multiply(fade),
            Stroke::new(1.0, border.gamma_multiply(fade)),
            StrokeKind::Inside,
        );
        let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), how_on);
        let knob = if *on {
            theme::ACENTO
        } else {
            theme::TEXTO_SECUNDARIO
        };
        ui.painter()
            .circle_filled(pos2(x, rect.center().y), 6.0, knob.gamma_multiply(fade));
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A progress bar; without a `fraction` it draws a band moving from side to side.
pub fn progress(ui: &mut Ui, width: f32, fraction: Option<f32>, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect(
        rect,
        3.0,
        theme::FONDO,
        Stroke::new(1.0, theme::BORDE),
        StrokeKind::Outside,
    );
    let bar = match fraction {
        Some(fraction) => {
            let width = (rect.width() * fraction.clamp(0.0, 1.0)).max(rect.height());
            Rect::from_min_size(rect.min, vec2(width, rect.height()))
        }
        None => {
            let time = ui.input(|input| input.time) as f32;
            let band = rect.width() * 0.3;
            let phase = (time * 0.9).rem_euclid(2.0);
            let offset = (rect.width() - band) * if phase < 1.0 { phase } else { 2.0 - phase };
            Rect::from_min_size(rect.min + vec2(offset, 0.0), vec2(band, rect.height()))
        }
    };
    ui.painter().rect_filled(bar, 3.0, color);
}

/// The settings button: a cog, highlighted while the settings are open.
pub fn gear_button(ui: &mut Ui, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected || response.hovered() {
            theme::PANEL_ELEVADO
        } else {
            Color32::TRANSPARENT
        };
        let border = if selected {
            theme::ACENTO
        } else {
            theme::BORDE
        };
        ui.painter().rect(
            rect,
            theme::RADIO,
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        let color = if selected || response.hovered() {
            theme::TEXTO
        } else {
            theme::TEXTO_SECUNDARIO
        };
        let center = rect.center();
        // Eight teeth around a ring.
        for tooth in 0..8 {
            let angle = tooth as f32 * std::f32::consts::TAU / 8.0;
            let direction = vec2(angle.cos(), angle.sin());
            ui.painter().line_segment(
                [center + direction * 6.0, center + direction * 9.0],
                Stroke::new(2.6, color),
            );
        }
        ui.painter()
            .circle_stroke(center, 5.2, Stroke::new(2.2, color));
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A label of a section or control: capitals, small, secondary colour, spaced letters.
pub fn caption(ui: &mut Ui, text: &str) -> Response {
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat {
        font_id: theme::bold(theme::TAM_TEXTO_PEQUENO),
        color: theme::TEXTO_SECUNDARIO,
        extra_letter_spacing: 0.8,
        ..Default::default()
    };
    job.append(&text.to_uppercase(), 0.0, format);
    ui.label(job)
}

/// A raised area of the window that groups related controls.
pub fn section<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDE))
        .corner_radius(theme::RADIO)
        .inner_margin(PANEL_PADDING)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// A slider of the theme: caption on the left, value on the right, a 4 px track filled
/// with the accent and a 14 px knob. `ends` names both ends under the track.
pub fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    shown: &str,
    ends: Option<(&str, &str)>,
) -> Response {
    let width = ui.available_width();
    ui.horizontal(|ui| {
        caption(ui, label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(shown)
                    .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                    .color(theme::TEXTO),
            );
        });
    });
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let (min, max) = (*range.start(), *range.end());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 14.0, 4.0));
    if let Some(pointer) = response.interact_pointer_pos() {
        let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let new = min + fraction * (max - min);
        if new != *value {
            *value = new;
            response.mark_changed();
        }
    }
    // Arrow keys move it in steps of 2 %, like dragging a little.
    if response.has_focus() {
        let step = (max - min) * 0.02;
        let delta = ui.input(|input| {
            (input.key_pressed(egui::Key::ArrowRight) as i32
                - input.key_pressed(egui::Key::ArrowLeft) as i32) as f32
        });
        if delta != 0.0 {
            *value = (*value + delta * step).clamp(min, max);
            response.mark_changed();
        }
    }
    if ui.is_rect_visible(rect) {
        let fraction = ((*value - min) / (max - min)).clamp(0.0, 1.0);
        let x = track.left() + fraction * track.width();
        ui.painter().rect_filled(track, 2.0, theme::PANEL_ELEVADO);
        ui.painter().rect_filled(
            Rect::from_min_max(track.min, pos2(x, track.max.y)),
            2.0,
            theme::ACENTO,
        );
        let knob = if response.dragged() {
            theme::CABEZAL
        } else {
            theme::TEXTO
        };
        ui.painter()
            .circle_filled(pos2(x, track.center().y), 7.0, knob);
        if response.has_focus() {
            ui.painter().circle_stroke(
                pos2(x, track.center().y),
                9.5,
                Stroke::new(1.0, theme::ACENTO),
            );
        }
    }
    if let Some((left, right)) = ends {
        ui.horizontal(|ui| {
            let small = |text: &str| {
                egui::RichText::new(text)
                    .font(theme::body(theme::TAM_TEXTO_PEQUENO))
                    .color(theme::TEXTO_SECUNDARIO)
            };
            ui.label(small(left));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(small(right))
            });
        });
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The drawings of the transport buttons (filled, like play and pause in SharkCut).
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    /// Back to the start.
    Rewind,
    Record,
    Stop,
}

/// A square button with a drawing; `active` paints it in `color` (the accent by default).
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
    color: Color32,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 34.0), sense);
    if ui.is_rect_visible(rect) {
        let fade = if enabled { 1.0 } else { 0.4 };
        let fill = if enabled && response.is_pointer_button_down_on() {
            theme::BORDE
        } else if enabled && (response.hovered() || active) {
            theme::PANEL_ELEVADO
        } else {
            Color32::TRANSPARENT
        };
        let border = if active { color } else { theme::BORDE };
        ui.painter().rect(
            rect,
            theme::RADIO,
            fill.gamma_multiply(fade),
            Stroke::new(1.0, border.gamma_multiply(fade)),
            StrokeKind::Inside,
        );
        let ink = if active || icon == Icon::Record {
            color
        } else {
            theme::TEXTO
        }
        .gamma_multiply(fade);
        let c = rect.center();
        let painter = ui.painter();
        match icon {
            Icon::Play => {
                let points = vec![
                    c + vec2(-4.5, -7.0),
                    c + vec2(7.0, 0.0),
                    c + vec2(-4.5, 7.0),
                ];
                painter.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
            }
            Icon::Pause => {
                for x in [-4.0, 4.0] {
                    painter.rect_filled(
                        Rect::from_center_size(c + vec2(x, 0.0), vec2(4.0, 13.0)),
                        1.0,
                        ink,
                    );
                }
            }
            Icon::Rewind => {
                painter.rect_filled(
                    Rect::from_center_size(c + vec2(-6.0, 0.0), vec2(2.5, 12.0)),
                    1.0,
                    ink,
                );
                let points = vec![c + vec2(6.0, -6.5), c + vec2(6.0, 6.5), c + vec2(-4.0, 0.0)];
                painter.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
            }
            Icon::Record => {
                painter.circle_filled(c, 6.5, ink);
            }
            Icon::Stop => {
                painter.rect_filled(Rect::from_center_size(c, vec2(11.0, 11.0)), 2.0, ink);
            }
        }
    }
    let response = response.on_hover_text(tooltip);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A horizontal level meter (0 … 1); it turns to the colour of errors near the top.
pub fn meter(ui: &mut Ui, width: f32, level: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect(
        rect,
        3.0,
        theme::FONDO,
        Stroke::new(1.0, theme::BORDE),
        StrokeKind::Outside,
    );
    // Shown on a decibel scale, from −48 dB, as ears hear it.
    let db = 20.0 * level.max(1e-6).log10();
    let fraction = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
    let color = if level > 0.95 {
        theme::ERROR
    } else if level > 0.7 {
        theme::AVISO
    } else {
        theme::OK
    };
    let bar = Rect::from_min_size(rect.min, vec2(rect.width() * fraction, rect.height()));
    ui.painter().rect_filled(bar, 3.0, color);
}
