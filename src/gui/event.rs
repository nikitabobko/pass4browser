use super::autofill::AutofillView;
use super::commit::CommitView;
use super::{App, View, close_session};
use crate::protocol::{self, FieldKind, FillOutcome, Incoming, Page};
use crate::secret::Secret;
use eframe::egui;
use std::io;
use std::sync::mpsc::Sender;
use std::thread;

const UNEXPECTED_START: &str = "unexpected `start`";

pub enum Event {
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

pub fn spawn_stdin_reader(ctx: egui::Context, events: Sender<Event>) {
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

impl App {
    fn set_page(&mut self, page: Page) {
        let rerank = page.hostname != self.page.hostname;
        self.page = page;
        if rerank && matches!(self.view, View::Search) {
            self.load_entries();
        }
    }

    pub fn handle(&mut self, event: Event, ctx: &egui::Context) {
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
                        let account = AutofillView::new(path, plaintext, &self.config);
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
                        let account = AutofillView::new(path.clone(), content, &self.config);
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

    pub fn awaited_field(&self) -> Option<FieldKind> {
        let account = self.account.as_ref()?;
        matches!(self.view, View::Autofill).then_some(account.field)
    }
}
