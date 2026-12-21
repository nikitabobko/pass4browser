use super::Action;
use super::widgets::{Labels, field, icon_button};
use crate::config::{self, Config};
use eframe::egui::{Frame, Key, Margin, Panel, Ui};
use egui_material_icons::icons::ICON_EDIT;
use std::path::PathBuf;

const FOOTER_GAP: i8 = 6;

#[derive(Clone, Copy, PartialEq)]
pub enum PathSetting {
    Gpg,
    Store,
    Git,
}

pub struct Paths {
    pub config: String,
    pub binary: String,
    pub gpg: Option<PathBuf>,
    pub store: Option<PathBuf>,
    pub git: Option<PathBuf>,
}

impl Paths {
    pub fn detect(config: &Config) -> Paths {
        Paths {
            config: config::path()
                .map_or_else(|e| e.to_string(), |path| path.display().to_string()),
            binary: std::env::current_exe()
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
