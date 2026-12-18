use super::suggester::{Source, SuggesterForm};
use super::{
    ACTIONS_GAP, Action, ICON_BUTTON_SIZE, Labels, actions, cancel_button, cancel_pressed,
    command_pressed, copy_button, field, icon_button, icon_slot, primary_button, reveal_button,
    star_button, submit_pressed,
};
use crate::config::Config;
use crate::login_suggester::SuggesterKind;
use crate::otp;
use crate::protocol::{FieldKind, Page};
use crate::secret::Secret;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Button, Color32, Frame, Key, Label, Layout, Modifiers, Popup, PopupCloseBehavior, Rect,
    RectAlign, RichText, ScrollArea, Sense, Shape, TextFormat, TextStyle, Ui, Vec2, pos2, vec2,
};
use egui_material_icons::icons::ICON_TUNE;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MIN_RAW_HEIGHT: f32 = 80.0;
const FIELDS: [FieldKind; 3] = [FieldKind::Login, FieldKind::Password, FieldKind::Otp];
const TAB_PADDING: Vec2 = vec2(12.0, 6.0);
const TAB_GAP: f32 = 2.0;
const TAB_INACTIVE_DROP: f32 = 3.0;
const COUNTDOWN_WARNING_SECS: u64 = 5;

pub struct Account {
    pub path: String,
    pub plaintext: Secret,
    pub login: Secret,
    pub password: Secret,
    /// The field that the autofill view of the account fills
    pub field: FieldKind,
    filled: Vec<FieldKind>,
    rows: Vec<Row>,
    default_suggester: SuggesterKind,
    /// The row whose settings popup is open
    form: Option<(usize, SuggesterForm)>,
    otp_uri: Option<Secret>,
    password_revealed: bool,
    raw_revealed: bool,
}

impl Account {
    pub fn new(path: String, plaintext: Secret, config: &Config) -> Account {
        let lines = plaintext
            .as_ref()
            .map(|plaintext| plaintext.lines().collect::<Vec<_>>());
        let default_suggester = config.login_suggesters.default;
        let mut rows: Vec<Row> = config
            .login_suggesters
            .all()
            .into_iter()
            .map(|suggester| Row {
                login: suggester.suggest(&path, &lines),
                source: Source::Suggester(suggester),
            })
            .collect();
        let default_login = rows.iter().find_map(|row| match &row.source {
            Source::Suggester(suggester) if suggester.kind() == default_suggester => {
                row.login.clone()
            }
            _ => None,
        });
        let fallback_login = &config.global_fallback_login;
        let fallback = Row {
            login: (!fallback_login.is_empty()).then(|| Secret::new(fallback_login.clone())),
            source: Source::Fallback(fallback_login.clone()),
        };
        let login = default_login.or_else(|| fallback.login.clone());
        rows.push(fallback);
        Account {
            login: login.unwrap_or_default(),
            password: lines
                .as_ref()
                .map(|lines| lines.first().unwrap_or(&"").to_string()),
            field: FieldKind::Login,
            filled: Vec::new(),
            rows,
            default_suggester,
            form: None,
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
            path,
            plaintext,
        }
    }

    pub fn with_first_field(mut self, page: &Page) -> Account {
        let on_page = FIELDS
            .into_iter()
            .filter(|field| page.fields.contains(field));
        self.field = page
            .anchor
            .into_iter()
            .chain(on_page)
            .chain(FIELDS)
            .find(|&field| self.has(field))
            .unwrap_or(FieldKind::Login);
        self
    }

    pub fn keep_progress(mut self, previous: &Account) -> Account {
        self.field = previous.field;
        self.filled = previous.filled.clone();
        self
    }

    pub fn mark_filled(&mut self) {
        if !self.filled.contains(&self.field) {
            self.filled.push(self.field);
        }
    }

    pub fn next_unfilled_field(&self) -> Option<FieldKind> {
        let current = FIELDS.iter().position(|&field| field == self.field)?;
        (1..FIELDS.len())
            .map(|offset| FIELDS[(current + offset) % FIELDS.len()])
            .find(|&field| self.has(field) && !self.filled.contains(&field))
    }

    fn has(&self, field: FieldKind) -> bool {
        match field {
            FieldKind::Login => !self.login.is_empty(),
            FieldKind::Password => !self.password.is_empty(),
            FieldKind::Otp => self.otp_uri.is_some(),
        }
    }

    /// The value of `field` for autofill, `None` when there is nothing to fill
    pub fn value(&self) -> Result<Option<Secret>, String> {
        let value = match self.field {
            FieldKind::Login => Some(self.login.clone()),
            FieldKind::Password => Some(self.password.clone()),
            FieldKind::Otp => self.otp(now().as_secs()).transpose()?.map(|(code, _)| code),
        };
        Ok(value.filter(|value| !value.is_empty()))
    }

    pub fn otp_error(&self) -> Option<String> {
        self.otp(now().as_secs())?.err()
    }

