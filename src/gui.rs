mod account;
mod account_list;
mod commit;
mod edit;
mod error_window;
mod suggester;

use crate::config::Config;
use crate::login_suggester::LoginSuggester;
use crate::protocol::{self, FieldKind, FillOutcome, Incoming, Outgoing, Page};
use crate::secret::Secret;
use crate::{Result, clipboard, mouse_pointer, password_store};
use account::Account;
use account_list::{AccountList, PathSetting, Paths};
use commit::CommitView;
use edit::EditForm;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, CornerRadius, IconData, Key, Layout, Modifiers,
    Response, Style, TextEdit, TextFormat, TextStyle, TextWrapMode, Ui, Vec2, ViewportBuilder,
    ViewportCommand, ViewportId, WidgetText, pos2, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_CHECK, ICON_CONTENT_COPY, ICON_VISIBILITY, ICON_VISIBILITY_OFF,
};
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use suggester::SuggesterForm;

const WINDOW_SIZE: Vec2 = vec2(440.0, 480.0);
const POINTER_GAP: f32 = 12.0;
const COPIED_FEEDBACK: Duration = Duration::from_secs(1);
const REOPEN_TIMEOUT: Duration = Duration::from_secs(30);
const ICON_SIZE: f32 = 16.0;
const ICON_BUTTON_SIZE: f32 = 24.0;
const ACTIONS_GAP: f32 = 4.0;
const UNEXPECTED_START: &str = "unexpected `start`";
const ICON_PNG: &[u8] = if cfg!(target_os = "macos") {
    include_bytes!("gui/macos-icon.png")
} else {
    include_bytes!("../extension/icons/icon-128.png")
};
const COMMAND_KEY: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

pub fn run(page: Page, config: Result<Config>) -> Result {
    let icon = Arc::new(eframe::icon_data::from_png_bytes(ICON_PNG)?);
    let options = eframe::NativeOptions {
        viewport: viewport("pass4browser", WINDOW_SIZE, icon.clone()),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    egui_material_icons::initialize(&ctx);
    ctx.all_styles_mut(square_corners);
    let (events_tx, events) = mpsc::channel();
    spawn_stdin_reader(ctx.clone(), events_tx.clone());
    let error_viewport = viewport(error_window::TITLE, error_window::SIZE, icon);
    let mut app = App::new(page, config, events_tx, events, error_viewport);
    let mut ready = Some(Outgoing::Ready {
        v: protocol::VERSION,
    });
    loop {
        app.placed = false;
        app.reopen_on = None;
        eframe::run_native_ext(
            "pass4browser",
            options.clone(),
            Some(ctx.clone()),
            Box::new(|_| {
                if let Some(ready) = ready.take() {
                    send(&ready)?;
                }
                Ok(Box::new(Window(&mut app)))
            }),
        )?;
        if let Some(failure) = app.failure.take() {
            return Err(failure.into());
        }
        if !app.wait_for_reopen()? {
            return Ok(());
        }
        send(&Outgoing::Reopened)?;
    }
}

/// For the errors that end the session, when there is no window to report them in
pub fn show_error(error: &str) -> Result {
    let icon = Arc::new(eframe::icon_data::from_png_bytes(ICON_PNG)?);
    let options = eframe::NativeOptions {
        viewport: viewport(error_window::TITLE, error_window::SIZE, icon),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    ctx.all_styles_mut(square_corners);
    let errors = [error.to_string()];
    eframe::run_native_ext(
        "pass4browser",
        options,
        Some(ctx),
        Box::new(|_| Ok(Box::new(ErrorWindow(&errors)))),
    )?;
    Ok(())
}

fn viewport(title: &str, size: Vec2, icon: Arc<IconData>) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(title)
        .with_app_id("pass4browser")
        .with_inner_size(size)
        .with_icon(icon)
        .with_window_level(egui::WindowLevel::AlwaysOnTop)
}

fn square_corners(style: &mut Style) {
    let visuals = &mut style.visuals;
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.menu_corner_radius = CornerRadius::ZERO;
    let widgets = &mut visuals.widgets;
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = CornerRadius::ZERO;
    }
}

