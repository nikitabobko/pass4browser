use super::{ACTIONS_GAP, actions, cancel_button, cancel_pressed};
use eframe::egui::{CentralPanel, ScrollArea, Ui, Vec2, vec2};

pub const SIZE: Vec2 = vec2(400.0, 200.0);
pub const TITLE: &str = "pass4browser error";

/// `true` once the user dismisses the errors
pub fn show(ui: &mut Ui, errors: &[String]) -> bool {
    let close_requested = ui.input(|i| i.viewport().close_requested());
    let dismissed = CentralPanel::default()
        .show(ui, |ui| {
            let mut dismissed = cancel_pressed(ui);
            let actions_height =
                ui.spacing().interact_size.y + ACTIONS_GAP + ui.spacing().item_spacing.y;
            ScrollArea::vertical()
                .auto_shrink(false)
                .max_height(ui.available_height() - actions_height)
                .show(ui, |ui| {
                    for error in errors {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
            actions(ui, |ui| {
                if cancel_button(ui, "Close").clicked() {
                    dismissed = true;
                }
            });
            dismissed
        })
        .inner;
    close_requested || dismissed
}
