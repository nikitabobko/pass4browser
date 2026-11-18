use crate::Result;
use crate::config::home_dir;
use serde_json::json;
use std::{env, fs};

// Must match `key` and `browser_specific_settings.gecko.id` in extension/manifest.json
const CHROME_ORIGIN: &str = "chrome-extension://abpnaidobknlnmmlgkalnmdgombpgedl/";
const FIREFOX_EXTENSION_ID: &str = "pass4browser@bobko";

#[cfg(target_os = "macos")]
const MANIFEST_DIRS: [(&str, &str, &str, &str); 3] = [
    (
        "chrome",
        "Library/Application Support/Google/Chrome/NativeMessagingHosts",
        "allowed_origins",
        CHROME_ORIGIN,
    ),
    (
        "chromium",
        "Library/Application Support/Chromium/NativeMessagingHosts",
        "allowed_origins",
        CHROME_ORIGIN,
    ),
    (
        "firefox",
        "Library/Application Support/Mozilla/NativeMessagingHosts",
        "allowed_extensions",
        FIREFOX_EXTENSION_ID,
    ),
];

#[cfg(not(target_os = "macos"))]
const MANIFEST_DIRS: [(&str, &str, &str, &str); 3] = [
    (
        "chrome",
        ".config/google-chrome/NativeMessagingHosts",
        "allowed_origins",
        CHROME_ORIGIN,
    ),
    (
        "chromium",
        ".config/chromium/NativeMessagingHosts",
        "allowed_origins",
        CHROME_ORIGIN,
    ),
    (
        "firefox",
        ".mozilla/native-messaging-hosts",
        "allowed_extensions",
        FIREFOX_EXTENSION_ID,
    ),
];

const USAGE: &str = "pass4browser install <all|firefox|chrome|chromium>";

pub fn install(target: Option<&str>) -> Result<()> {
    let target = target
        .filter(|target| {
            *target == "all" || MANIFEST_DIRS.iter().any(|(browser, ..)| browser == target)
        })
        .ok_or(format!("usage: {USAGE}"))?;
    let home = home_dir()?;
    let binary = env::current_exe()?;
    eprintln!(
        "I will register this binary: '{}' at the following manifests:",
        binary.to_string_lossy()
    );
    for (_, dir, allowed_key, allowed_extension) in MANIFEST_DIRS
        .into_iter()
        .filter(|(browser, ..)| target == "all" || *browser == target)
    {
        let manifest = json!({
            "name": "pass4browser",
            "description": "Native host of the pass4browser extension",
            "path": binary,
            "type": "stdio",
            allowed_key: [allowed_extension],
        });
        let file_parent = home.join(dir);
        let file = file_parent.join("pass4browser.json");
        fs::create_dir_all(file_parent)?;
        fs::write(&file, serde_json::to_string_pretty(&manifest)? + "\n")?;
        eprintln!("Created a file: '{}'", file.display());
    }
    Ok(())
}
