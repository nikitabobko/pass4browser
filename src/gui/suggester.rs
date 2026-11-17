use super::{
    Action, Labels, actions, cancel_button, cancel_pressed, field, primary_button, submit_pressed,
};
use crate::login_suggester::{LineFormat, LoginSuggester};
use eframe::egui::{ComboBox, Ui};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    FileName,
    ParentDirName,
    FieldByKey,
    SecondLine,
}

const KINDS: [(Kind, &str); 4] = [
    (Kind::FileName, "File name: example.org/john@doe.org"),
    (
        Kind::ParentDirName,
        "Parent directory name: example.org/john@doe.org/password",
    ),
    (Kind::FieldByKey, "Field in the file, found by key"),
    (Kind::SecondLine, "Second line of the file"),
];

const FORMATS: [(LineFormat, &str); 2] = [
    (LineFormat::KeyValue, "Key-value: login: john@doe.org"),
    (LineFormat::Verbatim, "Verbatim: john@doe.org"),
];

pub struct SuggesterForm {
    kind: Kind,
    keys: String,
    format: LineFormat,
    fallback_login: String,
}

impl SuggesterForm {
    pub fn new(suggester: &LoginSuggester) -> SuggesterForm {
        let (kind, keys, format, fallback_login) = match suggester {
            LoginSuggester::FileName => (Kind::FileName, &[][..], LineFormat::default(), ""),
            LoginSuggester::ParentDirName { fallback_login } => (
                Kind::ParentDirName,
                &[][..],
                LineFormat::default(),
                fallback_login.as_str(),
            ),
            LoginSuggester::FieldByKey {
                keys,
                fallback_login,
            } => (
                Kind::FieldByKey,
                keys.as_slice(),
                LineFormat::default(),
                fallback_login.as_str(),
            ),
            LoginSuggester::SecondLine {
                format,
                fallback_login,
            } => (Kind::SecondLine, &[][..], *format, fallback_login.as_str()),
        };
        SuggesterForm {
            kind,
            keys: keys.join(", "),
            format,
            fallback_login: fallback_login.to_string(),
        }
    }

    fn suggester(&self) -> LoginSuggester {
        let fallback_login = self.fallback_login.clone();
        match self.kind {
            Kind::FileName => LoginSuggester::FileName,
            Kind::ParentDirName => LoginSuggester::ParentDirName { fallback_login },
            Kind::FieldByKey => LoginSuggester::FieldByKey {
                keys: self
                    .keys
                    .split(',')
                    .map(|key| key.trim().to_string())
                    .filter(|key| !key.is_empty())
                    .collect(),
                fallback_login,
            },
            Kind::SecondLine => LoginSuggester::SecondLine {
                format: self.format,
                fallback_login,
            },
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = if cancel_pressed(ui) {
            Some(Action::CancelSuggester)
        } else {
            (submit_pressed(ui) && !ui.ctx().any_popup_open())
                .then(|| Action::SaveSuggester(self.suggester()))
        };

        let labels = Labels::new(ui, &["login is:", "keys:", "format:", "fallback login:"]);
        labels.row(ui, "login is:", |ui| {
            combo_box(ui, "suggester-kind", &mut self.kind, &KINDS)
        });
        if self.kind == Kind::FieldByKey {
            labels.row(ui, "keys:", |ui| {
                ui.add(field(&mut self.keys).hint_text("login, user, email (separated by comma)"));
            });
        }
        if self.kind == Kind::SecondLine {
            labels.row(ui, "format:", |ui| {
                combo_box(ui, "suggester-format", &mut self.format, &FORMATS)
            });
        }
        if self.kind != Kind::FileName {
            labels.row(ui, "fallback login:", |ui| {
                ui.add(field(&mut self.fallback_login));
            });
        }

        actions(ui, |ui| {
            if primary_button(ui, "Save", "Save", "Enter").clicked() {
                action = Some(Action::SaveSuggester(self.suggester()));
            }
            if cancel_button(ui).clicked() {
                action = Some(Action::CancelSuggester);
            }
        });
        action
    }
}

fn combo_box<T: Copy + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)]) {
    let selected = options
        .iter()
        .find(|(option, _)| option == value)
        .map_or("", |(_, label)| label);
    ComboBox::from_id_salt(id)
        .selected_text(selected)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(value, *option, *label);
            }
        });
}
