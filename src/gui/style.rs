use eframe::egui::{Color32, Context, CornerRadius, Style};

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

/// winit can't tell the system theme on Linux, and egui falls back to dark then. Choosing the
/// theme also gets egui to ask for it in the titlebar
#[cfg(target_os = "linux")]
pub fn follow_system_theme(ctx: &Context) {
    ctx.set_theme(linux_system_theme());
}

#[cfg(not(target_os = "linux"))]
pub fn follow_system_theme(_ctx: &Context) {}

/// The color scheme that the desktop portal reports, the one GTK and Qt apps follow. Light when
/// there is no portal to ask, as desktops are by default
#[cfg(target_os = "linux")]
fn linux_system_theme() -> eframe::egui::Theme {
    use ashpd::desktop::settings::{ColorScheme, Settings};
    use ashpd::zbus;
    use eframe::egui::Theme;
    use std::time::Duration;

    let scheme = zbus::block_on(async {
        let connection = zbus::connection::Builder::session()?
            .method_timeout(Duration::from_millis(500))
            .build()
            .await?;
        Settings::with_connection(connection)
            .await?
            .color_scheme()
            .await
    });
    match scheme {
        Ok(ColorScheme::PreferDark) => Theme::Dark,
        Ok(ColorScheme::PreferLight | ColorScheme::NoPreference) | Err(_) => Theme::Light,
    }
}
