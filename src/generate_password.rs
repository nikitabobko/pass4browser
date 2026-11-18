use crate::secret::Secret;
use std::fs::File;
use std::io::{self, Read};

const LENGTH: usize = 25;
// `[:punct:][:alnum:]`, the default character set of `pass generate`
const FIRST: u8 = b'!';
const LAST: u8 = b'~';

pub fn generate_password() -> io::Result<Secret<String>> {
    let count = (LAST - FIRST + 1) as u16;
    // Bytes at or above the largest multiple of `count` would make the first characters likelier
    let limit = 256 / count * count;
    let mut random = File::open("/dev/urandom")?;
    let mut password = String::with_capacity(LENGTH);
    let mut byte = [0];
    while password.len() < LENGTH {
        random.read_exact(&mut byte)?;
        if u16::from(byte[0]) < limit {
            password.push(char::from(FIRST + (u16::from(byte[0]) % count) as u8));
        }
    }
    Ok(Secret::new(password))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_passwords() {
        let password = generate_password().unwrap();
        let password = password.expose_secret();
        assert_eq!(password.len(), LENGTH);
        assert!(password.bytes().all(|byte| (FIRST..=LAST).contains(&byte)));
        assert_ne!(password, generate_password().unwrap().expose_secret());
    }
}
