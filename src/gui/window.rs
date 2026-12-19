use super::indicator::{indicator_above, locate_mouse_pointer};
use super::widgets::edit_button;
use super::{
    Action, App, INDICATOR_SIZE, View, WINDOW_GAP, WINDOW_SIZE, close_session, decrypting,
};
use eframe::egui::{
    self, Align, CentralPanel, Key, Layout, Modifiers, Pos2, Rect, Ui, ViewportBuilder,
    ViewportCommand, ViewportId, vec2,
};

#[derive(Default)]
pub struct OpenWindow {
    /// `None` until the window is created
    pub builder: Option<ViewportBuilder>,
    pub focused: bool,
    pub focused_once: bool,
    pub minimized: bool,
    pub outer_rect: Option<Rect>,
}

impl App {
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

    pub fn open_window(&mut self, ctx: &egui::Context) {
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

    pub fn show_window(&mut self, ctx: &egui::Context) {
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

    pub fn hide_window(&mut self, ctx: &egui::Context) {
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

    pub fn window_shown(&self) -> bool {
        self.window.as_ref().is_some_and(|window| !window.minimized)
    }

    pub fn hideable(&self) -> bool {
        let hideable_view = match self.view {
            View::AccountList | View::Autofill => true,
            View::Decrypting(_) | View::Edit(_) | View::Commit(..) => false,
        };
        hideable_view && self.errors.is_empty()
    }

    pub fn refocus_window(&mut self, ctx: &egui::Context) {
        if let Some(window) = self.window.as_mut().filter(|window| !window.minimized) {
            window.focused_once = false;
            ctx.send_viewport_cmd_to(window_id(), ViewportCommand::Focus);
        }
    }
}

pub fn window_id() -> ViewportId {
    ViewportId::from_hash_of("window")
}

pub fn window_below(indicator: Pos2, window_width: f32) -> Pos2 {
    indicator
        + vec2(
            (INDICATOR_SIZE.x - window_width) / 2.0,
            INDICATOR_SIZE.y + WINDOW_GAP,
        )
}

pub fn keep_on_top(ctx: &egui::Context) {
    // On X11, winit sets the level only on windows created visible, and eframe creates them
    // hidden
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
}
