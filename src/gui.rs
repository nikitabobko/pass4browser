mod account;
mod account_list;
mod commit;
mod edit;
mod error_window;
mod suggester;

use crate::config::Config;
use crate::login_suggester::{LoginSuggester, SuggesterKind};
use crate::previous_app::PreviousApp;
use crate::protocol::{self, FieldKind, FillOutcome, Incoming, Outgoing, Page};
use crate::secret::Secret;
use crate::{Result, clipboard, display_server, mouse_pointer, passive_window, password_store};
use account::Account;
use account_list::{AccountList, PathSetting, Paths};
use commit::CommitView;
use edit::EditForm;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, CornerRadius, CursorIcon, IconData, Key, Layout,
    Modifiers, Pos2, Rect, Response, Style, TextEdit, TextFormat, TextStyle, TextWrapMode, Ui,
    Vec2, ViewportBuilder, ViewportCommand, ViewportId, WidgetText, pos2, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_CHECK, ICON_CLOSE, ICON_CONTENT_COPY, ICON_STAR, ICON_VISIBILITY, ICON_VISIBILITY_OFF,
};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

const TITLE: &str = "pass4browser";
const WINDOW_SIZE: Vec2 = vec2(440.0, 480.0);
const INDICATOR_SIZE: Vec2 = vec2(220.0, 32.0);
const INDICATOR_OPACITY: f32 = 0.85;
const POINTER_GAP: f32 = 12.0;
const WINDOW_GAP: f32 = 4.0;
const COPIED_FEEDBACK: Duration = Duration::from_secs(1);
const BACKGROUND_TIMEOUT: Duration = Duration::from_secs(30);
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

#[derive(Clone, Copy, PartialEq)]
pub enum Browser {
    Native,
    /// Prints the messages as JSON lines and answers them right away
    Fake,
}

pub fn run(page: Page, browser: Browser) -> Result {
    let icon = Arc::new(eframe::icon_data::from_png_bytes(ICON_PNG)?);
    let indicator = viewport(TITLE, INDICATOR_SIZE, icon.clone())
        .with_decorations(false)
        .with_transparent(true)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_active(false);
    let options = native_options(indicator);
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(false);
    egui_material_icons::initialize(&ctx);
    ctx.all_styles_mut(square_corners);
    ctx.all_styles_mut(yellow_accent);
    let (events_tx, events) = mpsc::channel();
    if browser == Browser::Native {
        spawn_stdin_reader(ctx.clone(), events_tx.clone());
    }
    let window_viewport = viewport(TITLE, WINDOW_SIZE, icon.clone());
    let error_viewport = viewport(error_window::TITLE, error_window::SIZE, icon);
    let mut app = App::new(
        page,
        browser,
        events_tx,
        events,
        window_viewport,
        error_viewport,
    );
    eframe::run_native_ext(
        "pass4browser",
        options,
        Some(ctx),
        Box::new(|cc| {
            app.send(
                &Outgoing::Ready {
                    v: protocol::VERSION,
                },
                &cc.egui_ctx,
            )?;
            Ok(Box::new(Window(&mut app)))
        }),
    )?;
    match app.failure {
        Some(failure) => Err(failure.into()),
        None => Ok(()),
    }
}

/// For the errors that end the session, when there is no window to report them in
pub fn show_error(error: &str) -> Result {
    let icon = Arc::new(eframe::icon_data::from_png_bytes(ICON_PNG)?);
    let options = native_options(viewport(error_window::TITLE, error_window::SIZE, icon));
    let ctx = egui::Context::default();
    ctx.all_styles_mut(square_corners);
    ctx.all_styles_mut(yellow_accent);
    let errors = [error.to_string()];
    eframe::run_native_ext(
        "pass4browser",
        options,
        Some(ctx),
        Box::new(|_| Ok(Box::new(ErrorWindow(&errors)))),
    )?;
    Ok(())
}

fn native_options(viewport: ViewportBuilder) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport,
        event_loop_builder: Some(Box::new(prefer_x11)),
        ..Default::default()
    }
}