fn send(message: &Outgoing) -> io::Result<()> {
    protocol::write(&mut io::stdout().lock(), message)
}

enum Event {
    Message(Incoming),
    Disconnected,
    ReadFailed(String),
    Decrypted {
        decryption: u64,
        result: std::result::Result<Secret, String>,
    },
    Saved {
        path: String,
        content: Secret,
        /// `true` if git is going to commit
        result: std::result::Result<bool, String>,
    },
    Committed(std::result::Result<std::process::Output, String>),
}

fn spawn_stdin_reader(ctx: egui::Context, events: Sender<Event>) {
    thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        loop {
            let event = match protocol::read(&mut stdin) {
                Ok(Some(message)) => Event::Message(message),
                Ok(None) => Event::Disconnected,
                Err(e) => Event::ReadFailed(e.to_string()),
            };
            let last = !matches!(event, Event::Message(_));
            let _ = events.send(event);
            ctx.request_repaint();
            if last {
                break;
            }
        }
    });
}

pub enum Action {
    Open(String),
    ShowAccountList,
    Autofill,
    ConfigureSuggester,
    SaveSuggester(LoginSuggester),
    CancelSuggester,
    SetPath(PathSetting, String),
    CopyNonSecret(&'static str, String),
    CopySecret(&'static str, Secret),
    Edit,
    AddAccount,
    CancelEdit,
    SaveEdit,
    FinishCommit,
    Error(String),
}

enum View {
    AccountList,
    Decrypting(String),
    Autofill(Account),
    Suggester(Account, SuggesterForm),
    /// The entry to return to on Cancel, `None` when adding an account
    Edit(Option<Account>, EditForm),
    /// The view to return to on Done
    Commit(Box<View>, CommitView),
}

struct App {
    page: Page,
    fill_origin: String,
    /// The origin that the last fill was refused for, so that the next one can go there anyway
    moved_origin: Option<String>,
    config: Config,
    paths: Paths,
    events_tx: Sender<Event>,
    events: Receiver<Event>,
    account_list: AccountList,
    view: View,
    errors: Vec<String>,
    error_viewport: ViewportBuilder,
    /// The error that ends the session once the window closes
    failure: Option<String>,
    notice: String,
    decryption: u64,
    last_fill: u64,
    pending_fill: Option<(u64, FieldKind)>,
    copied: Option<(&'static str, Instant)>,
    placed: bool,
    /// The field that brings the window back after it closes
    reopen_on: Option<FieldKind>,
}

impl App {
    fn new(
        page: Page,
        config: Result<Config>,
        events_tx: Sender<Event>,
        events: Receiver<Event>,
        error_viewport: ViewportBuilder,
    ) -> App {
        let (config, config_error) = match config {
            Ok(config) => (config, None),
            Err(e) => (Config::default(), Some(e)),
        };
        let mut app = App {
            page,
            fill_origin: String::new(),
            moved_origin: None,
            paths: Paths::detect(&config),
            config,
            events_tx,
            events,
            account_list: AccountList::default(),
            view: View::AccountList,
            errors: Vec::new(),
            error_viewport,
            failure: None,
            notice: String::new(),
            decryption: 0,
            last_fill: 0,
            pending_fill: None,
            copied: None,
            placed: false,
            reopen_on: None,
        };
        if let Some(e) = config_error {
            app.report(format!("Using the default config: {e}"));
        }
        app.load_entries();
        app
    }

    fn report(&mut self, error: impl ToString) {
        self.errors.push(error.to_string());
    }

    fn fail(&mut self, error: impl ToString, ctx: &egui::Context) {
        self.failure = Some(error.to_string());
        self.close(ctx);
    }

    fn load_entries(&mut self) {
        let listed = match self.config.detect_store() {
            Some(store) => password_store::list(&store, self.page.hostname()),
            None => Err("password store not found".into()),
        };
        match listed {
            Ok((list, domain)) => self.account_list.reset(list, domain),
            Err(e) => {
                self.account_list.reset(Vec::new(), String::new());
                self.report(e);
            }
        }
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.report(e);
        }
        self.paths = Paths::detect(&self.config);
    }

    fn show_account_list(&mut self) {
        self.decryption += 1;
        self.view = View::AccountList;
        self.account_list.focus_search();
    }

    fn open(&mut self, path: String, ctx: &egui::Context) {
        let Some(gpg) = self.config.detect_gpg() else {
            self.report("gpg not found");
            return;
        };
        let Some(store) = self.config.detect_store() else {
            self.report("password store not found");
            return;
        };
        self.decryption += 1;
        let decryption = self.decryption;
        self.fill_origin = self.page.origin.clone();
        self.view = View::Decrypting(path.clone());
        let events = self.events_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = password_store::decrypt(&gpg, &store, &path).map_err(|e| e.to_string());
            let _ = events.send(Event::Decrypted { decryption, result });
            ctx.request_repaint();
        });
    }

