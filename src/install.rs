use crate::Result;
use crate::config::home_dir;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

// Must match `key` in extension/manifest.chrome.json and `browser_specific_settings.gecko.id` in extension/manifest.firefox.json
const CHROME_ORIGIN: &str = "chrome-extension://abpnaidobknlnmmlgkalnmdgombpgedl/";
const FIREFOX_EXTENSION_ID: &str = "pass4browser@bobko";
const MANIFEST_FILE: &str = "pass4browser.json";

#[derive(PartialEq)]
enum Os {
    Linux,
    MacOs,
}

const CURRENT_OS: Os = if cfg!(target_os = "macos") {
    Os::MacOs
} else {
    Os::Linux
};

#[rustfmt::skip]
const MANIFEST_DIRS: &[(&str, Os, &str)] = &[
    ("chrome", Os::Linux, "/etc/opt/chrome/native-messaging-hosts"),
    ("chrome", Os::Linux, "~/.config/google-chrome/NativeMessagingHosts"),
    ("chrome", Os::MacOs, "/Library/Google/Chrome/NativeMessagingHosts"),
    ("chrome", Os::MacOs, "~/Library/Application Support/Google/Chrome/NativeMessagingHosts"),

    // Chrome channels share the system-wide dirs of "chrome"
    ("chrome-canary", Os::Linux, "~/.config/google-chrome-canary/NativeMessagingHosts"),
    ("chrome-canary", Os::MacOs, "~/Library/Application Support/Google/Chrome Canary/NativeMessagingHosts"),

    ("chromium", Os::Linux, "/etc/chromium/native-messaging-hosts"),
    ("chromium", Os::Linux, "~/.config/chromium/NativeMessagingHosts"),
    ("chromium", Os::MacOs, "/Library/Application Support/Chromium/NativeMessagingHosts"),
    ("chromium", Os::MacOs, "~/Library/Application Support/Chromium/NativeMessagingHosts"),

    ("firefox", Os::Linux, "/usr/lib/mozilla/native-messaging-hosts"),
    ("firefox", Os::Linux, "/usr/lib64/mozilla/native-messaging-hosts"),
    ("firefox", Os::Linux, "~/.mozilla/native-messaging-hosts"),
    ("firefox", Os::MacOs, "/Library/Application Support/Mozilla/NativeMessagingHosts"),
    ("firefox", Os::MacOs, "~/Library/Application Support/Mozilla/NativeMessagingHosts"),
];

fn manifest_dirs() -> impl Iterator<Item = (&'static str, &'static str)> {
    MANIFEST_DIRS
        .iter()
        .filter(|(_, os, _)| *os == CURRENT_OS)
        .map(|&(browser, _, dir)| (browser, dir))
}

fn allowed_extension(browser: &str) -> (&'static str, &'static str) {
    if browser == "firefox" {
        ("allowed_extensions", FIREFOX_EXTENSION_ID)
    } else {
        ("allowed_origins", CHROME_ORIGIN)
    }
}

pub fn install(target: Option<&str>) -> Result {
    let target = target
        .filter(|target| *target == "all" || manifest_dirs().any(|(browser, _)| browser == *target))
        .ok_or("usage: pass4browser install (all|firefox|chrome|chrome-canary|chromium)")?;
    let home = home_dir()?;
    let binary = env::current_exe()?;
    eprintln!(
        "Registerring this binary ('{}') at the following manifests:",
        binary.to_string_lossy()
    );
    for (browser, dir) in
        manifest_dirs().filter(|(browser, _)| target == "all" || *browser == target)
    {
        let Some(dir) = dir.strip_prefix("~/") else {
            continue;
        };
        let (allowed_key, allowed_extension) = allowed_extension(browser);
        let manifest = json!({
            "name": "pass4browser",
            "description": "Native host of the pass4browser extension",
            "path": binary,
            "type": "stdio",
            allowed_key: [allowed_extension],
        });
        let file_parent = home.join(dir);
        let file = file_parent.join(MANIFEST_FILE);
        fs::create_dir_all(file_parent)?;
        fs::write(&file, serde_json::to_string_pretty(&manifest)? + "\n")?;
        eprintln!("  '{}'", file.display());
    }
    Ok(())
}

pub fn status() -> Result {
    let home = home_dir()?;
    let binary = fs::canonicalize(env::current_exe()?)?;
    let mut found = false;
    for (browser, dir) in manifest_dirs() {
        let dir = match dir.strip_prefix("~/") {
            Some(dir) => home.join(dir),
            None => PathBuf::from(dir),
        };
        let file = dir.join(MANIFEST_FILE);
        let content = match fs::read_to_string(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            content => content,
        };
        found = true;
        println!("{browser}: '{}'", file.display());
        let checked = content
            .map_err(Into::into)
            .and_then(|content| check_manifest(&content, browser, &binary));
        if let Err(e) = checked {
            println!("  error: {e}");
        }
    }
    if !found {
        println!("No manifests found. Run `pass4browser install`");
    }
    Ok(())
}

fn check_manifest(content: &str, browser: &str, binary: &Path) -> Result {
    let manifest: Value = serde_json::from_str(content)?;
    let path = manifest["path"].as_str().ok_or("no `path`")?;
    let target = match fs::canonicalize(path) {
        Err(_) => "doesn't exist",
        Ok(target) if target == binary => "this binary",
        Ok(_) => "another binary",
    };
    println!("  path: '{path}' ({target})");
    let (allowed_key, allowed_extension) = allowed_extension(browser);
    let allowed = manifest[allowed_key]
        .as_array()
        .is_some_and(|allowed| allowed.contains(&json!(allowed_extension)));
    if !allowed {
        println!("  error: `{allowed_key}` doesn't contain '{allowed_extension}'");
    }
    Ok(())
}
