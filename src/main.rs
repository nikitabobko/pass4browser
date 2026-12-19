mod clipboard;
mod config;
mod display_server;
mod generate_password;
mod gui;
mod install;
mod login_suggester;
mod mouse_pointer;
mod otp;
mod passive_window;
mod password_store;
mod previous_app;
mod protocol;
mod secret;

use gui::Browser;
use protocol::{FieldKind, Incoming, Page};
use std::io::{self, IsTerminal};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "\
Native-messaging host of the pass4browser browser extension

Usage:
  pass4browser install (all|firefox|chrome|chrome-canary|chromium)...
      Write the native-messaging manifests for the given browsers
  pass4browser uninstall (all|firefox|chrome|chrome-canary|chromium)...
      Remove the native-messaging manifests written by `install` for the given browsers
  pass4browser status
      Show the native-messaging manifests of pass4browser, the per-user and the system-wide ones
  pass4browser fake-browser
      Open the window for a fake https://example.com page. The messages from and to the fake
      browser are printed as JSON lines
";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("install") => exit_on_error(install::install(&args[2..])),
        Some("uninstall") => exit_on_error(install::uninstall(&args[2..])),
        Some("status") => exit_on_error(install::status()),
        Some(clipboard::KEEPER_ARG) => exit_on_error(clipboard::keep()),
        Some("fake-browser") => exit_on_error(run_fake_session()),
        _ if io::stdout().is_terminal() || io::stdin().is_terminal() => print!("{HELP}"),
        _ => {
            if let Err(error) = run_session() {
                if let Err(e) = gui::show_error(&error.to_string()) {
                    eprintln!("error: {error}\nfailed to show it: {e}");
                }
                std::process::exit(1);
            }
        }
    }
}

fn exit_on_error(result: Result) {
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run_session() -> Result {
    let page = protocol::read_start(&mut io::stdin().lock())?;
    gui::run(page, Browser::Native)
}

fn run_fake_session() -> Result {
    let page = Page {
        origin: "https://example.com".into(),
        hostname: "example.com".into(),
        fields: vec![FieldKind::Login, FieldKind::Password, FieldKind::Otp],
    };
    let start = Incoming::Start {
        v: protocol::VERSION,
        page: page.clone(),
    };
    println!("{}", serde_json::to_string(&start)?);
    gui::run(page, Browser::Fake)
}
