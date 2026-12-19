#[cfg(target_os = "linux")]
pub fn detect(window: &impl winit::raw_window_handle::HasWindowHandle) -> String {
    use winit::raw_window_handle::RawWindowHandle;

    let var = |name| std::env::var(name).unwrap_or_else(|_| "unset".into());
    let kind = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Wayland(_)) => "Wayland",
        Ok(RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)) => {
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                "XWayland"
            } else {
                "X11"
            }
        }
        _ => "unknown",
    };
    format!(
        "{kind} (DISPLAY={}, WAYLAND_DISPLAY={})",
        var("DISPLAY"),
        var("WAYLAND_DISPLAY")
    )
}

#[cfg(not(target_os = "linux"))]
pub fn detect<T>(_window: &T) -> String {
    std::env::consts::OS.to_string()
}