// Wayland doesn't let clients position their windows, keep them on top or hand the focus to
// another app, and winit prefers Wayland when it's available
#[cfg(target_os = "linux")]
fn prefer_x11(builder: &mut eframe::EventLoopBuilder<eframe::UserEvent>) {
    use winit::platform::x11::EventLoopBuilderExtX11;

    if std::env::var_os("DISPLAY").is_some() {
        builder.with_x11();
    }
}

#[cfg(not(target_os = "linux"))]
fn prefer_x11(_builder: &mut eframe::EventLoopBuilder<eframe::UserEvent>) {}

fn viewport(title: &str, size: Vec2, icon: Arc<IconData>) -> ViewportBuilder {
    ViewportBuilder::default()
        // eframe makes the other viewports as transparent as the root one, unless they say otherwise
        .with_transparent(false)
        .with_title(title)
        .with_app_id("pass4browser")
        .with_inner_size(size)
        .with_icon(icon)
        .with_window_level(egui::WindowLevel::AlwaysOnTop)
        .with_minimize_button(false)
        .with_maximize_button(false)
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

fn yellow_accent(style: &mut Style) {
    let visuals = &mut style.visuals;
    let (fill, stroke) = if visuals.dark_mode {
        (
            Color32::from_rgb(0x8a, 0x5c, 0x00),
            Color32::from_rgb(0xfd, 0xe6, 0x8a),
        )
    } else {
        (
            Color32::from_rgb(0xfb, 0xbf, 0x24),
            Color32::from_rgb(0x78, 0x35, 0x0f),
        )
    };
    visuals.selection.bg_fill = fill;
    visuals.selection.stroke.color = stroke;
    visuals.text_cursor.stroke.color = stroke;
    let ime = &mut visuals.ime_composition;
    ime.active_underline_stroke.color = stroke;
    ime.inactive_underline_stroke.color = stroke.linear_multiply(0.5);
}

enum Event {
    Message(Incoming),
    Disconnected,
    ReadFailed(String),
    Decrypted {
        path: String,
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
    Back,
    Autofill,
    SetDefaultSuggester(SuggesterKind),
    SaveSuggester(LoginSuggester),
    SaveFallbackLogin(String),
    SetPath(PathSetting, String),
    CopyNonSecret(&'static str, String),
    CopySecret(&'static str, Secret),
    Edit,
    AddAccount,
    SaveEdit,
    Error(String),
}

#[derive(Default)]
enum View {
    #[default]
    AccountList,
    Decrypting(String),
    Autofill,
    Edit(EditForm),
    /// The form to return to if git fails to run
    Commit(EditForm, CommitView),
}

struct App {
    page: Page,
    browser: Browser,
    fill_origin: String,
    /// The origin that the last fill was refused for, so that the next one can go there anyway
    moved_origin: Option<String>,
    config: Config,
    paths: Paths,
    events_tx: Sender<Event>,
    events: Receiver<Event>,
    account_list: AccountList,
    /// The decrypted entry, `None` before one is opened and when adding an account
    account: Option<Account>,
    view: View,
    errors: Vec<String>,
    window_viewport: ViewportBuilder,
    error_viewport: ViewportBuilder,
    /// The error that ends the session once the window closes
    failure: Option<String>,
    notice: String,
    /// A fill was sent and its result hasn't come back yet
    pending_fill: bool,
    copied: Option<(&'static str, Instant)>,
    placed: bool,
    display_server: String,
    /// The app that was in front when the window opened, usually the browser
    previous_app: Option<PreviousApp>,
    /// `None` while only the indicator is shown
    window: Option<OpenWindow>,
    /// The window opens below it
    position: Option<Pos2>,
    idle_since: Option<Instant>,
    indicator_focused: bool,
    /// The mouse pointer relative to the indicator while the indicator is dragged
    indicator_grab: Option<Vec2>,
}

#[derive(Default)]
struct OpenWindow {
    /// `None` until the window is created
    builder: Option<ViewportBuilder>,
    focused: bool,
    focused_once: bool,
    minimized: bool,
    outer_rect: Option<Rect>,
}

impl App {
    fn new(
        page: Page,
        browser: Browser,
        events_tx: Sender<Event>,
        events: Receiver<Event>,
        window_viewport: ViewportBuilder,
        error_viewport: ViewportBuilder,
    ) -> App {
        let (config, config_error) = match Config::load() {
            Ok(config) => (config, None),
            Err(e) => (Config::default(), Some(e)),
        };
        let mut app = App {
            page,
            browser,
            fill_origin: String::new(),
            moved_origin: None,
            paths: Paths::detect(&config),
            config,
            events_tx,
            events,
            account_list: AccountList::default(),
            account: None,
            view: View::AccountList,
            errors: Vec::new(),
            window_viewport,
            error_viewport,
            failure: None,
            notice: String::new(),
            pending_fill: false,
            copied: None,
            placed: false,
            display_server: String::new(),
            previous_app: PreviousApp::capture(),
            window: Some(OpenWindow::default()),
            position: None,
            idle_since: None,
            indicator_focused: false,
            indicator_grab: None,
        };
        if let Some(e) = config_error {
            app.report(format!("Using the default config: {e}"));
        }
        app.load_entries();
        app
    }

    fn send(&self, message: &Outgoing, ctx: &egui::Context) -> io::Result<()> {
        if self.browser == Browser::Native {
            return protocol::write(&mut io::stdout().lock(), message);
        }
        println!("{}", serde_json::to_string(message)?);
        let reply = match message {
            Outgoing::Ready { .. } => Incoming::Page {
                page: self.page.clone(),
                focus: false,
            },
            Outgoing::Fill { .. } => Incoming::FillResult {
                outcome: FillOutcome::Filled,
            },
        };
        println!("{}", serde_json::to_string(&reply)?);
        let _ = self.events_tx.send(Event::Message(reply));
        ctx.request_repaint();
        Ok(())
    }

    fn report(&mut self, error: impl ToString) {
        self.errors.push(error.to_string());
    }

    fn fail(&mut self, error: impl ToString, ctx: &egui::Context) {
        self.failure = Some(error.to_string());
        close_session(ctx);
    }

    fn load_entries(&mut self) {
        let listed = match &self.paths.store {
            Some(store) => password_store::list(store, &self.page.hostname),
            None => Err("password store not found".into()),
        };
        match listed {
            Ok(list) => {
                let domain = password_store::domain(&list, &self.page.hostname);
                self.account_list.reset(list, domain);
            }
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

    fn save_login_config(&mut self) {
        self.save_config();
        if let Some(account) = self.account.take() {
            self.account = Some(
                Account::new(
                    account.path.clone(),
                    account.plaintext.clone(),
                    &self.config,
                )
                .keep_progress(&account),
            );
        }
    }

    fn show_account_list(&mut self) {
        self.account = None;
        self.view = View::AccountList;
        self.account_list.focus_search();
    }

    fn gpg_and_store(&mut self) -> Option<(PathBuf, PathBuf)> {
        let Some(gpg) = self.paths.gpg.clone() else {
            self.report("gpg not found");
            return None;
        };
        let Some(store) = self.paths.store.clone() else {
            self.report("password store not found");
            return None;
        };
        Some((gpg, store))
    }

    fn open(&mut self, path: String, ctx: &egui::Context) {
        let Some((gpg, store)) = self.gpg_and_store() else {
            return;
        };
        self.fill_origin = self.page.origin.clone();
        self.moved_origin = None;
        self.view = View::Decrypting(path.clone());
        let events = self.events_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = password_store::decrypt(&gpg, &store, &path).map_err(|e| e.to_string());
            let _ = events.send(Event::Decrypted { path, result });
            ctx.request_repaint();
        });
    }

    fn autofill(&mut self, ctx: &egui::Context) {
        let Some(account) = self.account.as_ref().filter(|_| !self.pending_fill) else {
            return;
        };
        if let Some(origin) = self.moved_origin.take() {
            self.fill_origin = origin;
        }
        let field = account.field;
        let value = match account.value() {
            Ok(Some(value)) => value,
            Ok(None) => return self.report(format!("The account has no {}", field.name())),
            Err(e) => return self.report(e),
        };
        let fill = Outgoing::Fill {
            origin: self.fill_origin.clone(),
            field,
            value,
        };
        match self.send(&fill, ctx) {
            Ok(()) => self.pending_fill = true,
            Err(e) => self.report(e),
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        self.notice.clear();
        match action {
            Action::Open(path) => self.open(path, ctx),
            Action::Back => {
                self.view = match std::mem::take(&mut self.view) {
                    View::Edit(_) | View::Commit(..) if self.account.is_some() => View::Autofill,
                    _ => return self.show_account_list(),
                }
            }
            Action::Autofill => self.autofill(ctx),
            Action::SetDefaultSuggester(kind) => {
                self.config.login_suggesters.default = kind;
                self.save_login_config();
            }
            Action::SaveSuggester(suggester) => {
                self.config.login_suggesters.set(suggester);
                self.save_login_config();
            }
            Action::SaveFallbackLogin(login) => {
                self.config.global_fallback_login = login;
                self.save_login_config();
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
                if let Some(account) = &self.account {
                    let path = account.path.clone();
                    let form = EditForm::new(Some(path.clone()), path, account.plaintext.clone());
                    self.view = View::Edit(form);
                }
            }
            Action::AddAccount => {
                self.fill_origin = self.page.origin.clone();
                self.moved_origin = None;
                self.account = None;
                let domain = self.account_list.domain().to_string();
                self.view = View::Edit(EditForm::new(None, domain, Secret::default()));
            }
            Action::SaveEdit => self.save_edit(ctx),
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
        let Some((gpg, store)) = self.gpg_and_store() else {
            return;
        };
        let git = self.paths.git.clone();
        let View::Edit(form) = &mut self.view else {
            return;
        };
        let old_path = form.original_path.clone();
        let path = form.path.trim().to_string();
        let content = form.content_to_save();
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
            let commit_with = git.filter(|_| staged == Ok(true));
            let _ = events.send(Event::Saved {
                path,
                content,
                result: staged,
            });
            ctx.request_repaint();
            if let Some(git) = commit_with {
                let result = password_store::commit(&git, &store, &files, &message)
                    .map_err(|e| format!("failed to run git: {e}"));
                let _ = events.send(Event::Committed(result));
                ctx.request_repaint();
            }
        });
    }

    fn set_page(&mut self, page: Page) {
        let rerank = page.hostname != self.page.hostname;
        self.page = page;
        if rerank && matches!(self.view, View::AccountList) {
            self.load_entries();
        }
    }

    fn handle(&mut self, event: Event, ctx: &egui::Context) {
        match event {
            Event::Message(Incoming::Page { page, focus }) => {
                let field_appeared = self.awaited_field().is_some_and(|field| {
                    page.fields.contains(&field) && !self.page.fields.contains(&field)
                });
                self.set_page(page);
                if focus || field_appeared {
                    self.open_window(ctx);
                }
            }
            Event::Message(Incoming::FillResult { outcome }) => {
                if !std::mem::take(&mut self.pending_fill) {
                    return;
                }
                match outcome {
                    FillOutcome::Filled => {}
                    FillOutcome::Failed { error_msg } => return self.report(error_msg),
                    FillOutcome::OriginChanged { new_origin } => {
                        self.report(format!(
                            "The page is now {new_origin}, not {}",
                            self.fill_origin
                        ));
                        self.moved_origin = Some(new_origin);
                        return;
                    }
                }
                let (View::Autofill, Some(account)) = (&self.view, &mut self.account) else {
                    return;
                };
                self.notice = format!("Filled the {}", account.field.name());
                account.mark_filled();
                let next = account.next_unfilled_field();
                let hand_back = next.is_none_or(|next| !self.page.fields.contains(&next));
                match next {
                    Some(next) => account.field = next,
                    None => close_session(ctx),
                }
                if hand_back {
                    self.hide_window(ctx);
                    if let Some(previous_app) = &self.previous_app {
                        previous_app.activate();
                    }
                }
            }
            Event::Message(Incoming::Start { .. }) => self.fail(UNEXPECTED_START, ctx),
            Event::ReadFailed(e) => self.fail(e, ctx),
            Event::Disconnected => close_session(ctx),
            Event::Decrypted { path, result } => {
                if !matches!(&self.view, View::Decrypting(waiting) if *waiting == path) {
                    return;
                }
                match result {
                    Ok(plaintext) => {
                        let account = Account::new(path, plaintext, &self.config);
                        if let Some(e) = account.otp_error() {
                            self.report(e);
                        }
                        self.account = Some(account.with_first_field(&self.page));
                        self.view = View::Autofill;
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
                let View::Edit(form) = &mut self.view else {
                    return;
                };
                match result {
                    Ok(committing) => {
                        let account = Account::new(path.clone(), content, &self.config);
                        let account = match &self.account {
                            Some(edited) => account.keep_progress(edited),
                            None => account.with_first_field(&self.page),
                        };
                        let otp_error = account.otp_error();
                        self.account = Some(account);
                        if committing {
                            form.original_path = Some(path);
                            form.saving = false;
                            let form = std::mem::take(form);
                            self.view = View::Commit(form, CommitView::default());
                        } else {
                            self.view = View::Autofill;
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
                let View::Commit(form, view) = &mut self.view else {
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
                        self.view = View::Edit(std::mem::take(form));
                        self.report(e);
                    }
                }
            }
        }
    }

    fn awaited_field(&self) -> Option<FieldKind> {
        let account = self.account.as_ref()?;
        matches!(self.view, View::Autofill).then_some(account.field)
    }

    fn place_indicator(&mut self, ctx: &egui::Context) {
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

    fn window_position(&self, ctx: &egui::Context) -> Option<Pos2> {
        let below_indicator = window_below(self.position?, WINDOW_SIZE.x);
        Some(match locate_mouse_pointer(ctx) {
            Some(pointer) => {
                let max = (pointer.screen.max - WINDOW_SIZE).max(pointer.screen.min);
                below_indicator.clamp(pointer.screen.min, max)
            }
            None => below_indicator,
        })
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

    fn follow_window(&mut self, ctx: &egui::Context) {
        let Some(rect) = ctx.input(|i| i.viewport().outer_rect) else {
            return;
        };
        let Some(window) = self.window.as_mut().filter(|window| !window.minimized) else {
            return;
        };
        let moved = window.outer_rect.is_some_and(|last| last != rect);
        window.outer_rect = Some(rect);
        let position = indicator_above(rect);
        if moved
            && self.indicator_grab.is_none()
            && self
                .position
                .is_none_or(|last| last.distance(position) > 1.0)
        {
            self.position = Some(position);
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::OuterPosition(position));
        }
    }

    fn open_window(&mut self, ctx: &egui::Context) {
        match &mut self.window {
            Some(window) if window.minimized => {
                window.minimized = false;
                window.focused_once = false;
                ctx.send_viewport_cmd_to(window_id(), ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(window_id(), ViewportCommand::Focus);
            }
            Some(window) if window.builder.is_some() => {
                ctx.send_viewport_cmd_to(window_id(), ViewportCommand::Focus);
            }
            Some(_) => {}
            None => {
                self.window = Some(OpenWindow::default());
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        let Some(window) = &self.window else {
            return;
        };
        let just_created = window.builder.is_none();
        let position = if just_created {
            self.window_position(ctx)
        } else {
            None
        };
        let Some(window) = &mut self.window else {
            return;
        };
        let builder = window
            .builder
            .get_or_insert_with(|| match position {
                Some(position) => self.window_viewport.clone().with_position(position),
                None => self.window_viewport.clone(),
            })
            .clone();
        ctx.show_viewport_immediate(window_id(), builder, |ui, _| {
            self.window_ui(ui, just_created);
        });
    }

    fn window_ui(&mut self, ui: &mut Ui, just_created: bool) {
        let ctx = ui.ctx().clone();
        if just_created {
            keep_on_top(&ctx);
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let escape_closes = matches!(self.view, View::AccountList) && !ctx.any_popup_open();
        if ctx.input_mut(|i| {
            (escape_closes && i.key_pressed(Key::Escape))
                || i.consume_key(Modifiers::COMMAND, Key::W)
                || i.viewport().close_requested()
        }) {
            close_session(&ctx);
        }
        let copied = self.copied(&ctx);
        let action = CentralPanel::default()
            .show(ui, |ui| {
                let account = match self.view {
                    View::Autofill => self.account.as_mut(),
                    _ => None,
                };
                let edit = ui
                    .horizontal(|ui| {
                        ui.set_min_height(ui.spacing().interact_size.y);
                        ui.weak(format!("Autofill into {}", self.page.origin));
                        account.is_some_and(|account| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let edit = edit_button(ui);
                                account.show_raw_toggle(ui);
                                edit
                            })
                            .inner
                        })
                    })
                    .inner;
                if !self.notice.is_empty() {
                    ui.label(&self.notice);
                }
                ui.add_space(4.0);
                match &mut self.view {
                    View::AccountList => {
                        self.account_list
                            .show(ui, &self.paths, &self.display_server, copied)
                    }
                    View::Decrypting(path) => decrypting(ui, path),
                    View::Autofill => self
                        .account
                        .as_mut()
                        .and_then(|account| account.show(ui, self.moved_origin.is_some(), copied)),
                    View::Edit(form) => form.show(ui, &self.paths),
                    View::Commit(_, view) => view.show(ui),
                }
                .or(edit.then_some(Action::Edit))
            })
            .inner;
        if let Some(action) = action {
            self.apply(action, &ctx);
        }
        self.follow_window(&ctx);
        self.hide_unless_focused(&ctx);
    }

    fn hide_unless_focused(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let indicator_focused = ctx.input_for(ViewportId::ROOT, |i| i.focused);
        let hideable = self.hideable();
        let Some(window) = &mut self.window else {
            return;
        };
        window.focused = focused;
        window.focused_once |= focused;
        if focused {
            window.minimized = false;
        }
        if window.focused_once && !focused && !indicator_focused && hideable {
            self.hide_window(ctx);
        }
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        // Alt-Tab and the dock can bring back a minimized window, but not a closed one. On macOS,
        // Cmd-Tab focuses the indicator, which reopens the window
        if cfg!(target_os = "macos") {
            self.window = None;
            return;
        }
        match &mut self.window {
            Some(window) if window.builder.is_some() => {
                if !window.minimized {
                    window.minimized = true;
                    ctx.send_viewport_cmd_to(window_id(), ViewportCommand::Minimized(true));
                }
            }
            _ => self.window = None,
        }
    }

    fn window_shown(&self) -> bool {
        self.window.as_ref().is_some_and(|window| !window.minimized)
    }

    fn hideable(&self) -> bool {
        let hideable_view = match self.view {
            View::AccountList | View::Autofill => true,
            View::Decrypting(_) | View::Edit(_) | View::Commit(..) => false,
        };
        hideable_view && self.errors.is_empty()
    }

    fn refocus_window(&mut self, ctx: &egui::Context) {
        if let Some(window) = self.window.as_mut().filter(|window| !window.minimized) {
            window.focused_once = false;
            ctx.send_viewport_cmd_to(window_id(), ViewportCommand::Focus);
        }
    }

    fn seconds_left(&mut self, ctx: &egui::Context) -> Option<u64> {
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

    fn show_indicator(&mut self, ui: &mut Ui, seconds_left: Option<u64>) {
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

    fn copied(&self, ctx: &egui::Context) -> Option<&'static str> {
        let (key, at) = self.copied?;
        let remaining = COPIED_FEEDBACK.checked_sub(at.elapsed())?;
        ctx.request_repaint_after(remaining);
        Some(key)
    }
}

struct Window<'a>(&'a mut App);

impl eframe::App for Window<'_> {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let app = &mut *self.0;
        while let Ok(event) = app.events.try_recv() {
            app.handle(event, ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let app = &mut *self.0;
        let ctx = ui.ctx().clone();
        if !app.placed {
            app.placed = true;
            passive_window::make_passive(frame);
            app.display_server = display_server::detect(frame);
            app.place_indicator(&ctx);
        }
        let indicator_focused = ctx.input(|i| i.focused);
        if indicator_focused && !app.indicator_focused {
            app.open_window(&ctx);
        }
        app.indicator_focused = indicator_focused;
        app.show_window(&ctx);
        let seconds_left = app.seconds_left(&ctx);
        app.show_indicator(ui, seconds_left);
        if !app.errors.is_empty()
            && ctx.show_viewport_immediate(
                ViewportId::from_hash_of("errors"),
                app.error_viewport.clone(),
                |ui, _| error_window::show(ui, &app.errors),
            )
        {
            app.errors.clear();
            app.refocus_window(&ctx);
        }
    }
}

fn window_id() -> ViewportId {
    ViewportId::from_hash_of("window")
}

fn close_session(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
}

fn window_below(indicator: Pos2, window_width: f32) -> Pos2 {
    indicator
        + vec2(
            (INDICATOR_SIZE.x - window_width) / 2.0,
            INDICATOR_SIZE.y + WINDOW_GAP,
        )
}

fn indicator_above(window: Rect) -> Pos2 {
    pos2(
        window.center().x - INDICATOR_SIZE.x / 2.0,
        window.min.y - INDICATOR_SIZE.y - WINDOW_GAP,
    )
}

fn locate_mouse_pointer(ctx: &egui::Context) -> Option<mouse_pointer::MousePointer> {
    let pixels_per_point = ctx
        .input_for(ViewportId::ROOT, |i| i.viewport().native_pixels_per_point)
        .unwrap_or(1.0);
    mouse_pointer::locate(pixels_per_point)
}

fn keep_on_top(ctx: &egui::Context) {
    // On X11, winit sets the level only on windows created visible, and eframe creates them
    // hidden
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
}

struct ErrorWindow<'a>(&'a [String]);

impl eframe::App for ErrorWindow<'_> {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if error_window::show(ui, self.0) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn edit_button(ui: &mut Ui) -> bool {
    let edit = Button::new("Edit raw").shortcut_text(format!("{COMMAND_KEY}+E"));
    ui.add(edit).clicked()
}

fn decrypting(ui: &mut Ui, path: &str) -> Option<Action> {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(format!("Waiting for gpg decryption of {path}"));
    });
    let mut action = cancel_pressed(ui).then_some(Action::Back);
    actions(ui, |ui| {
        if cancel_button(ui, "Cancel").clicked() {
            action = Some(Action::Back);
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
}

fn actions(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    ui.add_space(ACTIONS_GAP);
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), add_contents);
}

fn field(text: &mut dyn egui::TextBuffer) -> TextEdit<'_> {
    TextEdit::singleline(text).desired_width(f32::INFINITY)
}

fn secret_field<T: egui::TextBuffer>(text: &mut Secret<T>) -> TextEdit<'_> {
    TextEdit::singleline(text.expose_secret_mut()).desired_width(f32::INFINITY)
}

fn icon_button(ui: &mut Ui, icon: MaterialIcon, hover: &str) -> Response {
    let button = Button::new(icon.outlined().rich_text().size(ICON_SIZE));
    ui.add_sized([ICON_BUTTON_SIZE, ICON_BUTTON_SIZE], button)
        .on_hover_text(hover)
}

fn icon_slot(ui: &mut Ui) {
    ui.scope(|ui| {
        ui.set_invisible();
        icon_button(ui, ICON_CHECK, "");
    });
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

fn star_button(ui: &mut Ui, starred: bool, hover: &str) -> bool {
    let (icon, color) = if starred {
        (ICON_STAR.filled(), ui.visuals().selection.bg_fill)
    } else {
        (ICON_STAR.outlined(), ui.visuals().weak_text_color())
    };
    let button = Button::new(icon.rich_text().size(ICON_SIZE).color(color));
    ui.add_sized([ICON_BUTTON_SIZE, ICON_BUTTON_SIZE], button)
        .on_hover_text(hover)
        .clicked()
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

fn cancel_button(ui: &mut Ui, text: &str) -> Response {
    let key_color = ui.visuals().weak_text_color();
    ui.button(key_hint_label(
        ui,
        text,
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
