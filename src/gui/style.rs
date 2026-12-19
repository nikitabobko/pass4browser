use eframe::egui::{Color32, CornerRadius, Style};

pub fn square_corners(style: &mut Style) {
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

pub fn yellow_accent(style: &mut Style) {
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
