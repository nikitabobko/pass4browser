use super::{
    ACTIONS_GAP, Action, Labels, actions, cancel_button, cancel_pressed, command_pressed,
    copy_button, field, icon_button, primary_button, reveal_button, right_aligned, submit_pressed,
};
use crate::login_suggester::LoginSuggester;
use crate::otp;
use crate::secret::Secret;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Frame, Key, Label, Layout, RichText, ScrollArea, TextFormat, TextStyle, Ui,
};
use egui_material_icons::icons::{ICON_ARROW_DROP_DOWN, ICON_SETTINGS};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MIN_RAW_HEIGHT: f32 = 80.0;
const AUTOFILL: &str = "Autofill";
const AUTOFILL_AND_COPY_OTP: &str = "Autofill & copy OTP";

pub struct Account {
    pub path: String,
    pub plaintext: Secret<String>,
    pub login: Secret<String>,
    pub password: Secret<String>,
    /// Logins with the names of the suggesters that found them
    logins: Vec<(Secret<String>, String)>,
    otp_uri: Option<Secret<String>>,
    password_revealed: bool,
    raw_revealed: bool,
    alternatives_open: bool,
}

impl Account {
    pub fn new(
        path: String,
        plaintext: Secret<String>,
        default_suggester: &LoginSuggester,
    ) -> Account {
        let lines = plaintext
            .as_ref()
            .map(|plaintext| plaintext.lines().collect::<Vec<_>>());
        let login = default_suggester.suggest(&path, &lines);
        let mut logins: Vec<(Secret<String>, String)> = login
            .iter()
            .map(|login| (login.clone(), "default".into()))
            .collect();
        for suggester in LoginSuggester::builtins() {
            if let Some(alternative) = suggester.suggest(&path, &lines)
                && !logins
                    .iter()
                    .any(|(login, _)| login.expose_secret() == alternative.expose_secret())
            {
                let name = serde_json::to_value(&suggester).unwrap()["_type"]
                    .as_str()
                    .unwrap()
                    .to_string();
                logins.push((alternative, name));
            }
        }
        Account {
            login: login.unwrap_or_default(),
            password: lines
                .as_ref()
                .map(|lines| lines.first().unwrap_or(&"").to_string()),
            logins,
            otp_uri: lines
                .map(|lines| {
                    lines
                        .into_iter()
                        .find(|line| line.starts_with("otpauth://"))
                        .map(String::from)
                })
                .transpose(),
            password_revealed: false,
            raw_revealed: false,
            alternatives_open: false,
            path,
            plaintext,
        }
    }

    fn otp(&self, now: u64) -> Option<Result<(Secret<String>, u64), String>> {
        self.otp_uri.as_ref().map(|uri| otp::totp(uri, now))
    }

