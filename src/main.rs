mod clipboard;
mod config;
mod generate_password;
mod gui;
mod install;
mod login_suggester;
mod mouse_pointer;
mod otp;
mod password_store;
mod protocol;
mod secret;

use config::Config;
use protocol::Outgoing;
use std::io::{self, IsTerminal};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "\
Native-messaging host of the pass4browser browser extension

Usage:
  pass4browser install (all|firefox|chrome|chromium)
      Write the native-messaging manifest for the given browser, or for all of them
";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("install") => exit_on_error(install::install(args.get(2).map(String::as_str))),
        Some(clipboard::KEEPER_ARG) => exit_on_error(clipboard::keep()),
        _ if io::stdout().is_terminal() || io::stdin().is_terminal() => print!("{HELP}"),
        _ => {
            if let Err(e) = run_session() {
                let error = Outgoing::Error {
                    error_msg: e.to_string(),
                };
                protocol::write(&mut io::stdout().lock(), &error)
                    .expect("failed to write the error");
                std::process::exit(1);
            }
        }
    }
}

fn exit_on_error(result: Result<()>) {
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run_session() -> Result<()> {
    let page = protocol::read_start(&mut io::stdin().lock())?;
    gui::run(page, Config::load()?)
}
