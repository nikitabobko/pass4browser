mod config;
mod install;
mod login_suggester;
mod otp;
mod store;

use config::Config;
use login_suggester::LoginSuggester;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, IsTerminal, Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const PROTOCOL_VERSION: u64 = 1;

const HELP: &str = "\
Native-messaging host of the pass4browser browser extension

Usage:
  pass4browser install    Write native-messaging manifests for Chrome, Chromium and Firefox
";

#[derive(Deserialize)]
#[serde(tag = "_cmd", rename_all = "snake_case")]
enum Request {
    List { hostname: String },
    Get {
        entry: String,
        #[serde(default)]
        no_pinentry: bool,
    },
    GetConfig,
    SetConfig { config: Config },
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("install") {
        if let Err(e) = install::install() {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    } else if io::stdout().is_terminal() {
        print!("{HELP}");
    } else {
        let response = read_request()
            .and_then(handle)
            .unwrap_or_else(|e| json!({ "ok": false, "error_msg": e.to_string() }));
        write_response(&response).expect("failed to write the response");
    }
}

fn read_request() -> Result<Request> {
    let mut stdin = io::stdin().lock();
    let mut len = [0; 4];
    stdin.read_exact(&mut len)?;
    let mut body = vec![0; u32::from_ne_bytes(len) as usize];
    stdin.read_exact(&mut body)?;
    let request: Value = serde_json::from_slice(&body)?;
    if request["v"] != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported protocol version {}, the host speaks {PROTOCOL_VERSION}",
            request["v"]
        )
        .into());
    }
    Ok(serde_json::from_value(request)?)
}

fn write_response(response: &Value) -> io::Result<()> {
    let body = response.to_string();
    let mut stdout = io::stdout().lock();
    stdout.write_all(&(body.len() as u32).to_ne_bytes())?;
    stdout.write_all(body.as_bytes())?;
    stdout.flush()
}

fn handle(request: Request) -> Result<Value> {
    Ok(match request {
        Request::List { hostname } => {
            let store = Config::load()?
                .detect_store()
                .ok_or("password store not found")?;
            let (entries, domain) = store::list(&store, &hostname)?;
            json!({ "ok": true, "entries": entries, "domain": domain })
        }
        Request::Get { entry, no_pinentry } => {
            let config = Config::load()?;
            let gpg = config.detect_gpg().ok_or("gpg not found")?;
            let store = config.detect_store().ok_or("password store not found")?;
            let Some(plaintext) = store::decrypt(&gpg, &store, &entry, !no_pinentry)? else {
                return Ok(json!({ "ok": true, "needs_pinentry": true }));
            };
            let lines: Vec<&str> = plaintext.lines().collect();

            let login = config.default_login_suggester.suggest(&entry, &lines);
            let mut seen: Vec<String> = login.clone().into_iter().collect();
            let mut alternatives = Vec::new();
            for suggester in LoginSuggester::builtins() {
                if let Some(alternative) = suggester
                    .suggest(&entry, &lines)
                    .filter(|login| !seen.contains(login))
                {
                    alternatives.push(json!({ "login": alternative, "suggester": serde_json::to_value(&suggester)?["_type"] }));
                    seen.push(alternative);
                }
            }

            let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let otp = lines
                .iter()
                .find(|line| line.starts_with("otpauth://"))
                .map(|line| match otp::totp(line, now) {
                    Ok((code, expires_at)) => {
                        json!({ "ok": true, "code": code, "expires_at": expires_at })
                    }
                    Err(error_msg) => json!({ "ok": false, "error_msg": error_msg }),
                });

            json!({
                "ok": true,
                "password": lines.first().unwrap_or(&""),
                "login": login,
                "alternatives": alternatives,
                "otp": otp,
                "raw": plaintext,
            })
        }
        Request::GetConfig => {
            let config = Config::load()?;
            json!({
                "ok": true,
                "detected": { "gpg_path": config.detect_gpg(), "store_dir": config.detect_store() },
                "config": config,
            })
        }
        Request::SetConfig { config } => {
            config.save()?;
            json!({ "ok": true })
        }
    })
}
