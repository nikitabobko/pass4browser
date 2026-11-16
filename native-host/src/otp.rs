use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};

/// Returns the current code and the Unix time at which it expires
/// todo: try to find a library that can do that for me
pub fn totp(uri: &str, now: u64) -> Option<(String, u64)> {
    let (_, query) = uri
        .trim()
        .strip_prefix("otpauth://totp/")?
        .split_once('?')?;
    let param = |name| {
        query
            .split('&')
            .filter_map(|param| param.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    };

    let secret = base32_decode(param("secret")?)?;
    let digits: u32 = param("digits")
        .unwrap_or("6")
        .parse()
        .ok()
        .filter(|digits| (1..=9).contains(digits))?;
    let period: u64 = param("period")
        .unwrap_or("30")
        .parse()
        .ok()
        .filter(|period| *period > 0)?;
    let counter = (now / period).to_be_bytes();
    let hash = match param("algorithm")
        .unwrap_or("SHA1")
        .to_ascii_uppercase()
        .as_str()
    {
        "SHA1" => hmac::<Hmac<Sha1>>(&secret, &counter),
        "SHA256" => hmac::<Hmac<Sha256>>(&secret, &counter),
        "SHA512" => hmac::<Hmac<Sha512>>(&secret, &counter),
        _ => return None,
    };

    let offset = (hash[hash.len() - 1] & 0xf) as usize;
    let truncated = u32::from_be_bytes(hash[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
    let code = format!(
        "{:0width$}",
        truncated % 10u32.pow(digits),
        width = digits as usize
    );
    Some((code, (now / period + 1) * period))
}

fn hmac<M: Mac + KeyInit>(key: &[u8], message: &[u8]) -> Vec<u8> {
    let mut mac = <M as Mac>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(message);
    mac.finalize().into_bytes().to_vec()
}

fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let mut decoded = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0);
    // The padding is either `=` or its percent-encoded form `%3D`
    for char in input.chars().take_while(|char| !['=', '%'].contains(char)) {
        buffer = (buffer << 5)
            | "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".find(char.to_ascii_uppercase())? as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
        }
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::totp;

    // Test vectors from RFC 6238, Appendix B
    const SHA1_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    const SHA256_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA====";
    const SHA512_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA%3D";

    fn code(params: &str, now: u64) -> Option<String> {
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
            Some(("287082".into(), 60))
        );
        assert_eq!(
            totp(
                &format!("otpauth://totp/x?secret={SHA1_SECRET}&period=60"),
                59
            ),
            Some(("755224".into(), 60))
        );
    }

    #[test]
    fn unsupported() {
        assert_eq!(
            totp(
                &format!("otpauth://hotp/x?secret={SHA1_SECRET}&counter=1"),
                59
            ),
            None
        );
        assert_eq!(code("secret=not-base32!", 59), None);
        assert_eq!(code(&format!("secret={SHA1_SECRET}&period=0"), 59), None);
        assert_eq!(code(&format!("secret={SHA1_SECRET}&digits=10"), 59), None);
        assert_eq!(code("issuer=Example", 59), None);
        assert_eq!(totp("login: john", 59), None);
    }
}
