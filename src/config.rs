use crate::Result;
use crate::login_suggester::LoginSuggester;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const VERSION: u32 = 1;

const HEADER: &str = "\
// The config is managed by pass4browser binary.
// Avoid editing by hand if possible.
// Do not add your own comments.
";

#[derive(Serialize, Deserialize)]
pub struct Config {
    version: u32,
    pub default_login_suggester: LoginSuggester,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub automatically_copy_otp_on_autofill: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpg_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store_dir: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_path: Option<PathBuf>,
}

fn is_true(value: &bool) -> bool {
    *value
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: VERSION,
            default_login_suggester: LoginSuggester::default(),
            automatically_copy_otp_on_autofill: true,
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
            .skip_while(|line| line.starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let Ok(config) = serde_json::from_str::<Config>(&json) else {
            let config = Config::default();
            config.save()?;
            return Ok(config);
        };
        config.validate()?;
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        self.validate()?;
        let path = path()?;
        // Write to a temp file and rename, so that a crash mid-write or a concurrent host process
        // (each request is its own process, and browsers share the file) never sees a truncated
        // config. `load` replaces a config it can't parse with the default one, so a truncated
        // config would lose the settings.
        // Concurrent saves still race on the temp file; the last rename wins.
        let tmp = path.with_extension("json.tmp");
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(
            &tmp,
            format!("{HEADER}{}\n", serde_json::to_string_pretty(self)?),
        )?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    fn validate(&self) -> Result<()> {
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
    let in_path = env::split_paths(&path).map(|dir| dir.join(name));
    let homebrew = cfg!(target_os = "macos").then(|| Path::new("/opt/homebrew/bin").join(name));
    configured
        .clone()
        .into_iter()
        .chain(in_path)
        .chain(homebrew)
        .find(|path| path.is_file())
}

pub fn home_dir() -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?))
}

pub fn path() -> Result<PathBuf> {
    Ok(home_dir()?.join(".config/pass4browser/config.json5"))
}
