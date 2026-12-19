use super::Action;
use super::widgets::{Labels, copy_button, field, icon_button, icon_slot, submit_pressed};
use crate::config::{self, Config};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{
    Align, Event, FocusDirection, Frame, Id, InputState, Key, Layout, Margin, Modifiers, Panel,
    RichText, ScrollArea, TextEdit, Ui,
};
use egui_material_icons::icons::ICON_EDIT;
use std::path::PathBuf;

const MAX_SHOWN_ENTRIES: usize = 100;
const FOOTER_GAP: i8 = 6;
const SELECTION_HINT: &str = if cfg!(target_os = "macos") {
    "Up/Down, or Ctrl/Cmd/Opt + J/K or N/P to move the selection"
} else {
    "Up/Down, or Ctrl/Alt + J/K or N/P to move the selection"
};

#[derive(Clone, Copy, PartialEq)]
pub enum PathSetting {
    Gpg,
    Store,
    Git,
}

pub struct Paths {
    config: String,
    pub gpg: Option<PathBuf>,
    pub store: Option<PathBuf>,
    pub git: Option<PathBuf>,
}

impl Paths {
    pub fn detect(config: &Config) -> Paths {
        Paths {
            config: config::path()
                .map_or_else(|e| e.to_string(), |path| path.display().to_string()),
            gpg: config.detect_gpg(),
            store: config.detect_store(),
            git: config.detect_git(),
        }
    }
}

pub fn display(path: &Option<PathBuf>) -> String {
    path.as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_default()
}

pub struct PathEdit {
    setting: PathSetting,
    value: String,
    focus: bool,
}

#[derive(Default)]
pub struct AccountList {
    list: Vec<String>,
    search: String,
    selected: usize,
    focus_search: bool,
    editing: Option<PathEdit>,
    domain: String,
}

impl AccountList {
    pub fn reset(&mut self, list: Vec<String>, domain: String) {
        self.list = list;
        self.search = domain.clone();
        self.domain = domain;
        self.selected = 0;
        self.focus_search();
    }

    pub fn focus_search(&mut self) {
        self.focus_search = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        paths: &Paths,
        display_server: &str,
        copied: Option<&'static str>,
    ) -> Option<Action> {
        let mut action = None;
        let search_id = Id::unique("search");
        let terms: Vec<String> = self
            .search
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        let shown: Vec<&String> = self
            .list
            .iter()
            .filter(|entry| terms.iter().all(|term| entry.to_lowercase().contains(term)))
            .take(MAX_SHOWN_ENTRIES)
            .collect();
        let add_account = shown.len();
        self.selected = self.selected.min(add_account);

        let mut moved = false;
        if self.editing.is_none() {
            let step = ui.input_mut(selection_step);
            if step != 0 {
                self.selected = self.selected.saturating_add_signed(step).min(add_account);
                moved = true;
                // egui also moves the keyboard focus on arrow keys, and Enter would then click the
                // focused list item instead of opening the selected one
                ui.memory_mut(|m| m.move_focus(FocusDirection::None));
            }
            if submit_pressed(ui) {
                action = Some(match shown.get(self.selected) {
                    Some(entry) => Action::Open(entry.to_string()),
                    None => Action::AddAccount,
                });
            }
        }

        let footer_action = footer_panel(ui, "account-list-footer", |ui| {
            footer(ui, &mut self.editing, paths, display_server, copied)
        });

        let search = ui.add(
            TextEdit::singleline(&mut self.search)
                .id(search_id)
                .hint_text("Search...")
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.focus_search) {
            let mut state = TextEdit::load_state(ui.ctx(), search_id).unwrap_or_default();
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(self.search.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), search_id);
            search.request_focus();
        }
        if search.changed() {
            self.selected = 0;
        }

