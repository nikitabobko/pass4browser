use crate::Result;

#[cfg(target_os = "macos")]
pub fn copy(text: &str) -> Result<()> {
    arboard::Clipboard::new()?.set_text(text)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub const KEEPER_ARG: &str = "__clipboard-keeper";

// X11 and Wayland serve the clipboard from the process that set it, and the window usually closes
// right after copying, so a detached child keeps serving it until another app takes the clipboard
#[cfg(target_os = "linux")]
pub fn copy(text: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut keeper = Command::new(std::env::current_exe()?)
        .arg(KEEPER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()?;
    keeper.stdin.take().unwrap().write_all(text.as_bytes())?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn keep() -> Result<()> {
    use arboard::SetExtLinux;
    use std::io::Read;

    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    arboard::Clipboard::new()?.set().wait().text(text)?;
    Ok(())
}
