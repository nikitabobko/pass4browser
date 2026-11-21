use super::*;
use serde_json::json;

fn frame(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut bytes = (body.len() as u32).to_ne_bytes().to_vec();
    bytes.extend(body.as_bytes());
    bytes
}

fn page() -> Page {
    Page {
        origin: "https://accounts.example.org".into(),
        hostname: "accounts.example.org".into(),
        fields: vec![FieldKind::Login, FieldKind::Password],
        anchor: None,
    }
}

fn page_json() -> Value {
    json!({
        "origin": "https://accounts.example.org",
        "hostname": "accounts.example.org",
        "fields": ["login", "password"],
        "anchor": null,
    })
}

#[test]
fn start() {
    let input = frame(&json!({ "_msg": "start", "v": 3, "page": page_json() }));
    assert_eq!(read_start(&mut input.as_slice()).unwrap(), page());
}

#[test]
fn start_errors() {
    let input = frame(&json!({ "_msg": "start", "v": 4, "something": "else" }));
    assert_eq!(
        read_start(&mut input.as_slice()).unwrap_err().to_string(),
        "unsupported protocol version 4, the host speaks 3"
    );
    let input = frame(&json!({ "_msg": "page", "v": 3, "page": page_json(), "focus": true }));
    assert!(read_start(&mut input.as_slice()).is_err());
    assert!(read_start(&mut [].as_slice()).is_err());
}

#[test]
fn incoming() {
    let mut input = frame(&json!({ "_msg": "page", "page": page_json(), "focus": true }));
    input.extend(frame(
        &json!({ "_msg": "fill_result", "outcome": "filled" }),
    ));
    input.extend(frame(
        &json!({ "_msg": "fill_result", "outcome": "failed", "error_msg": "gone" }),
    ));
    input.extend(frame(&json!({
        "_msg": "fill_result", "outcome": "failed", "error_msg": "moved", "page_origin": "https://login.live.com"
    })));
    let mut input = input.as_slice();
    assert_eq!(
        read::<Incoming>(&mut input).unwrap(),
        Some(Incoming::Page {
            page: page(),
            focus: true
        })
    );
    assert_eq!(
        read::<Incoming>(&mut input).unwrap(),
        Some(Incoming::FillResult {
            outcome: FillOutcome::Filled
        })
    );
    assert_eq!(
        read::<Incoming>(&mut input).unwrap(),
        Some(Incoming::FillResult {
            outcome: FillOutcome::Failed {
                error_msg: "gone".into(),
                page_origin: None
            }
        })
    );
    assert_eq!(
        read::<Incoming>(&mut input).unwrap(),
        Some(Incoming::FillResult {
            outcome: FillOutcome::Failed {
                error_msg: "moved".into(),
                page_origin: Some("https://login.live.com".into())
            }
        })
    );
    assert_eq!(read::<Incoming>(&mut input).unwrap(), None);
    assert!(read::<Incoming>(&mut frame(&json!({ "_msg": "unknown" })).as_slice()).is_err());
}

#[test]
fn outgoing() {
    let mut output = Vec::new();
    let fill = Outgoing::Fill {
        origin: "https://example.org".into(),
        field: FieldKind::Password,
        value: Secret::new("hunter2".into()),
    };
    write(&mut output, &fill).unwrap();
    write(&mut output, &Outgoing::Waiting { seconds: 30 }).unwrap();
    write(&mut output, &Outgoing::Reopened).unwrap();
    let mut output = output.as_slice();
    assert_eq!(
        read::<Value>(&mut output).unwrap(),
        Some(
            json!({ "_msg": "fill", "origin": "https://example.org", "field": "password", "value": "hunter2" })
        )
    );
    assert_eq!(
        read::<Value>(&mut output).unwrap(),
        Some(json!({ "_msg": "waiting", "seconds": 30 }))
    );
    assert_eq!(
        read::<Value>(&mut output).unwrap(),
        Some(json!({ "_msg": "reopened" }))
    );
    assert!(output.is_empty());
}
