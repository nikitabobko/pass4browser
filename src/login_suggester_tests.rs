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
    let suggester = LoginSuggester::ParentDirName;
    assert_eq!(
        suggester.suggest_exposed("example.org/john/password", &Secret::default()),
        Some("john".into())
    );
    assert_eq!(
        suggester.suggest_exposed("password", &Secret::default()),
        None
    );
}

#[test]
fn field_by_key() {
    let suggester = |keys: &[&str]| {
        LoginSuggester::FieldByKey(FieldByKey {
            keys: keys.iter().map(|key| key.to_string()).collect(),
        })
    };
    assert_eq!(
        suggester(&["login", "user"]).suggest_exposed("e", &lines()),
        Some("john@doe.org".into())
    );
    assert_eq!(
        suggester(&["email", "user"]).suggest_exposed("e", &lines()),
        Some("other@doe.org".into())
    );
    assert_eq!(suggester(&["login"]).suggest_exposed("e", &lines()), None);
    assert_eq!(
        suggester(&["hunter2"]).suggest_exposed("e", &Secret::new(vec!["hunter2: x"])),
        None
    );
    assert_eq!(
        suggester(&["user"]).suggest_exposed("e", &Secret::new(vec!["hunter2", "user:  "])),
        None
    );
}

#[test]
fn second_line() {
    let suggester = |format| LoginSuggester::SecondLine(SecondLine { format });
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
        None
    );
    assert_eq!(
        suggester(LineFormat::Verbatim).suggest_exposed(
            "e",
            &Secret::new(vec!["hunter2", "otpauth://totp/x?secret=A"])
        ),
        None
    );
}

#[test]
fn json_format() {
    let json = r#"{"default":"second_line","field_by_key":{"keys":["login"]},"second_line":{"format":"verbatim"}}"#;
    let suggesters: LoginSuggesters = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_string(&suggesters).unwrap(), json);

    let suggesters: LoginSuggesters =
        serde_json::from_str(r#"{"field_by_key":{},"second_line":{}}"#).unwrap();
    assert!(suggesters.default == SuggesterKind::FieldByKey);
    assert_eq!(suggesters.field_by_key.keys, FieldByKey::default().keys);
    assert!(suggesters.second_line.format == LineFormat::KeyValue);
    assert!(serde_json::from_str::<LoginSuggesters>("{}").is_ok());
}

#[test]
fn set() {
    let mut suggesters = LoginSuggesters::default();
    suggesters.set(LoginSuggester::FieldByKey(FieldByKey {
        keys: vec!["mail".into()],
    }));
    suggesters.set(LoginSuggester::SecondLine(SecondLine {
        format: LineFormat::Verbatim,
    }));
    assert_eq!(suggesters.field_by_key.keys, ["mail"]);
    assert!(suggesters.second_line.format == LineFormat::Verbatim);
    let kinds = suggesters.all().map(|suggester| suggester.kind());
    assert!(
        kinds
            == [
                SuggesterKind::FileName,
                SuggesterKind::ParentDirName,
                SuggesterKind::FieldByKey,
                SuggesterKind::SecondLine,
            ]
    );
}
