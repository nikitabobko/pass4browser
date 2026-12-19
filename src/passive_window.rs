#[cfg(target_os = "linux")]
pub fn refuse_focus(window: &impl winit::raw_window_handle::HasWindowHandle) {
    use winit::raw_window_handle::RawWindowHandle;
    use x11rb::connection::Connection;
    use x11rb::properties::WmHints;

    let window = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as u32,
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get(),
        _ => return,
    };
    let Ok((connection, _)) = x11rb::connect(None) else {
        return;
    };
    let hints = WmHints {
        input: Some(false),
        ..WmHints::new()
    };
    if let Ok(cookie) = hints.set(&connection, window) {
        cookie.ignore_error();
    }
    let _ = connection.flush();
}

#[cfg(not(target_os = "linux"))]
pub fn refuse_focus<T>(_window: &T) {}