    fn otp(&self, now: u64) -> Option<Result<(Secret, u64), String>> {
        self.otp_uri.as_ref().map(|uri| otp::totp(uri, now))
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        origin_moved: bool,
        copied: Option<&'static str>,
    ) -> Option<Action> {
        let mut action = if self.form.is_some() {
            None
        } else if cancel_pressed(ui) {
            Some(Action::Back)
        } else if command_pressed(ui, Key::E) {
            Some(Action::Edit)
        } else {
            submit_pressed(ui).then_some(Action::Autofill)
        };
        self.show_tabs(ui);
        let labels = Labels::new(ui, &["login:", "password:", "otp:", "raw:"]);
        let autofill = if origin_moved {
            "Autofill anyway".to_string()
        } else {
            format!("Autofill {}", self.field.name())
        };
        action = match self.field {
            FieldKind::Login => self.show_login(ui, labels, copied),
            FieldKind::Password => self.show_password(ui, labels, copied),
            FieldKind::Otp => self.show_otp(ui, labels, copied),
        }
        .or(action);
        self.show_raw(ui, labels);
        actions(ui, |ui| {
            if primary_button(ui, &autofill, "Enter").clicked() {
                action = Some(Action::Autofill);
            }
            if cancel_button(ui, "Cancel").clicked() {
                action = Some(Action::Back);
            }
        });
        action
    }

    fn switch_tabs_by_keyboard(&mut self, ui: &mut Ui) {
        let backward = ui.input_mut(|i| {
            if i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                Some(true)
            } else {
                i.consume_key(Modifiers::CTRL, Key::Tab).then_some(false)
            }
        });
        if let Some(backward) = backward {
            let current = FIELDS.iter().position(|&field| field == self.field);
            let next = (1..FIELDS.len())
                .map(|offset| {
                    let offset = if backward {
                        FIELDS.len() - offset
                    } else {
                        offset
                    };
                    FIELDS[(current.unwrap_or(0) + offset) % FIELDS.len()]
                })
                .find(|&field| self.tab_enabled(field));
            if let Some(next) = next {
                self.select_tab(next);
            }
        }
    }

    fn show_tabs(&mut self, ui: &mut Ui) {
        self.switch_tabs_by_keyboard(ui);
        let height = ui.spacing().interact_size.y + TAB_PADDING.y;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let visuals = ui.visuals().clone();
        let stroke = visuals.widgets.noninteractive.bg_stroke;
        let font = TextStyle::Button.resolve(ui.style());
        let mut left = bar.left();
        let mut selected = None;
        for field in FIELDS {
            let text = match field {
                FieldKind::Login => "Login",
                FieldKind::Password => "Password",
                FieldKind::Otp => "OTP",
            };
            let galley =
                ui.painter()
                    .layout_no_wrap(text.into(), font.clone(), Color32::PLACEHOLDER);
            let width = galley.size().x + 2.0 * TAB_PADDING.x;
            let rect = Rect::from_min_size(pos2(left, bar.top()), vec2(width, height));
            left = rect.right() + TAB_GAP;
            let enabled = self.tab_enabled(field);
            let mut tab = ui.interact(rect, ui.scope_id().with(field.name()), Sense::click());
            if !enabled {
                tab = tab.on_hover_text("The account has no otpauth:// line");
            }
            if enabled && tab.clicked() {
                self.select_tab(field);
            }
            let painter = ui.painter();
            let color = if self.field == field {
                selected = Some(rect);
                visuals.strong_text_color()
            } else {
                let fill = if enabled && tab.hovered() {
                    visuals.widgets.hovered.weak_bg_fill
                } else {
                    visuals.faint_bg_color
                };
                let background = rect.with_min_y(rect.top() + TAB_INACTIVE_DROP);
                painter.rect_filled(
                    background.with_max_y(bar.bottom() - stroke.width),
                    0.0,
                    fill,
                );
                if enabled {
                    visuals.weak_text_color()
                } else {
                    visuals.weak_text_color().gamma_multiply(0.5)
                }
            };
            let text_pos = rect.center() - galley.size() / 2.0;
            painter.galley(text_pos, galley, color);
        }
        let y = bar.bottom() - stroke.width / 2.0;
        let outline = match selected {
            Some(tab) => {
                let tab = tab.shrink2(vec2(stroke.width / 2.0, 0.0));
                let top = tab.top() + stroke.width / 2.0;
                vec![
                    pos2(bar.left(), y),
                    pos2(tab.left(), y),
                    pos2(tab.left(), top),
                    pos2(tab.right(), top),
                    pos2(tab.right(), y),
                    pos2(bar.right(), y),
                ]
            }
            None => vec![pos2(bar.left(), y), pos2(bar.right(), y)],
        };
        ui.painter().add(Shape::line(outline, stroke));
    }

    fn tab_enabled(&self, field: FieldKind) -> bool {
        field != FieldKind::Otp || self.otp_uri.is_some()
    }

    fn select_tab(&mut self, field: FieldKind) {
        if self.field != field {
            self.field = field;
            self.form = None;
        }
    }

    fn show_login(
        &mut self,
        ui: &mut Ui,
        labels: Labels,
        copied: Option<&'static str>,
    ) -> Option<Action> {
        let mut action = None;
        labels.row(ui, "login:", |ui| {
            if copy_button(ui, "login", copied, "Copy login") {
                action = Some(Action::CopySecret("login", self.login.clone()));
            }
            ui.add(field(self.login.expose_secret_mut()).font(TextStyle::Monospace));
        });
        labels.indented(ui, |ui| {
            for index in 0..self.rows.len() {
                action = self.show_row(ui, index).or(action);
            }
            action
        })
    }

    fn show_row(&mut self, ui: &mut Ui, index: usize) -> Option<Action> {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut action = None;
            let row = &self.rows[index];
            let name = row.source.name();
            if row.source.configurable() {
                let tune = icon_button(ui, ICON_TUNE, &format!("Configure {name}"));
                let editing = matches!(&self.form, Some((editing, _)) if *editing == index);
                if tune.clicked() {
                    self.form = if editing {
                        None
                    } else {
                        SuggesterForm::new(&row.source).map(|form| (index, form))
                    };
                }
                if let Some((editing, form)) = &mut self.form
                    && *editing == index
                {
                    let mut open = true;
                    action = Popup::from_response(&tune)
                        .open_bool(&mut open)
                        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                        .align(RectAlign::BOTTOM_END)
                        .show(|ui| form.show(ui))
                        .and_then(|response| response.inner);
                    if !open {
                        self.form = None;
                    }
                }
            } else {
                icon_slot(ui);
            }
            match &row.source {
                Source::Suggester(suggester) => {
                    let kind = suggester.kind();
                    let default = kind == self.default_suggester;
                    let hover = if default {
                        "The default login suggester"
                    } else {
                        "Make the default login suggester"
                    };
                    if star_button(ui, default, hover) && !default {
                        action = Some(Action::SetDefaultSuggester(kind));
                    }
                }
                Source::Fallback(_) => icon_slot(ui),
            }
            let missing = match &row.source {
                Source::Suggester(_) => "not found",
                Source::Fallback(_) => "not set",
            };
            let login = row
                .login
                .as_ref()
                .map(|login| login.expose_secret().as_str());
            let text = alternative_text(ui, login, missing, name);
            let clicked = ui
                .with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    ui.add_enabled(login.is_some(), Button::new(text))
                })
                .inner
                .clicked();
            if clicked && let Some(login) = &row.login {
                self.login = login.clone();
            }
            action
        })
        .inner
    }

    fn show_password(
        &mut self,
        ui: &mut Ui,
        labels: Labels,
        copied: Option<&'static str>,
    ) -> Option<Action> {
        let mut action = None;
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
        action
    }

    fn show_otp(
        &self,
        ui: &mut Ui,
        labels: Labels,
        copied: Option<&'static str>,
    ) -> Option<Action> {
        let now = now();
        let otp = self.otp(now.as_secs())?;
        if otp.is_ok() {
            ui.ctx()
                .request_repaint_after(Duration::from_secs(now.as_secs() + 1) - now);
        }
        let mut action = None;
        labels.row(ui, "otp:", |ui| match &otp {
            Ok((code, expires_at)) => {
                if copy_button(ui, "otp", copied, "Copy OTP code") {
                    action = Some(Action::CopySecret("otp", code.clone()));
                }
                countdown(ui, expires_at - now.as_secs());
                ui.add(field(&mut code.expose_secret().as_str()).font(TextStyle::Monospace));
            }
            Err(_) => {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.weak("invalid")
                });
            }
        });
        action
    }

    fn show_raw(&mut self, ui: &mut Ui, labels: Labels) {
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
            let below = spacing.interact_size.y
                + spacing.item_spacing.y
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
    }
}

