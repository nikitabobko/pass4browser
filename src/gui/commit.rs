use super::Action;
use super::widgets::{ACTIONS_GAP, actions, primary_button, submit_pressed};
use eframe::egui::{ScrollArea, TextEdit, TextStyle, Ui, vec2};

#[derive(Default)]
pub struct CommitView {
    /// `None` while git is running
    pub exit_code: Option<String>,
    pub stdout: String,
    pub stderr: String,
}

impl CommitView {
    pub fn show(&self, ui: &mut Ui) -> Option<Action> {
        let done = self.exit_code.is_some();
        let mut action = (done && submit_pressed(ui)).then_some(Action::Back);

        ui.horizontal(|ui| {
            ui.label("git commit exit code:");
            match &self.exit_code {
                Some(exit_code) => ui.monospace(exit_code),
                None => ui.spinner(),
            }
        });

        let spacing = ui.spacing();
        let label = ui.text_style_height(&TextStyle::Body) + spacing.item_spacing.y;
        let below = spacing.interact_size.y + spacing.item_spacing.y + ACTIONS_GAP;
        let height = ((ui.available_height() - below) / 2.0 - label - spacing.item_spacing.y)
            .max(spacing.interact_size.y);
        output(ui, "stdout:", &self.stdout, height);
        output(ui, "stderr:", &self.stderr, height);

        actions(ui, |ui| {
            ui.add_enabled_ui(done, |ui| {
                if primary_button(ui, "Done", "Enter").clicked() {
                    action = Some(Action::Back);
                }
            });
        });
        action
    }
}

fn output(ui: &mut Ui, label: &str, mut text: &str, height: f32) {
    ui.label(label);
    ScrollArea::vertical()
        .id_salt(label)
        .max_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            let output = TextEdit::multiline(&mut text)
                .font(TextStyle::Monospace)
                .desired_width(f32::INFINITY)
                .min_size(vec2(0.0, height));
            ui.add(output);
        });
}