    fn autofill(&mut self, moved_origin: Option<String>) {
        let View::Autofill(account) = &self.view else {
            return;
        };
        if let Some(origin) = moved_origin {
            self.fill_origin = origin;
        }
        let field = account.field;
        let value = match account.value() {
            Ok(Some(value)) => value,
            Ok(None) => return self.report(format!("The account has no {}", field_name(field))),
            Err(e) => return self.report(e),
        };
        self.last_fill += 1;
        let fill = Outgoing::Fill {
            id: self.last_fill,
            origin: self.fill_origin.clone(),
            field,
            value,
        };
        match send(&fill) {
            Ok(()) => self.pending_fill = Some((self.last_fill, field)),
            Err(e) => self.report(e),
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        self.notice.clear();
        let moved_origin = self.moved_origin.take();
        match action {
            Action::Open(path) => self.open(path, ctx),
            Action::ShowAccountList => self.show_account_list(),
            Action::Autofill => self.autofill(moved_origin),
            Action::ConfigureSuggester => {
                if let View::Autofill(account) =
                    std::mem::replace(&mut self.view, View::AccountList)
                {
                    let form = SuggesterForm::new(&self.config.default_login_suggester);
                    self.view = View::Suggester(account, form);
                }
            }
            Action::CancelSuggester => {
                if let View::Suggester(account, _) =
                    std::mem::replace(&mut self.view, View::AccountList)
                {
                    self.view = View::Autofill(account);
                }
            }
            Action::SaveSuggester(suggester) => {
                self.config.default_login_suggester = suggester;
                self.save_config();
                if let View::Suggester(account, _) =
                    std::mem::replace(&mut self.view, View::AccountList)
                {
                    let field = account.field;
                    let mut account = Account::new(
                        account.path,
                        account.plaintext,
                        &self.config.default_login_suggester,
                    );
                    account.field = field;
                    self.view = View::Autofill(account);
                }
            }
            Action::SetPath(setting, value) => {
                let value = (!value.is_empty()).then(|| value.into());
                match setting {
                    PathSetting::Gpg => self.config.gpg_path = value,
                    PathSetting::Store => self.config.store_dir = value,
                    PathSetting::Git => self.config.git_path = value,
                }
                self.save_config();
                if setting == PathSetting::Store {
                    self.load_entries();
                }
            }
            Action::CopyNonSecret(key, text) => {
                ctx.copy_text(text);
                self.copied = Some((key, Instant::now()));
            }
            Action::CopySecret(key, text) => self.record_copy(key, clipboard::copy_secret(&text)),
            Action::Edit => {
                if let View::Autofill(account) =
                    std::mem::replace(&mut self.view, View::AccountList)
                {
                    let form = EditForm::new(&account);
                    self.view = View::Edit(Some(account), form);
                }
            }
            Action::AddAccount => {
                self.fill_origin = self.page.origin.clone();
                let form = EditForm::new_account(self.account_list.domain().to_string());
                self.view = View::Edit(None, form);
            }
            Action::CancelEdit => match std::mem::replace(&mut self.view, View::AccountList) {
                View::Edit(Some(account), _) => self.view = View::Autofill(account),
                View::Edit(None, _) => self.show_account_list(),
                view => self.view = view,
            },
            Action::SaveEdit => self.save_edit(ctx),
            Action::FinishCommit => {
                if let View::Commit(previous, _) =
                    std::mem::replace(&mut self.view, View::AccountList)
                {
                    self.view = *previous;
                }
            }
            Action::Error(error) => self.report(error),
        }
    }

    fn record_copy(&mut self, key: &'static str, result: Result) {
        match result {
            Ok(()) => self.copied = Some((key, Instant::now())),
            Err(e) => self.report(e),
        }
    }

    fn save_edit(&mut self, ctx: &egui::Context) {
        let View::Edit(_, form) = &mut self.view else {
            return;
        };
        let Some(gpg) = self.config.detect_gpg() else {
            self.report("gpg not found");
            return;
        };
        let Some(store) = self.config.detect_store() else {
            self.report("password store not found");
            return;
        };
        let git = self.config.detect_git();
        let old_path = form.original_path.clone();
        let path = form.path.trim().to_string();
        let content = form.content.clone().map(|mut content| {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content
        });
        form.saving = true;
        let events = self.events_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let (files, message) = match &old_path {
                None => {
                    let message =
                        format!("Add given password for {path} to store using pass4browser.");
                    (vec![format!("{path}.gpg")], message)
                }
                Some(old_path) if *old_path == path => {
                    let message = format!("Edit password for {path} using pass4browser.");
                    (vec![format!("{path}.gpg")], message)
                }
                Some(old_path) => {
                    let message = format!("Rename {old_path} to {path} using pass4browser.");
                    (
                        vec![format!("{path}.gpg"), format!("{old_path}.gpg")],
                        message,
                    )
                }
            };
            let files: Vec<&str> = files.iter().map(String::as_str).collect();
            let staged = password_store::save(&gpg, &store, old_path.as_deref(), &path, &content)
                .and_then(|()| password_store::stage(git.as_deref(), &store, &files))
                .map_err(|e| e.to_string());
            let git = staged.as_ref().ok().copied().flatten();
            let _ = events.send(Event::Saved {
                path,
                content,
                result: staged.map(|git| git.is_some()),
            });
            ctx.request_repaint();
            if let Some(git) = git {
                let result = password_store::commit(git, &store, &files, &message)
                    .map_err(|e| format!("failed to run git: {e}"));
                let _ = events.send(Event::Committed(result));
                ctx.request_repaint();
            }
        });
    }

    fn set_page(&mut self, page: Page) {
        let rerank = page.hostname() != self.page.hostname();
        self.page = page;
        if rerank && matches!(self.view, View::AccountList) {
            self.load_entries();
        }
    }

    fn wait_for_reopen(&mut self) -> Result<bool> {
        let Some(field) = self.reopen_on else {
            return Ok(false);
        };
        let deadline = Instant::now() + REOPEN_TIMEOUT;
        send(&Outgoing::Waiting {
            seconds: REOPEN_TIMEOUT.as_secs(),
        })?;
        while !self.page.fields.contains(&field) {
            match self
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(Event::Message(Incoming::Page { page, focus })) => {
                    self.set_page(page);
                    if focus {
                        return Ok(true);
                    }
                }
                Ok(Event::Message(Incoming::Start { .. })) => {
                    return Err(UNEXPECTED_START.into());
                }
                Ok(Event::ReadFailed(e)) => return Err(e.into()),
                Ok(Event::Disconnected) | Err(_) => return Ok(false),
                Ok(_) => {}
            }
        }
        Ok(true)
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.reopen_on = None;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn handle(&mut self, event: Event, ctx: &egui::Context) {
        match event {
            Event::Message(Incoming::Page { page, focus }) => {
                self.set_page(page);
                if focus {
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
            }
            Event::Message(Incoming::FillResult { id, outcome }) => {
                let Some((pending, field)) = self.pending_fill else {
                    return;
                };
                if pending != id {
                    return;
                }
                self.pending_fill = None;
                if let FillOutcome::Failed {
                    error_msg,
                    page_origin,
                } = outcome
                {
                    self.report(error_msg);
                    self.moved_origin = page_origin;
                    return;
                }
                let View::Autofill(account) = &mut self.view else {
                    return self.close(ctx);
                };
                let Some(next) = account.next_field() else {
                    return self.close(ctx);
                };
                account.field = next;
                self.notice = format!("Filled the {}", field_name(field));
                if !self.page.fields.contains(&next) {
                    self.reopen_on = Some(next);
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Event::Message(Incoming::Start { .. }) => self.fail(UNEXPECTED_START, ctx),
            Event::ReadFailed(e) => self.fail(e, ctx),
            Event::Disconnected => self.close(ctx),
            Event::Decrypted { decryption, result } => {
                if decryption != self.decryption {
                    return;
                }
                let View::Decrypting(path) = std::mem::replace(&mut self.view, View::AccountList)
                else {
                    return;
                };
                match result {
                    Ok(plaintext) => {
                        let account =
                            Account::new(path, plaintext, &self.config.default_login_suggester);
                        if let Some(e) = account.otp_error() {
                            self.report(e);
                        }
                        self.view = View::Autofill(account.with_first_field(&self.page));
                    }
                    Err(e) => {
                        self.report(e);
                        self.show_account_list();
                    }
                }
            }
            Event::Saved {
                path,
                content,
                result,
            } => {
                let View::Edit(edited, form) = &mut self.view else {
                    return;
                };
                match result {
                    Ok(committing) => {
                        let mut account = Account::new(
                            path.clone(),
                            content,
                            &self.config.default_login_suggester,
                        );
                        match edited {
                            Some(edited) => account.field = edited.field,
                            None => account = account.with_first_field(&self.page),
                        }
                        let otp_error = account.otp_error();
                        if committing {
                            form.original_path = Some(path);
                            form.saving = false;
                            *edited = Some(account);
                            let previous = std::mem::replace(&mut self.view, View::AccountList);
                            self.view = View::Commit(Box::new(previous), CommitView::default());
                        } else {
                            self.view = View::Autofill(account);
                            self.notice = "Saved. The password store is not a git repository, so nothing was committed".into();
                        }
                        if let Some(e) = otp_error {
                            self.report(e);
                        }
                        self.load_entries();
                    }
                    Err(e) => {
                        form.saving = false;
                        self.report(e);
                    }
                }
            }
            Event::Committed(result) => {
                let View::Commit(previous, view) = &mut self.view else {
                    return;
                };
                match result {
                    Ok(output) => {
                        view.exit_code =
                            Some(output.status.code().map_or_else(
                                || output.status.to_string(),
                                |code| code.to_string(),
                            ));
                        view.stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                        view.stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                    }
                    Err(e) => {
                        self.view = std::mem::replace(&mut **previous, View::AccountList);
                        self.report(e);
                    }
                }
            }
        }
    }

    fn place_window(&self, ctx: &egui::Context) {
        let pixels_per_point = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0);
        if let Some(pointer) = mouse_pointer::locate(pixels_per_point) {
            let size = ctx
                .input(|i| i.viewport().outer_rect)
                .map_or(WINDOW_SIZE, |rect| rect.size());
            let max = (pointer.screen.max - size).max(pointer.screen.min);
            let position = pos2(
                pointer.position.x - size.x / 2.0,
                pointer.position.y + POINTER_GAP,
            );
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                position.clamp(pointer.screen.min, max),
            ));
        }
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn copied(&self, ctx: &egui::Context) -> Option<&'static str> {
        let (key, at) = self.copied?;
        let remaining = COPIED_FEEDBACK.checked_sub(at.elapsed())?;
        ctx.request_repaint_after(remaining);
        Some(key)
    }
}