    pub fn otp_code(&self) -> Option<Secret<String>> {
        self.otp(now().as_secs())?.ok().map(|(code, _)| code)
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        copy_otp_on_autofill: bool,
        copied: Option<&'static str>,
    ) -> Option<Action> {
        let mut action = if cancel_pressed(ui) {
            Some(Action::ShowAccountList)
        } else if command_pressed(ui, Key::E) {
            Some(Action::Edit)
        } else {
            submit_pressed(ui).then_some(Action::Autofill)
        };
        let labels = Labels::new(ui, &["login:", "password:", "otp:", "raw:"]);
        let now = now();
        let otp = self.otp(now.as_secs());
        if let Some(Ok((_, expires_at))) = &otp {
            ui.ctx()
                .request_repaint_after(Duration::from_secs(*expires_at).saturating_sub(now));
        }

        labels.row(ui, "login:", |ui| {
            if icon_button(ui, ICON_SETTINGS, "Configure the default login suggester").clicked() {
                action = Some(Action::ConfigureSuggester);
            }
            let toggle = ui.add_enabled_ui(!self.logins.is_empty(), |ui| {
                icon_button(ui, ICON_ARROW_DROP_DOWN, "Other suggested logins")
            });
            if toggle.inner.clicked() {
                self.alternatives_open = !self.alternatives_open;
            }
            ui.add(field(self.login.expose_secret_mut()).font(TextStyle::Monospace));
        });
        if !self.logins.is_empty() && (self.alternatives_open || self.login.is_empty()) {
            labels.indented(ui, |ui| {
                for (login, suggester) in &self.logins {
                    if ui
                        .button(alternative_text(ui, login.expose_secret(), suggester))
                        .clicked()
                    {
                        self.login = login.clone();
                        self.alternatives_open = false;
                    }
                }
            });
        }

        labels.row(ui, "password:", |ui| {
            if reveal_button(ui, self.password_revealed, "Reveal password") {
                self.password_revealed = !self.password_revealed;
            }
            if copy_button(ui, "password", copied, "Copy password") {
                action = Some(Action::CopySecret("password", self.password.clone()));
            }
            ui.add(
                field(self.password.expose_secret_mut())
                    .font(TextStyle::Monospace)
                    .password(!self.password_revealed),
            );
        });

        labels.row(ui, "otp:", |ui| match &otp {
            Some(Ok((code, _))) => {
                if copy_button(ui, "otp", copied, "Copy OTP code") {
                    action = Some(Action::CopySecret("otp", code.clone()));
                }
                ui.add(field(&mut code.expose_secret().as_str()).font(TextStyle::Monospace));
            }
            Some(Err(error_msg)) => {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.colored_label(ui.visuals().error_fg_color, error_msg);
                });
            }
            None => {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.weak("not presented")
                });
            }
        });

        labels.row(ui, "raw:", |ui| {
            if reveal_button(ui, self.raw_revealed, "Reveal the decrypted file") {
                self.raw_revealed = !self.raw_revealed;
            }
            if !self.raw_revealed {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.monospace("•".repeat(8))
                });
            }
        });
        if self.raw_revealed {
            let frame = Frame::group(ui.style());
            let spacing = ui.spacing();
            let below = 2.0 * (spacing.interact_size.y + spacing.item_spacing.y)
                + ACTIONS_GAP
                + frame.total_margin().sum().y;
            let height = (ui.available_height() - below).max(MIN_RAW_HEIGHT);
            labels.indented(ui, |ui| {
                frame.show(ui, |ui| {
                    ui.set_min_height(height);
                    let scroll_area = ScrollArea::both().max_height(height).auto_shrink(false);
                    scroll_area.show(ui, |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(self.plaintext.expose_secret().trim_end())
                                    .monospace(),
                            )
                            .extend(),
                        );
                    });
                });
            });
        }

        right_aligned(ui, |ui| {
            let mut copy_otp = copy_otp_on_autofill;
            if ui
                .checkbox(&mut copy_otp, "Copy OTP automatically (if presented)")
                .changed()
            {
                action = Some(Action::SetCopyOtp(copy_otp));
            }
        });

        actions(ui, |ui| {
            let copies_otp = copy_otp_on_autofill && matches!(otp, Some(Ok(_)));
            let label = if copies_otp {
                AUTOFILL_AND_COPY_OTP
            } else {
                AUTOFILL
            };
            if primary_button(ui, label, AUTOFILL_AND_COPY_OTP, "Enter").clicked() {
                action = Some(Action::Autofill);
            }
            if cancel_button(ui).clicked() {
                action = Some(Action::ShowAccountList);
            }
        });
        action
    }
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn alternative_text(ui: &Ui, login: &str, suggester: &str) -> LayoutJob {
    let color = ui.visuals().text_color();
    let mut job = LayoutJob::default();
    job.append(
        login,
        0.0,
        TextFormat::simple(TextStyle::Monospace.resolve(ui.style()), color),
    );
    job.append(
        &format!(" ({suggester})"),
        0.0,
        TextFormat::simple(
            TextStyle::Button.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        ),
    );
    job
}
