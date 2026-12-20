mod autofill;
mod commit;
mod display_server;
mod edit;
mod error_window;
mod event;
mod indicator;
mod mouse_pointer;
mod paths;
mod previous_app;
mod search;
mod style;
mod suggester;
mod widgets;
mod window;

use crate::config::Config;
use crate::login_suggester::{LoginSuggester, SuggesterKind};
use crate::protocol::{self, FillOutcome, Incoming, Outgoing, Page};
use crate::secret::Secret;
use crate::{Result, clipboard, password_store};
use autofill::AutofillView;
use commit::CommitView;
use edit::EditForm;
use eframe::egui::{
    self, IconData, Pos2, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId, vec2,
};
use error_window::ErrorWindow;
use event::{Event, spawn_stdin_reader};
use paths::{PathSetting, Paths};
use previous_app::PreviousApp;
use search::SearchView;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use style::{follow_system_theme, square_corners, yellow_accent};
use widgets::{actions, cancel_button, cancel_pressed};
use window::OpenWindow;

const TITLE: &str = "pass4browser";
const WINDOW_SIZE: Vec2 = vec2(440.0, 480.0);
const INDICATOR_SIZE: Vec2 = vec2(220.0, 32.0);
const WINDOW_GAP: f32 = 4.0;
const COPIED_FEEDBACK: Duration = Duration::from_secs(1);
const ICON_PNG: &[u8] = if cfg!(target_os = "macos") {
    include_bytes!("gui/macos-icon.png")
} else {
    include_bytes!("../extension/icons/icon-128.png")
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
    follow_system_theme(&ctx);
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
    follow_system_theme(&ctx);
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
    Search,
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
    search: SearchView,
    /// The decrypted entry, `None` before one is opened and when adding an account
    account: Option<AutofillView>,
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
            search: SearchView::default(),
            account: None,
            view: View::Search,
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
                self.search.reset(list, domain);
            }
            Err(e) => {
                self.search.reset(Vec::new(), String::new());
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
                AutofillView::new(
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
        self.view = View::Search;
        self.search.focus_search();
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
                let domain = self.search.domain().to_string();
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
            indicator::skip_taskbar_and_focus(frame);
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

fn close_session(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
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