struct Window<'a>(&'a mut App);

impl eframe::App for Window<'_> {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        eframe::App::logic(self.0, ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(self.0, ui, frame);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            self.handle(event, ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.placed {
            self.placed = true;
            self.place_window(&ctx);
        }
        let escape_closes = matches!(self.view, View::AccountList) && !ctx.any_popup_open();
        if ctx.input_mut(|i| {
            (escape_closes && i.key_pressed(Key::Escape))
                || i.consume_key(Modifiers::COMMAND, Key::W)
        }) {
            self.close(&ctx);
        }
        let copied = self.copied(&ctx);
        let action = CentralPanel::default()
            .show(ui, |ui| {
                let editable = matches!(self.view, View::Autofill(_));
                let edit = ui
                    .horizontal(|ui| {
                        ui.set_min_height(ui.spacing().interact_size.y);
                        ui.weak(format!("Autofill into {}", self.page.origin));
                        editable
                            && ui
                                .with_layout(Layout::right_to_left(Align::Center), edit_button)
                                .inner
                    })
                    .inner;
                if !self.notice.is_empty() {
                    ui.label(&self.notice);
                }
                ui.add_space(4.0);
                match &mut self.view {
                    View::AccountList => self.account_list.show(ui, &self.paths, copied),
                    View::Decrypting(path) => decrypting(ui, path),
                    View::Autofill(account) => {
                        account.show(ui, self.moved_origin.is_some(), copied)
                    }
                    View::Suggester(_, form) => form.show(ui),
                    View::Edit(_, form) => form.show(ui, &self.paths),
                    View::Commit(_, view) => view.show(ui),
                }
                .or(edit.then_some(Action::Edit))
            })
            .inner;
        if let Some(action) = action {
            self.apply(action, &ctx);
        }
        if !self.errors.is_empty()
            && ctx.show_viewport_immediate(
                ViewportId::from_hash_of("errors"),
                self.error_viewport.clone(),
                |ui, _| error_window::show(ui, &self.errors),
            )
        {
            self.errors.clear();
        }
    }
}

