use crate::secret::Secret;

fn totp(uri: &str, now: u64) -> Result<(String, u64), String> {
    super::totp(&Secret::new(uri.into()), now)
        .map(|(code, expires_at)| (code.expose_secret().into(), expires_at))
}

// Test vectors from RFC 6238, Appendix B
const SHA1_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const SHA256_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA====";
const SHA512_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA%3D";

fn code(params: &str, now: u64) -> Result<String, String> {
    totp(
        &format!("otpauth://totp/Example:john@doe.org?{params}"),
        now,
    )
    .map(|(code, _)| code)
}

#[test]
fn rfc6238() {
    assert_eq!(
        code(&format!("secret={SHA1_SECRET}&digits=8"), 59).unwrap(),
        "94287082"
    );
    assert_eq!(
        code(&format!("secret={SHA1_SECRET}&digits=8"), 1111111109).unwrap(),
        "07081804"
    );
    assert_eq!(
        code(
            &format!("digits=8&algorithm=SHA256&secret={SHA256_SECRET}"),
            59
        )
        .unwrap(),
        "46119246"
    );
    assert_eq!(
        code(
            &format!("secret={SHA512_SECRET}&algorithm=sha512&digits=8"),
            59
        )
        .unwrap(),
        "90693936"
    );
}

#[test]
fn defaults() {
    assert_eq!(
        totp(&format!("otpauth://totp/x?secret={SHA1_SECRET}"), 59),
        Ok(("287082".into(), 60))
    );
    assert_eq!(
        totp(
            &format!("otpauth://totp/x?secret={SHA1_SECRET}&period=60"),
            59
        ),
        Ok(("755224".into(), 60))
    );
}

#[test]
fn unsupported() {
    assert_eq!(
        totp(
            &format!("otpauth://hotp/x?secret={SHA1_SECRET}&counter=1"),
            59
        )
        .unwrap_err(),
        "unsupported OTP type 'hotp', only totp is supported"
    );
    assert!(code("secret=not-base32!", 59).is_err());
    assert!(code(&format!("secret={SHA1_SECRET}&period=0"), 59).is_err());
    assert!(code(&format!("secret={SHA1_SECRET}&digits=10"), 59).is_err());
    assert!(code("issuer=Example", 59).is_err());
    assert!(totp("login: john", 59).is_err());
}
