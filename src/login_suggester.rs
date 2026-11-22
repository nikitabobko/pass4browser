use crate::secret::Secret;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SuggesterKind {
    FileName,
    ParentDirName,
    #[default]
    FieldByKey,
    SecondLine,
}

impl SuggesterKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::FileName => "file_name",
            Self::ParentDirName => "parent_dir_name",
            Self::FieldByKey => "field_by_key",
            Self::SecondLine => "second_line",
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LoginSuggesters {
    pub default: SuggesterKind,
    pub field_by_key: FieldByKey,
    pub second_line: SecondLine,
}

impl LoginSuggesters {
    pub fn all(&self) -> [LoginSuggester; 4] {
        [
            LoginSuggester::FileName,
            LoginSuggester::ParentDirName,
            LoginSuggester::FieldByKey(self.field_by_key.clone()),
            LoginSuggester::SecondLine(self.second_line),
        ]
    }

    pub fn set(&mut self, suggester: LoginSuggester) {
        match suggester {
            LoginSuggester::FileName | LoginSuggester::ParentDirName => {}
            LoginSuggester::FieldByKey(settings) => self.field_by_key = settings,
            LoginSuggester::SecondLine(settings) => self.second_line = settings,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct FieldByKey {
    pub keys: Vec<String>,
}

impl Default for FieldByKey {
    fn default() -> Self {
        FieldByKey {
            keys: ["login", "user", "email", "username"]
                .map(String::from)
                .to_vec(),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
#[serde(default)]
pub struct SecondLine {
    pub format: LineFormat,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LineFormat {
    #[default]
    KeyValue,
    Verbatim,
}

pub enum LoginSuggester {
    FileName,
    ParentDirName,
    FieldByKey(FieldByKey),
    SecondLine(SecondLine),
}

impl LoginSuggester {
    pub fn kind(&self) -> SuggesterKind {
        match self {
            Self::FileName => SuggesterKind::FileName,
            Self::ParentDirName => SuggesterKind::ParentDirName,
            Self::FieldByKey(_) => SuggesterKind::FieldByKey,
            Self::SecondLine(_) => SuggesterKind::SecondLine,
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
                    Self::ParentDirName => components.nth(1),
                    Self::FieldByKey(FieldByKey { keys }) => {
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
                    Self::SecondLine(SecondLine { format }) => {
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
                found
                    .map(str::trim)
                    .filter(|login| !login.is_empty())
                    .map(String::from)
            })
            .transpose()
    }
}

#[cfg(test)]
#[path = "login_suggester_tests.rs"]
mod tests;
