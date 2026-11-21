use crate::secret::Secret;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(tag = "_type", rename_all = "snake_case")]
pub enum LoginSuggester {
    FileName,
    ParentDirName {
        #[serde(default)]
        fallback_login: String,
    },
    FieldByKey {
        keys: Vec<String>,
        #[serde(default)]
        fallback_login: String,
    },
    SecondLine {
        #[serde(default)]
        format: LineFormat,
        #[serde(default)]
        fallback_login: String,
    },
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LineFormat {
    #[default]
    KeyValue,
    Verbatim,
}

impl Default for LoginSuggester {
    fn default() -> Self {
        Self::FieldByKey {
            keys: ["login", "user", "email", "username"]
                .map(String::from)
                .to_vec(),
            fallback_login: String::new(),
        }
    }
}

impl LoginSuggester {
    pub fn builtins() -> [LoginSuggester; 4] {
        [
            Self::FileName,
            Self::ParentDirName {
                fallback_login: String::new(),
            },
            Self::default(),
            Self::SecondLine {
                format: LineFormat::KeyValue,
                fallback_login: String::new(),
            },
        ]
    }

    pub fn fallback_login(&self) -> &str {
        match self {
            Self::FileName => "",
            Self::ParentDirName { fallback_login }
            | Self::FieldByKey { fallback_login, .. }
            | Self::SecondLine { fallback_login, .. } => fallback_login,
        }
    }

    /// `lines` are the lines of the decrypted file, the password line included
    pub fn suggest(&self, entry: &str, lines: &Secret<Vec<&str>>) -> Option<Secret> {
        lines
            .as_ref()
            .map(|lines| {
                let mut components = entry.rsplit('/');
                let found = match self {
                    Self::FileName => components.next(),
                    Self::ParentDirName { .. } => components.nth(1),
                    Self::FieldByKey { keys, .. } => {
                        let fields: Vec<_> = lines
                            .iter()
                            .skip(1)
                            .filter_map(|line| line.split_once(':'))
                            .collect();
                        keys.iter().find_map(|key| {
                            fields
                                .iter()
                                .find(|(field_key, _)| field_key.trim().eq_ignore_ascii_case(key))
                                .map(|(_, value)| *value)
                        })
                    }
                    Self::SecondLine { format, .. } => {
                        let line = lines
                            .get(1)
                            .copied()
                            .filter(|line| !line.starts_with("otpauth://"));
                        line.map(|line| match format {
                            LineFormat::Verbatim => line,
                            LineFormat::KeyValue => {
                                line.split_once(':').map_or(line, |(_, value)| value)
                            }
                        })
                    }
                };
                [found.unwrap_or_default().trim(), self.fallback_login()]
                    .into_iter()
                    .find(|login| !login.is_empty())
                    .map(String::from)
            })
            .transpose()
    }
}

#[cfg(test)]
#[path = "login_suggester_tests.rs"]
mod tests;
