use crate::Result;
use crate::login_suggester::LoginSuggesters;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const VERSION: u32 = 1;

const HEADER: &str = "\
// The config is managed by pass4browser binary.
// Editing by hand is possible, but be careful.
// Do not add your own comments - they won't be preserved.
";

#[derive(Serialize, Deserialize)]
pub struct Config {
    version: u32,
    #[serde(default)]
    pub login_suggesters: LoginSuggesters,
    #[serde(default)]
    pub global_fallback_login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpg_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store_dir: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_path: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: VERSION,
            login_suggesters: LoginSuggesters::default(),
            global_fallback_login: String::new(),
            gpg_path: None,
            store_dir: None,
            git_path: None,
        }
    }
}

impl Config {
    pub fn load() -> Result<Config> {
        let path = path()?;
        let text = match fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(format!("{}: {e}", path.display()).into()),
        };
        let json = text
            .lines()
            // Blank out comment lines instead of dropping them, so that line numbers in parse errors
            // match the file
            .map(|line| {
                if line.trim_start().starts_with("//") {
                    ""
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let config = serde_json::from_str::<Config>(&json)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn save(&self) -> Result {
        let path = path()?;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(
            path,
            format!("{HEADER}{}\n", serde_json::to_string_pretty(self)?),
        )?;
        Ok(())
    }

    fn validate(&self) -> Result {
        if self.version != VERSION {
            return Err(format!(
                "unsupported config version {}, the host supports {VERSION}",
                self.version
            )
            .into());
        }
        Ok(())
    }

    pub fn detect_gpg(&self) -> Option<PathBuf> {
        detect_binary(&self.gpg_path, "gpg")
    }

    pub fn detect_git(&self) -> Option<PathBuf> {
        detect_binary(&self.git_path, "git")
    }

    pub fn detect_store(&self) -> Option<PathBuf> {
        let env_dir = env::var_os("PASSWORD_STORE_DIR").map(PathBuf::from);
        let default_dir = home_dir().ok().map(|home| home.join(".password-store"));
        [self.store_dir.clone(), env_dir, default_dir]
            .into_iter()
            .flatten()
            .find(|path| path.is_dir())
    }
}

fn detect_binary(configured: &Option<PathBuf>, name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let dirs = env::split_paths(&path).chain(fallback_bin_dirs());
    configured
        .clone()
        .into_iter()
        .chain(dirs.map(|dir| dir.join(name)))
        .find(|path| path.is_file())
}

fn fallback_bin_dirs() -> Vec<PathBuf> {
    let system: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/local/MacGPG2/bin",
            "/opt/local/bin",
        ]
    } else {
        &[
            "/usr/local/bin",
            "/usr/bin",
            "/home/linuxbrew/.linuxbrew/bin",
        ]
    };
    let nix_user = [
        home_dir().ok().map(|home| home.join(".nix-profile/bin")),
        env::var_os("USER").map(|user| Path::new("/etc/profiles/per-user").join(user).join("bin")),
    ];
    let nix_system = [
        "/run/current-system/sw/bin",
        "/nix/var/nix/profiles/default/bin",
    ];
    system
        .iter()
        .map(PathBuf::from)
        .chain(nix_user.into_iter().flatten())
        .chain(nix_system.map(PathBuf::from))
        .collect()
}

pub fn home_dir() -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?))
}

pub fn path() -> Result<PathBuf> {
    Ok(home_dir()?.join(".config/pass4browser/pass4browser.json"))
}
