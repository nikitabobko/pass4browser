use crate::Result;
use crate::secret::Secret;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::io::{self, Read, Write};

pub const VERSION: u64 = 2;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Login,
    Password,
    Otp,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Page {
    pub origin: String,
    pub fields: Vec<FieldKind>,
    pub anchor: Option<FieldKind>,
}

impl Page {
    /// Like `URL.hostname` in JavaScript: IPv6 addresses keep their brackets
    pub fn hostname(&self) -> &str {
        let authority = self.origin.split_once("://").map_or("", |(_, rest)| rest);
        match authority.find(']') {
            Some(end) if authority.starts_with('[') => &authority[..=end],
            _ => authority.split(':').next().unwrap_or_default(),
        }
    }
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(tag = "_msg", rename_all = "snake_case")]
pub enum Incoming {
    Start {
        v: u64,
        page: Page,
    },
    Page {
        page: Page,
        focus: bool,
    },
    FillResult {
        id: u64,
        ok: bool,
        #[serde(default)]
        filled: Vec<FieldKind>,
        #[serde(default)]
        error_msg: String,
        /// The frame's origin when it isn't the `origin` of the fill
        #[serde(default)]
        page_origin: Option<String>,
    },
}

#[derive(Serialize)]
#[serde(tag = "_msg", rename_all = "snake_case")]
pub enum Outgoing {
    Ready {
        v: u64,
    },
    Waiting {
        seconds: u64,
    },
    Reopened,
    Fill {
        id: u64,
        origin: String,
        #[serde(serialize_with = "expose_secret")]
        login: Option<Secret<String>>,
        #[serde(serialize_with = "expose_secret")]
        password: Option<Secret<String>>,
        #[serde(serialize_with = "expose_secret")]
        otp: Option<Secret<String>>,
    },
    Error {
        error_msg: String,
    },
}

fn expose_secret<S: Serializer>(
    secret: &Option<Secret<String>>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    secret
        .as_ref()
        .map(Secret::expose_secret)
        .serialize(serializer)
}

/// `None` at the end of the input
pub fn read<T: DeserializeOwned>(input: &mut impl Read) -> Result<Option<T>> {
    let mut len = [0; 4];
    match input.read_exact(&mut len) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        result => result?,
    }
    let mut body = vec![0; u32::from_ne_bytes(len) as usize];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

pub fn read_start(input: &mut impl Read) -> Result<Page> {
    let message: Value = read(input)?.ok_or("the extension disconnected before `start`")?;
    if message["v"] != VERSION {
        return Err(format!(
            "unsupported protocol version {}, the host speaks {VERSION}",
            message["v"]
        )
        .into());
    }
    match serde_json::from_value(message)? {
        Incoming::Start { page, .. } => Ok(page),
        message => Err(format!("expected `start`, got {message:?}").into()),
    }
}

pub fn write(output: &mut impl Write, message: &Outgoing) -> io::Result<()> {
    let body = serde_json::to_string(message)?;
    output.write_all(&(body.len() as u32).to_ne_bytes())?;
    output.write_all(body.as_bytes())?;
    output.flush()
}

#[cfg(test)]
mod tests {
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
            fields: vec![FieldKind::Login, FieldKind::Password],
            anchor: None,
        }
    }

    fn page_json() -> Value {
        json!({ "origin": "https://accounts.example.org", "fields": ["login", "password"], "anchor": null })
    }

    #[test]
    fn hostname() {
        let hostname = |origin: &str| {
            Page {
                origin: origin.into(),
                fields: vec![],
                anchor: None,
            }
            .hostname()
            .to_string()
        };
        assert_eq!(
            hostname("https://accounts.example.org"),
            "accounts.example.org"
        );
        assert_eq!(hostname("http://localhost:8080"), "localhost");
        assert_eq!(hostname("http://[::1]:8080"), "[::1]");
        assert_eq!(hostname("null"), "");
    }

    #[test]
    fn start() {
        let input = frame(&json!({ "_msg": "start", "v": 2, "page": page_json() }));
        assert_eq!(read_start(&mut input.as_slice()).unwrap(), page());
    }

    #[test]
    fn start_errors() {
        let input = frame(&json!({ "_msg": "start", "v": 3, "something": "else" }));
        assert_eq!(
            read_start(&mut input.as_slice()).unwrap_err().to_string(),
            "unsupported protocol version 3, the host speaks 2"
        );
        let input = frame(&json!({ "_msg": "page", "v": 2, "page": page_json(), "focus": true }));
        assert!(read_start(&mut input.as_slice()).is_err());
        assert!(read_start(&mut [].as_slice()).is_err());
    }

    #[test]
    fn incoming() {
        let mut input = frame(&json!({ "_msg": "page", "page": page_json(), "focus": true }));
        input.extend(frame(
            &json!({ "_msg": "fill_result", "id": 1, "ok": true, "filled": ["otp"] }),
        ));
        input.extend(frame(
            &json!({ "_msg": "fill_result", "id": 2, "ok": false, "error_msg": "gone" }),
        ));
        input.extend(frame(&json!({
            "_msg": "fill_result", "id": 3, "ok": false, "error_msg": "moved", "page_origin": "https://login.live.com"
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
                id: 1,
                ok: true,
                filled: vec![FieldKind::Otp],
                error_msg: String::new(),
                page_origin: None
            })
        );
        assert_eq!(
            read::<Incoming>(&mut input).unwrap(),
            Some(Incoming::FillResult {
                id: 2,
                ok: false,
                filled: vec![],
                error_msg: "gone".into(),
                page_origin: None
            })
        );
        assert_eq!(
            read::<Incoming>(&mut input).unwrap(),
            Some(Incoming::FillResult {
                id: 3,
                ok: false,
                filled: vec![],
                error_msg: "moved".into(),
                page_origin: Some("https://login.live.com".into())
            })
        );
        assert_eq!(read::<Incoming>(&mut input).unwrap(), None);
        assert!(read::<Incoming>(&mut frame(&json!({ "_msg": "unknown" })).as_slice()).is_err());
    }

    #[test]
    fn outgoing() {
        let mut output = Vec::new();
        let fill = Outgoing::Fill {
            id: 1,
            origin: "https://example.org".into(),
            login: Some(Secret::new("john".into())),
            password: Some(Secret::new("hunter2".into())),
            otp: None,
        };
        write(&mut output, &fill).unwrap();
        write(&mut output, &Outgoing::Waiting { seconds: 30 }).unwrap();
        write(&mut output, &Outgoing::Reopened).unwrap();
        let mut output = output.as_slice();
        assert_eq!(
            read::<Value>(&mut output).unwrap(),
            Some(
                json!({ "_msg": "fill", "id": 1, "origin": "https://example.org", "login": "john", "password": "hunter2", "otp": null })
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
}
