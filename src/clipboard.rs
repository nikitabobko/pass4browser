use crate::Result;
use crate::secret::Secret;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const KEEPER_ARG: &str = "__clipboard-keeper";
const CLEAR_AFTER: Duration = Duration::from_secs(45);

// X11 and Wayland serve the clipboard from the process that set it, and the window usually closes
// right after copying, so a detached child keeps serving it until another app takes the clipboard
pub fn copy(text: &str) -> Result<()> {
    let mut keeper = Command::new(std::env::current_exe()?)
        .arg(KEEPER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()?;
    keeper
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())?;
    Ok(())
}

pub fn copy_secret(text: &Secret<String>) -> Result<()> {
    copy(text.expose_secret())
}

fn read_stdin() -> Result<Secret<String>> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    Ok(Secret::new(text))
}

#[cfg(target_os = "macos")]
pub fn keep() -> Result<()> {
    use arboard::SetExtApple;
    use objc2_app_kit::NSPasteboard;

    let mut clipboard = arboard::Clipboard::new()?;
    clipboard
        .set()
        .exclude_from_history()
        .text(read_stdin()?.expose_secret())?;
    let change_count = NSPasteboard::generalPasteboard().changeCount();
    std::thread::sleep(CLEAR_AFTER);
    if NSPasteboard::generalPasteboard().changeCount() == change_count {
        clipboard.clear()?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn keep() -> Result<()> {
    use arboard::SetExtLinux;
    use std::sync::mpsc;
    use std::thread;

    let text = read_stdin()?;
    let (served_tx, served) = mpsc::channel();
    // `wait_until` doesn't wait on Wayland, so the deadline is kept here instead
    thread::spawn(move || {
        let result = arboard::Clipboard::new().and_then(|mut clipboard| {
            clipboard
                .set()
                .exclude_from_history()
                .wait()
                .text(text.expose_secret())
        });
        let _ = served_tx.send(result);
    });
    match served.recv_timeout(CLEAR_AFTER) {
        Ok(result) => Ok(result?),
        // Exits with the clipboard still alive: dropping it would hand the text over to the
        // clipboard manager on X11
        Err(_) => Ok(()),
    }
}
