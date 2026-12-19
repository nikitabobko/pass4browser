use crate::secret::Secret;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Button, Color32, Key, Layout, Modifiers, Response, TextEdit, TextFormat,
    TextStyle, TextWrapMode, Ui, WidgetText, vec2,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{
    ICON_CHECK, ICON_CONTENT_COPY, ICON_STAR, ICON_VISIBILITY, ICON_VISIBILITY_OFF,
};

pub const ICON_SIZE: f32 = 16.0;
pub const ICON_BUTTON_SIZE: f32 = 24.0;
pub const ACTIONS_GAP: f32 = 4.0;
pub const COMMAND_KEY: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

pub fn edit_button(ui: &mut Ui) -> bool {
    let edit = Button::new("Edit raw").shortcut_text(format!("{COMMAND_KEY}+E"));
    ui.add(edit).clicked()
}

/// A label column as wide as the widest label of a screen
#[derive(Clone, Copy)]
pub struct Labels {
    width: f32,
}

impl Labels {
    pub fn new(ui: &Ui, labels: &[&str]) -> Labels {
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
    pub fn row<R>(self, ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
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

pub fn actions(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    ui.add_space(ACTIONS_GAP);
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), add_contents);
}

pub fn field(text: &mut dyn egui::TextBuffer) -> TextEdit<'_> {
    TextEdit::singleline(text).desired_width(f32::INFINITY)
}

pub fn secret_field<T: egui::TextBuffer>(text: &mut Secret<T>) -> TextEdit<'_> {
    TextEdit::singleline(text.expose_secret_mut()).desired_width(f32::INFINITY)
}

pub fn icon_button(ui: &mut Ui, icon: MaterialIcon, hover: &str) -> Response {
    let button = Button::new(icon.outlined().rich_text().size(ICON_SIZE));
    ui.add_sized([ICON_BUTTON_SIZE, ICON_BUTTON_SIZE], button)
        .on_hover_text(hover)
}

pub fn icon_slot(ui: &mut Ui) {
    ui.scope(|ui| {
        ui.set_invisible();
        icon_button(ui, ICON_CHECK, "");
    });
}

pub fn copy_button(
    ui: &mut Ui,
    key: &'static str,
    copied: Option<&'static str>,
    hover: &str,
) -> bool {
    let icon = if copied == Some(key) {
        ICON_CHECK
    } else {
        ICON_CONTENT_COPY
    };
    icon_button(ui, icon, hover).clicked()
}

pub fn reveal_button(ui: &mut Ui, revealed: bool, hover: &str) -> bool {
    let icon = if revealed {
        ICON_VISIBILITY_OFF
    } else {
        ICON_VISIBILITY
    };
    icon_button(ui, icon, hover).clicked()
}

pub fn star_button(ui: &mut Ui, starred: bool, hover: &str) -> bool {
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

pub fn primary_button(ui: &mut Ui, text: &str, key: &str) -> Response {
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

pub fn cancel_button(ui: &mut Ui, text: &str) -> Response {
    let key_color = ui.visuals().weak_text_color();
    ui.button(key_hint_label(
        ui,
        text,
        "Esc",
        Color32::PLACEHOLDER,
        key_color,
    ))
}

pub fn cancel_pressed(ui: &mut Ui) -> bool {
    // Read before `input_mut`, which holds the context lock that this takes again
    let popup_open = ui.ctx().any_popup_open();
    !popup_open && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
}

/// Cmd or Ctrl with `key` on macOS, Ctrl with `key` elsewhere
pub fn command_pressed(ui: &mut Ui, key: Key) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key) || i.consume_key(Modifiers::CTRL, key))
}

pub fn submit_pressed(ui: &mut Ui) -> bool {
    let ctx = ui.ctx();
    (ctx.memory(|m| m.focused()).is_none() || ctx.text_edit_focused())
        && ui.input(|i| i.key_pressed(Key::Enter))
}
