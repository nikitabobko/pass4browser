use crate::Result;
use crate::secret::Secret;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::io::{self, Read, Write};

pub const VERSION: u64 = 3;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Login,
    Password,
    Otp,
}

impl FieldKind {
    pub fn name(self) -> &'static str {
        match self {
            FieldKind::Login => "login",
            FieldKind::Password => "password",
            FieldKind::Otp => "OTP",
        }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Page {
    /// `location.origin`, like `https://accounts.example.org:8443`. Fills go only to this origin,
    /// so the password never leaks to another site, scheme or port
    pub origin: String,
    /// `location.hostname`, like `accounts.example.org`. Store entries are ranked by it, and new
    /// entries are named after it. It could be parsed out of `origin`, but the browser has already
    /// parsed it
    pub hostname: String,
    pub fields: Vec<FieldKind>,
    pub anchor: Option<FieldKind>,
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
        #[serde(flatten)]
        outcome: FillOutcome,
    },
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FillOutcome {
    Filled,
    Failed {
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
        origin: String,
        field: FieldKind,
        #[serde(serialize_with = "expose_secret")]
        value: Secret,
    },
}

fn expose_secret<S: Serializer>(
    secret: &Secret,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    secret.expose_secret().serialize(serializer)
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
#[path = "protocol_tests.rs"]
mod tests;
