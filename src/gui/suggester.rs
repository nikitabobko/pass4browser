use super::{Action, Labels, actions, cancel_button, field, primary_button, submit_pressed};
use crate::login_suggester::{FieldByKey, LineFormat, LoginSuggester, SecondLine};
use eframe::egui::{Align, Layout, Ui};

const WIDTH: f32 = 320.0;

const FORMATS: [(LineFormat, &str); 2] = [
    (LineFormat::KeyValue, "Key-value: login: john@doe.org"),
    (LineFormat::Verbatim, "Verbatim: john@doe.org"),
];

pub enum Source {
    Suggester(LoginSuggester),
    Fallback(String),
}

impl Source {
    pub fn name(&self) -> &'static str {
        match self {
            Source::Suggester(suggester) => suggester.kind().name(),
            Source::Fallback(_) => "fallback",
        }
    }

    pub fn configurable(&self) -> bool {
        !matches!(
            self,
            Source::Suggester(LoginSuggester::FileName | LoginSuggester::ParentDirName)
        )
    }
}

enum Draft {
    Keys(String),
    Format(LineFormat),
    FallbackLogin(String),
}

pub struct SuggesterForm {
    draft: Draft,
    focus_requested: bool,
}

impl SuggesterForm {
    pub fn new(source: &Source) -> Option<SuggesterForm> {
        let draft = match source {
            Source::Suggester(LoginSuggester::FileName | LoginSuggester::ParentDirName) => {
                return None;
            }
            Source::Suggester(LoginSuggester::FieldByKey(FieldByKey { keys })) => {
                Draft::Keys(keys.join(", "))
            }
            Source::Suggester(LoginSuggester::SecondLine(SecondLine { format })) => {
                Draft::Format(*format)
            }
            Source::Fallback(login) => Draft::FallbackLogin(login.clone()),
        };
        Some(SuggesterForm {
            draft,
            focus_requested: true,
        })
    }

    fn save(&self) -> Action {
        match &self.draft {
            Draft::Keys(keys) => Action::SaveSuggester(LoginSuggester::FieldByKey(FieldByKey {
                keys: keys
                    .split(',')
                    .map(|key| key.trim().to_string())
                    .filter(|key| !key.is_empty())
                    .collect(),
            })),
            Draft::Format(format) => {
                Action::SaveSuggester(LoginSuggester::SecondLine(SecondLine { format: *format }))
            }
            Draft::FallbackLogin(login) => Action::SaveFallbackLogin(login.trim().to_string()),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Action> {
        ui.set_width(WIDTH);
        let mut action = submit_pressed(ui).then(|| self.save());
        let focus = std::mem::take(&mut self.focus_requested);
        match &mut self.draft {
            Draft::Keys(keys) => {
                let labels = Labels::new(ui, &["keys:"]);
                labels.row(ui, "keys:", |ui| {
                    let hint = "login, user, email (separated by comma)";
                    let response = ui.add(field(keys).hint_text(hint));
                    if focus {
                        response.request_focus();
                    }
                });
            }
            Draft::Format(format) => {
                let labels = Labels::new(ui, &["format:"]);
                labels.row(ui, "format:", |ui| {
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                        for (option, label) in FORMATS {
                            ui.radio_value(format, option, label);
                        }
                    });
                });
            }
            Draft::FallbackLogin(login) => {
                let labels = Labels::new(ui, &["login:"]);
                labels.row(ui, "login:", |ui| {
                    let hint = "used when the default finds nothing";
                    let response = ui.add(field(login).hint_text(hint));
                    if focus {
                        response.request_focus();
                    }
                });
            }
        }
        actions(ui, |ui| {
            if primary_button(ui, "Save", "Enter").clicked() {
                action = Some(self.save());
            }
            if cancel_button(ui, "Cancel").clicked() {
                ui.close();
            }
        });
        if action.is_some() {
            ui.close();
        }
        action
    }
}
