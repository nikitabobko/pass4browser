use crate::Result;
use crate::config::home_dir;
use serde_json::json;
use std::{env, fs};

// Must match `key` in extension/manifest.chrome.json and `browser_specific_settings.gecko.id` in extension/manifest.firefox.json
const CHROME_ORIGIN: &str = "chrome-extension://abpnaidobknlnmmlgkalnmdgombpgedl/";
const FIREFOX_EXTENSION_ID: &str = "pass4browser@bobko";

#[cfg(target_os = "macos")]
const MANIFEST_DIRS: [(&str, &str); 3] = [
    (
        "chrome",
        "Library/Application Support/Google/Chrome/NativeMessagingHosts",
    ),
    (
        "chromium",
        "Library/Application Support/Chromium/NativeMessagingHosts",
    ),
    (
        "firefox",
        "Library/Application Support/Mozilla/NativeMessagingHosts",
    ),
];

#[cfg(not(target_os = "macos"))]
const MANIFEST_DIRS: [(&str, &str); 3] = [
    ("chrome", ".config/google-chrome/NativeMessagingHosts"),
    ("chromium", ".config/chromium/NativeMessagingHosts"),
    ("firefox", ".mozilla/native-messaging-hosts"),
];

pub fn install(target: Option<&str>) -> Result {
    let target = target
        .filter(|target| {
            *target == "all" || MANIFEST_DIRS.iter().any(|(browser, ..)| browser == target)
        })
        .ok_or("usage: pass4browser install (all|firefox|chrome|chromium)")?;
    let home = home_dir()?;
    let binary = env::current_exe()?;
    eprintln!(
        "Registerring this binary ('{}') at the following manifests:",
        binary.to_string_lossy()
    );
    for (browser, dir) in MANIFEST_DIRS
        .into_iter()
        .filter(|(browser, _)| target == "all" || *browser == target)
    {
        let (allowed_key, allowed_extension) = if browser == "firefox" {
            ("allowed_extensions", FIREFOX_EXTENSION_ID)
        } else {
            ("allowed_origins", CHROME_ORIGIN)
        };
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
        eprintln!("  '{}'", file.display());
    }
    Ok(())
}
