#[cfg(target_os = "macos")]
pub struct PreviousApp(objc2::rc::Retained<objc2_app_kit::NSRunningApplication>);

#[cfg(target_os = "macos")]
impl PreviousApp {
    pub fn capture() -> Option<PreviousApp> {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(PreviousApp)
    }

    pub fn activate(&self) {
        use objc2_app_kit::{NSApplication, NSApplicationActivationOptions};
        use objc2_foundation::{MainThreadMarker, NSOperatingSystemVersion, NSProcessInfo};

        let cooperative = NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(
            NSOperatingSystemVersion {
                majorVersion: 14,
                minorVersion: 0,
                patchVersion: 0,
            },
        );
        // Since macOS 14, an app activates another one only if the active app yields to it
        if cooperative && let Some(mtm) = MainThreadMarker::new() {
            NSApplication::sharedApplication(mtm).yieldActivationToApplication(&self.0);
        }
        self.0
            .activateWithOptions(NSApplicationActivationOptions(0));
    }
}

#[cfg(target_os = "linux")]
pub struct PreviousApp {
    connection: x11rb::rust_connection::RustConnection,
    root: u32,
    net_active_window: u32,
    window: u32,
}

#[cfg(target_os = "linux")]
impl PreviousApp {
    pub fn capture() -> Option<PreviousApp> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

        // Wayland doesn't let clients hand the focus to another app, and winit prefers Wayland when it's available
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots[screen].root;
        let net_active_window = connection
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let window = connection
            .get_property(false, root, net_active_window, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
            .filter(|&window| window != x11rb::NONE)?;
        Some(PreviousApp {
            connection,
            root,
            net_active_window,
            window,
        })
    }

    pub fn activate(&self) {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};

        // Source indication 2, a pager, which window managers obey without focus stealing prevention
        let message = ClientMessageEvent::new(
            32,
            self.window,
            self.net_active_window,
            [2, x11rb::CURRENT_TIME, 0, 0, 0],
        );
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.connection.send_event(false, self.root, mask, message);
        let _ = self.connection.flush();
    }
}
