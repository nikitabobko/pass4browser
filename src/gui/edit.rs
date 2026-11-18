use super::account::Account;
use super::account_list::{PathEdit, PathSetting, Paths, footer_panel, path_row};
use super::{
    ACTIONS_GAP, Action, COMMAND_KEY, Labels, actions, cancel_button, cancel_pressed,
    command_pressed, field, primary_button,
};
use crate::generate_password;
use crate::secret::Secret;
use eframe::egui::{Align, Button, Id, Key, Layout, ScrollArea, TextEdit, TextStyle, Ui, vec2};

const SAVE: &str = "Save & commit";
const FOOTER_SPACER: f32 = 8.0;

pub struct EditForm {
    /// `None` for a new account
    pub original_path: Option<String>,
    pub path: String,
    pub content: Secret<String>,
    pub saving: bool,
    editing_git_path: Option<PathEdit>,
    focus_content: bool,
}

impl EditForm {
    pub fn new(account: &Account) -> EditForm {
        EditForm {
            original_path: Some(account.path.clone()),
            path: account.path.clone(),
            content: account.plaintext.clone(),
            saving: false,
            editing_git_path: None,
            focus_content: true,
        }
    }

    pub fn new_account(path: String) -> EditForm {
        EditForm {
            original_path: None,
            path,
            content: Secret::default(),
            saving: false,
            editing_git_path: None,
            focus_content: true,
        }
    }

    fn regenerate_first_line(&mut self) -> Option<Action> {
        match generate_password::generate_password() {
            Ok(password) => {
                self.content = password.and_then(|password| {
                    self.content.as_ref().map(|content| {
                        let rest = content.split_once('\n').map_or("", |(_, rest)| rest);
                        format!("{password}\n{rest}")
                    })
                });
                None
            }
            Err(e) => Some(Action::Error(format!("failed to generate a password: {e}"))),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, paths: &Paths) -> Option<Action> {
        let content_id = Id::unique("edit-content");
        let mut action = None;
        if !self.saving {
            if cancel_pressed(ui) {
                action = Some(Action::CancelEdit);
            } else if command_pressed(ui, Key::R) {
                action = self.regenerate_first_line();
            } else if command_pressed(ui, Key::Enter) {
                action = Some(Action::SaveEdit);
            }
        }

        let git_action = footer_panel(ui, "edit-footer", |ui| {
            let labels = Labels::new(ui, &["git path:"]);
            path_row(
                ui,
                &mut self.editing_git_path,
                labels,
                PathSetting::Git,
                "git path:",
                &paths.git,
                "Edit git path",
            )
        });

        let labels = Labels::new(ui, &["Path:"]);
        labels.row(ui, "Path:", |ui| {
            ui.weak(".gpg");
            ui.add(field(&mut self.path));
        });
        let regenerate = ui
            .horizontal(|ui| {
                ui.label("Content:");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let regenerate = Button::new("Regenerate first line")
                        .shortcut_text(format!("{COMMAND_KEY}+R"));
                    ui.add_enabled(!self.saving, regenerate).clicked()
                })
                .inner
            })
            .inner;
        if regenerate {
            action = self.regenerate_first_line();
        }

        let spacing = ui.spacing();
        let below = spacing.interact_size.y + spacing.item_spacing.y + ACTIONS_GAP + FOOTER_SPACER;
        let height = (ui.available_height() - below).max(spacing.interact_size.y);
        ScrollArea::vertical()
            .id_salt("edit-content-scroll")
            .max_height(height)
            .auto_shrink(false)
            .show(ui, |ui| {
                let content = TextEdit::multiline(self.content.expose_secret_mut())
                    .id(content_id)
                    .font(TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .min_size(vec2(0.0, height));
                let response = ui.add(content);
                if std::mem::take(&mut self.focus_content) {
                    response.request_focus();
                }
            });

        actions(ui, |ui| {
            ui.add_enabled_ui(!self.saving, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, SAVE, SAVE, &format!("{COMMAND_KEY}+Enter")).clicked() {
                        action = Some(Action::SaveEdit);
                    }
                    if cancel_button(ui).clicked() {
                        action = Some(Action::CancelEdit);
                    }
                    if self.saving {
                        ui.spinner();
                    }
                });
            });
        });
        action.or(git_action)
    }
}
