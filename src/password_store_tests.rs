use super::{domain, relevance};

#[test]
fn domain_of_hostnames() {
    let domain = |first: &str, hostname| domain(&[first.into()], hostname);
    assert_eq!(domain("example.org/john", "a.example.org"), "example.org");
    assert_eq!(domain("a.example.org", "a.example.org"), "a.example.org");
    assert_eq!(domain("other.org", "a.example.org"), "a.example.org");
    assert_eq!(domain("john", ""), "");
    assert_eq!(domain("john", "www.example.org"), "example.org");
    assert_eq!(domain("www.example.org", "www.example.org"), "example.org");
    assert_eq!(domain("example.org", "www.example.org"), "example.org");
    assert_eq!(super::domain(&[], "a.example.org"), "a.example.org");
}

#[test]
fn relevance_of_entries() {
    assert_eq!(
        relevance("work/example.org/john", "accounts.example.org"),
        2
    );
    assert_eq!(relevance("accounts.example.org", "accounts.example.org"), 3);
    assert_eq!(relevance("Example.org", "example.org"), 2);
    assert_eq!(relevance("www.example.org", "example.org"), 0);
    assert_eq!(relevance("org/john", "example.org"), 0);
    assert_eq!(relevance("localhost/john", "localhost"), 1);
    assert_eq!(relevance("work/example.org/john", ""), 0);
}