struct Row {
    source: Source,
    login: Option<Secret>,
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn countdown(ui: &mut Ui, remaining: u64) {
    let visuals = ui.visuals();
    let color = if remaining <= COUNTDOWN_WARNING_SECS {
        visuals.error_fg_color
    } else {
        visuals.weak_text_color()
    };
    let font = TextStyle::Monospace.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(format!("{remaining}s"), font.clone(), color);
    let min_width = ui
        .painter()
        .layout_no_wrap("00s".into(), font, color)
        .size()
        .x;
    let size = vec2(galley.size().x.max(min_width), ICON_BUTTON_SIZE);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.on_hover_text(format!("The code changes in {remaining} s"));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

fn alternative_text(ui: &Ui, login: Option<&str>, missing: &str, source: &str) -> LayoutJob {
    let weak = TextFormat::simple(
        TextStyle::Button.resolve(ui.style()),
        ui.visuals().weak_text_color(),
    );
    let mut job = LayoutJob::default();
    match login {
        Some(login) => job.append(
            login,
            0.0,
            TextFormat::simple(
                TextStyle::Monospace.resolve(ui.style()),
                ui.visuals().text_color(),
            ),
        ),
        None => job.append(missing, 0.0, weak.clone()),
    }
    job.append(&format!(" ({source})"), 0.0, weak);
    job
}
