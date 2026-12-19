use super::widgets::ICON_SIZE;
use super::window::{keep_on_top, window_below, window_id};
use super::{App, INDICATOR_SIZE, TITLE, View, WINDOW_GAP, close_session};
use crate::mouse_pointer;
use eframe::egui::{
    self, Align, Button, CentralPanel, CursorIcon, Layout, Pos2, Rect, Ui, ViewportCommand,
    ViewportId, pos2,
};
use egui_material_icons::icons::ICON_CLOSE;
use std::time::{Duration, Instant};

const INDICATOR_OPACITY: f32 = 0.85;
const POINTER_GAP: f32 = 12.0;
const BACKGROUND_TIMEOUT: Duration = Duration::from_secs(30);

impl App {
    pub fn place_indicator(&mut self, ctx: &egui::Context) {
        if let Some(pointer) = locate_mouse_pointer(ctx) {
            let max = (pointer.screen.max - INDICATOR_SIZE).max(pointer.screen.min);
            let position = pos2(
                pointer.position.x - INDICATOR_SIZE.x / 2.0,
                pointer.position.y + POINTER_GAP,
            )
            .clamp(pointer.screen.min, max);
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(position));
            self.position = Some(position);
        }
        keep_on_top(ctx);
    }

    fn move_indicator(&mut self, position: Pos2, ctx: &egui::Context) {
        self.position = Some(position);
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::OuterPosition(position));
        if let Some(window) = &self.window
            && let Some(rect) = window.outer_rect
        {
            ctx.send_viewport_cmd_to(
                window_id(),
                ViewportCommand::OuterPosition(window_below(position, rect.width())),
            );
        }
    }

    pub fn seconds_left(&mut self, ctx: &egui::Context) -> Option<u64> {
        let idle = self.hideable() && !self.window.as_ref().is_some_and(|window| window.focused);
        if !idle {
            self.idle_since = None;
            return None;
        }
        let left = BACKGROUND_TIMEOUT
            .saturating_sub(self.idle_since.get_or_insert_with(Instant::now).elapsed());
        if left.is_zero() {
            close_session(ctx);
        }
        ctx.request_repaint_after(Duration::from_nanos(left.subsec_nanos().into()));
        Some(left.as_secs_f64().ceil() as u64)
    }

    pub fn show_indicator(&mut self, ui: &mut Ui, seconds_left: Option<u64>) {
        let ready = !self.window_shown()
            && self
                .awaited_field()
                .is_some_and(|field| self.page.fields.contains(&field));
        let status = match (&self.view, &self.account) {
            (View::Autofill, Some(account)) => format!("Next: {}", account.field.name()),
            _ => TITLE.to_string(),
        };
        let visuals = ui.visuals().clone();
        let (fill, text_color) = if ready {
            (
                visuals.selection.bg_fill,
                Some(visuals.selection.stroke.color),
            )
        } else {
            (visuals.window_fill, None)
        };
        let pill = egui::Frame::NONE
            .fill(fill.gamma_multiply(INDICATOR_OPACITY))
            .stroke(visuals.window_stroke)
            .corner_radius(INDICATOR_SIZE.y / 2.0)
            .inner_margin(egui::Margin::symmetric(12, 0));
        let mut close = false;
        let response = CentralPanel::default()
            .frame(pill)
            .show(ui, |ui| {
                let background = ui.interact(
                    ui.max_rect(),
                    egui::Id::unique("indicator"),
                    egui::Sense::click_and_drag(),
                );
                ui.style_mut().interaction.selectable_labels = false;
                ui.visuals_mut().override_text_color = text_color;
                ui.horizontal_centered(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close_icon = ICON_CLOSE.outlined().rich_text().size(ICON_SIZE);
                        close = ui
                            .add(Button::new(close_icon).frame(false))
                            .on_hover_text("End the session")
                            .clicked();
                        if let Some(seconds) = seconds_left {
                            ui.weak(format!("{seconds}s"));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(status).truncate());
                        });
                    });
                });
                background
            })
            .inner;
        let ctx = ui.ctx().clone();
        if close {
            close_session(&ctx);
        } else if response.drag_started() {
            match (self.position, locate_mouse_pointer(&ctx)) {
                (Some(position), Some(pointer)) => {
                    self.indicator_grab = Some(pointer.position - position);
                }
                _ => ctx.send_viewport_cmd(ViewportCommand::StartDrag),
            }
        } else if response.clicked() {
            self.open_window(&ctx);
        }
        if response.dragged()
            && let Some(grab) = self.indicator_grab
            && let Some(pointer) = locate_mouse_pointer(&ctx)
        {
            self.move_indicator(pointer.position - grab, &ctx);
        }
        if response.drag_stopped() {
            self.indicator_grab = None;
        }
        if response.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
    }
}

pub fn indicator_above(window: Rect) -> Pos2 {
    pos2(
        window.center().x - INDICATOR_SIZE.x / 2.0,
        window.min.y - INDICATOR_SIZE.y - WINDOW_GAP,
    )
}

pub fn locate_mouse_pointer(ctx: &egui::Context) -> Option<mouse_pointer::MousePointer> {
    let pixels_per_point = ctx
        .input_for(ViewportId::ROOT, |i| i.viewport().native_pixels_per_point)
        .unwrap_or(1.0);
    mouse_pointer::locate(pixels_per_point)
}