        ScrollArea::vertical().show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for (index, entry) in shown.iter().enumerate() {
                    let response = ui.selectable_label(index == self.selected, entry.as_str());
                    if moved && index == self.selected {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        action = Some(Action::Open(entry.to_string()));
                    }
                }
                if shown.is_empty() {
                    ui.weak(if terms.is_empty() {
                        "The password store is empty"
                    } else {
                        "No matching entries"
                    });
                }
                let selected = self.selected == add_account;
                let response = ui.selectable_label(selected, "Add account");
                if moved && selected {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    action = Some(Action::AddAccount);
                }
            });
        });

        action.or(footer_action)
    }

    pub fn domain(&self) -> &str {
        &self.domain
    }
}

pub fn footer_panel<R>(ui: &mut Ui, id: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = Frame::new().inner_margin(Margin {
        top: FOOTER_GAP,
        ..Margin::ZERO
    });
    Panel::bottom(id)
        .resizable(false)
        .frame(frame)
        .show(ui, add_contents)
        .inner
}

fn footer(
    ui: &mut Ui,
    editing: &mut Option<PathEdit>,
    paths: &Paths,
    display_server: &str,
    copied: Option<&'static str>,
) -> Option<Action> {
    let mut action = None;
    ui.label(RichText::new(SELECTION_HINT).small().weak());
    let labels = Labels::new(
        ui,
        &[
            "Config path:",
            "gpg path:",
            "pass store:",
            "Display server:",
        ],
    );
    labels.row(ui, "Config path:", |ui| {
        if copy_button(ui, "config-path", copied, "Copy config path") {
            action = Some(Action::CopyNonSecret("config-path", paths.config.clone()));
        }
        ui.add(field(&mut paths.config.as_str()))
            .on_hover_text(&paths.config);
    });
    let gpg = path_row(
        ui,
        editing,
        labels,
        PathSetting::Gpg,
        "gpg path:",
        &display(&paths.gpg),
        "Edit gpg path",
    );
    let store = path_row(
        ui,
        editing,
        labels,
        PathSetting::Store,
        "pass store:",
        &display(&paths.store),
        "Edit pass store path",
    );
    labels.row(ui, "Display server:", |ui| {
        icon_slot(ui);
        ui.add(field(&mut &*display_server))
            .on_hover_text(display_server);
    });
    action.or(gpg).or(store)
}

pub fn path_row(
    ui: &mut Ui,
    editing: &mut Option<PathEdit>,
    labels: Labels,
    setting: PathSetting,
    label: &str,
    detected: &str,
    hover: &str,
) -> Option<Action> {
    labels.row(ui, label, |ui| {
        let Some(edit) = editing.as_mut().filter(|edit| edit.setting == setting) else {
            if icon_button(ui, ICON_EDIT, hover).clicked() {
                *editing = Some(PathEdit {
                    setting,
                    value: detected.to_string(),
                    focus: true,
                });
            }
            ui.add(field(&mut &*detected).hint_text("not found"))
                .on_hover_text(detected);
            return None;
        };
        let response = ui.add(field(&mut edit.value));
        if std::mem::take(&mut edit.focus) {
            response.request_focus();
        }
        if !response.lost_focus() {
            return None;
        }
        let value = std::mem::take(&mut edit.value);
        *editing = None;
        ui.input(|i| i.key_pressed(Key::Enter))
            .then_some(Action::SetPath(setting, value))
    })
}

fn selection_step(input: &mut InputState) -> isize {
    let mut count = |modifiers, key| input.count_and_consume_key(modifiers, key) as isize;
    let arrows = count(Modifiers::NONE, Key::ArrowDown) - count(Modifiers::NONE, Key::ArrowUp);
    let chords: isize = [Modifiers::CTRL, Modifiers::COMMAND, Modifiers::ALT]
        .into_iter()
        .map(|modifiers| {
            count(modifiers, Key::J) + count(modifiers, Key::N)
                - count(modifiers, Key::K)
                - count(modifiers, Key::P)
        })
        .sum();
    if chords != 0 {
        // On macOS, Alt with a letter also types a character, or starts an accent like Alt-N
        input
            .events
            .retain(|event| !matches!(event, Event::Text(_) | Event::Ime(_)));
    }
    arrows + chords
}
