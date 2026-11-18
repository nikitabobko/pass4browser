use eframe::egui::{Pos2, Rect, pos2, vec2};

/// In logical points, with the origin at the top-left corner of the primary screen
pub struct MousePointer {
    pub position: Pos2,
    pub screen: Rect,
}

#[cfg(target_os = "macos")]
pub fn locate(_pixels_per_point: f32) -> Option<MousePointer> {
    use objc2_app_kit::{NSEvent, NSScreen};
    use objc2_foundation::{MainThreadMarker, NSRect};

    let screens = NSScreen::screens(MainThreadMarker::new()?);
    // Cocoa's origin is the bottom-left corner of the primary screen, and y grows upwards
    let primary_height = screens.firstObject()?.frame().size.height;
    let flip = |rect: NSRect| {
        Rect::from_min_size(
            pos2(
                rect.origin.x as f32,
                (primary_height - rect.origin.y - rect.size.height) as f32,
            ),
            vec2(rect.size.width as f32, rect.size.height as f32),
        )
    };
    let mouse = NSEvent::mouseLocation();
    let position = pos2(mouse.x as f32, (primary_height - mouse.y) as f32);
    let screen = screens
        .iter()
        .find(|screen| flip(screen.frame()).contains(position))?;
    Some(MousePointer {
        position,
        screen: flip(screen.visibleFrame()),
    })
}

#[cfg(target_os = "linux")]
pub fn locate(pixels_per_point: f32) -> Option<MousePointer> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;

    // Wayland doesn't let clients position their windows, and winit prefers Wayland when it's available
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return None;
    }
    let (connection, screen) = x11rb::connect(None).ok()?;
    let screen = &connection.setup().roots[screen];
    let pointer = connection.query_pointer(screen.root).ok()?.reply().ok()?;
    Some(MousePointer {
        position: pos2(pointer.root_x.into(), pointer.root_y.into()) / pixels_per_point,
        screen: Rect::from_min_size(
            Pos2::ZERO,
            vec2(
                screen.width_in_pixels.into(),
                screen.height_in_pixels.into(),
            ) / pixels_per_point,
        ),
    })
}
