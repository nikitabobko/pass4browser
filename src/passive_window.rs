#[cfg(target_os = "linux")]
pub fn make_passive(window: &impl winit::raw_window_handle::HasWindowHandle) {
    use winit::raw_window_handle::RawWindowHandle;

    let window = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as u32,
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get(),
        _ => return,
    };
    let Ok((connection, _)) = x11rb::connect(None) else {
        return;
    };
    let _ = set_properties(&connection, window);
}

#[cfg(target_os = "linux")]
fn set_properties(
    connection: &impl x11rb::connection::Connection,
    window: u32,
) -> Result<(), x11rb::errors::ReplyError> {
    use x11rb::properties::WmHints;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;

    let hints = WmHints {
        input: Some(false),
        ..WmHints::new()
    };
    hints.set(connection, window)?.check()?;
    let atom = |name: &[u8]| -> Result<u32, x11rb::errors::ReplyError> {
        Ok(connection.intern_atom(false, name)?.reply()?.atom)
    };
    // GNOME's Alt-Tab and dock activate the most recent visible window of an app, which would be
    // the indicator rather than the minimized window
    let state = [
        atom(b"_NET_WM_STATE_SKIP_TASKBAR")?,
        atom(b"_NET_WM_STATE_SKIP_PAGER")?,
    ];
    connection
        .change_property32(
            PropMode::REPLACE,
            window,
            atom(b"_NET_WM_STATE")?,
            AtomEnum::ATOM,
            &state,
        )?
        // Waiting for the reply also makes sure the request reaches the X server before the
        // connection is dropped: with only a flush, the property was sometimes never set
        .check()?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn make_passive<T>(_window: &T) {}