struct ErrorWindow<'a>(&'a [String]);

impl eframe::App for ErrorWindow<'_> {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if error_window::show(ui, self.0) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn field_name(field: FieldKind) -> &'static str {
    match field {
        FieldKind::Login => "login",
        FieldKind::Password => "password",
        FieldKind::Otp => "OTP",
    }
}

fn edit_button(ui: &mut Ui) -> bool {
    let edit = Button::new("Edit").shortcut_text(format!("{COMMAND_KEY}+E"));
    ui.add(edit).clicked()
}

fn decrypting(ui: &mut Ui, path: &str) -> Option<Action> {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(format!("Waiting for gpg decryption of {path}"));
    });
    let mut action = cancel_pressed(ui).then_some(Action::ShowAccountList);
    actions(ui, |ui| {
        if cancel_button(ui).clicked() {
            action = Some(Action::ShowAccountList);
        }
    });
    action
}

/// A label column as wide as the widest label of a screen
#[derive(Clone, Copy)]
struct Labels {
    width: f32,
}

impl Labels {
    fn new(ui: &Ui, labels: &[&str]) -> Labels {
        let width = labels
            .iter()
            .map(|label| {
                WidgetText::from(*label)
                    .into_galley(
                        ui,
                        Some(TextWrapMode::Extend),
                        f32::INFINITY,
                        TextStyle::Body,
                    )
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        Labels { width }
    }

    /// `add_contents` is laid out from right to left, so that a field added last takes the remaining width
    fn row<R>(self, ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        ui.horizontal(|ui| {
            let height = ui.spacing().interact_size.y;
            ui.allocate_ui_with_layout(
                vec2(self.width, height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(self.width);
                    ui.label(label);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), add_contents)
                .inner
        })
        .inner
    }

    /// Lines `add_contents` up with the fields of the rows
    fn indented<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        ui.horizontal(|ui| {
            ui.add_space(self.width + ui.spacing().item_spacing.x);
            ui.with_layout(Layout::top_down_justified(Align::LEFT), add_contents)
                .inner
        })
        .inner
    }
}

fn actions(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    ui.add_space(ACTIONS_GAP);
    right_aligned(ui, add_contents);
}

fn right_aligned(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), add_contents);
}

