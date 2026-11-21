use super::*;

#[test]
fn generated_passwords() {
    let password = generate_password().unwrap();
    let password = password.expose_secret();
    assert_eq!(password.len(), LENGTH);
    assert!(password.bytes().all(|byte| (FIRST..=LAST).contains(&byte)));
    assert_ne!(password, generate_password().unwrap().expose_secret());
}
