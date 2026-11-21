use super::*;

const LINES: &[&str] = &[
    "hunter2",
    "url: https://example.org",
    "User:  john@doe.org ",
    "email: other@doe.org",
];

impl LoginSuggester {
    fn suggest_exposed(&self, entry: &str, lines: &Secret<Vec<&str>>) -> Option<String> {
        self.suggest(entry, lines)
            .map(|login| login.expose_secret().clone())
    }
}

fn lines() -> Secret<Vec<&'static str>> {
    Secret::new(LINES.to_vec())
}

fn fallback() -> String {
    "fallback".to_string()
}

#[test]
fn file_name() {
    assert_eq!(
        LoginSuggester::FileName.suggest_exposed("work/example.org/john", &Secret::default()),
        Some("john".into())
    );
    assert_eq!(
        LoginSuggester::FileName.suggest_exposed("john", &Secret::default()),
        Some("john".into())
    );
}

#[test]
fn parent_dir_name() {
    let suggester = LoginSuggester::ParentDirName {
        fallback_login: fallback(),
    };
    assert_eq!(
        suggester.suggest_exposed("example.org/john/password", &Secret::default()),
        Some("john".into())
    );
    assert_eq!(
        suggester.suggest_exposed("password", &Secret::default()),
        Some(fallback())
    );
    let suggester = LoginSuggester::ParentDirName {
        fallback_login: String::new(),
    };
    assert_eq!(
        suggester.suggest_exposed("password", &Secret::default()),
        None
    );
}

#[test]
fn field_by_key() {
    let suggester = |keys: &[&str]| LoginSuggester::FieldByKey {
        keys: keys.iter().map(|key| key.to_string()).collect(),
        fallback_login: fallback(),
    };
    assert_eq!(
        suggester(&["login", "user"]).suggest_exposed("e", &lines()),
        Some("john@doe.org".into())
    );
    assert_eq!(
        suggester(&["email", "user"]).suggest_exposed("e", &lines()),
        Some("other@doe.org".into())
    );
    assert_eq!(
        suggester(&["login"]).suggest_exposed("e", &lines()),
        Some(fallback())
    );
    assert_eq!(
        suggester(&["hunter2"]).suggest_exposed("e", &Secret::new(vec!["hunter2: x"])),
        Some(fallback())
    );
}

#[test]
fn second_line() {
    let suggester = |format| LoginSuggester::SecondLine {
        format,
        fallback_login: fallback(),
    };
    assert_eq!(
        suggester(LineFormat::Verbatim).suggest_exposed("e", &lines()),
        Some("url: https://example.org".into())
    );
    assert_eq!(
        suggester(LineFormat::KeyValue).suggest_exposed("e", &lines()),
        Some("https://example.org".into())
    );
    assert_eq!(
        suggester(LineFormat::KeyValue).suggest_exposed("e", &Secret::new(vec!["hunter2", "john"])),
        Some("john".into())
    );
    assert_eq!(
        suggester(LineFormat::Verbatim).suggest_exposed("e", &Secret::new(vec!["hunter2"])),
        Some(fallback())
    );
    assert_eq!(
        suggester(LineFormat::Verbatim).suggest_exposed(
            "e",
            &Secret::new(vec!["hunter2", "otpauth://totp/x?secret=A"])
        ),
        Some(fallback())
    );
}

#[test]
fn json_format() {
    let json = r#"{"_type":"second_line","format":"key_value","fallback_login":""}"#;
    let suggester: LoginSuggester = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_string(&suggester).unwrap(), json);
    assert!(serde_json::from_str::<LoginSuggester>(r#"{"_type":"parent_dir_name"}"#).is_ok());
}