fn field(text: &mut dyn egui::TextBuffer) -> TextEdit<'_> {
    TextEdit::singleline(text).desired_width(f32::INFINITY)
}

fn icon_button(ui: &mut Ui, icon: MaterialIcon, hover: &str) -> Response {
    let button = Button::new(icon.rich_text().size(ICON_SIZE));
    ui.add_sized([ICON_BUTTON_SIZE, ICON_BUTTON_SIZE], button)
        .on_hover_text(hover)
}

fn copy_button(ui: &mut Ui, key: &'static str, copied: Option<&'static str>, hover: &str) -> bool {
    let icon = if copied == Some(key) {
        ICON_CHECK
    } else {
        ICON_CONTENT_COPY
    };
    icon_button(ui, icon, hover).clicked()
}

fn reveal_button(ui: &mut Ui, revealed: bool, hover: &str) -> bool {
    let icon = if revealed {
        ICON_VISIBILITY_OFF
    } else {
        ICON_VISIBILITY
    };
    icon_button(ui, icon, hover).clicked()
}

fn key_hint_label(ui: &Ui, text: &str, key: &str, color: Color32, key_color: Color32) -> LayoutJob {
    let font_id = TextStyle::Button.resolve(ui.style());
    let mut label = LayoutJob::default();
    label.append(text, 0.0, TextFormat::simple(font_id.clone(), color));
    label.append(
        key,
        ui.spacing().item_spacing.x,
        TextFormat::simple(font_id, key_color),
    );
    label
}

fn primary_button(ui: &mut Ui, text: &str, key: &str) -> Response {
    let selection = ui.visuals().selection;
    let color = selection.stroke.color;
    let button = Button::new(key_hint_label(
        ui,
        text,
        key,
        color,
        color.gamma_multiply(0.6),
    ))
    .fill(selection.bg_fill);
    ui.add(button)
}

fn cancel_button(ui: &mut Ui) -> Response {
    let key_color = ui.visuals().weak_text_color();
    ui.button(key_hint_label(
        ui,
        "Cancel",
        "Esc",
        Color32::PLACEHOLDER,
        key_color,
    ))
}

fn cancel_pressed(ui: &mut Ui) -> bool {
    // Read before `input_mut`, which holds the context lock that this takes again
    let popup_open = ui.ctx().any_popup_open();
    !popup_open && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
}

/// Cmd or Ctrl with `key` on macOS, Ctrl with `key` elsewhere
fn command_pressed(ui: &mut Ui, key: Key) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key) || i.consume_key(Modifiers::CTRL, key))
}

fn submit_pressed(ui: &mut Ui) -> bool {
    let ctx = ui.ctx();
    (ctx.memory(|m| m.focused()).is_none() || ctx.text_edit_focused())
        && ui.input(|i| i.key_pressed(Key::Enter))
}
