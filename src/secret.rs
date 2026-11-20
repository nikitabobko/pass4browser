/// Anything decrypted from the store, or derived from it, along with generated passwords and OTP
/// codes. `expose_secret` and `expose_secret_mut` are the only ways out, so grepping for them lists
/// every place secret data leaves the type. To keep it that way, there is deliberately no `Debug`,
/// `Display`, `Serialize`, `PartialEq` or `Deref`. Transform secrets with `map` and `and_then`
/// instead of exposing them.
#[derive(Clone, Default)]
pub struct Secret<T = String>(T);

impl<T> Secret<T> {
    pub fn new(value: T) -> Secret<T> {
        Secret(value)
    }

    pub fn as_ref(&self) -> Secret<&T> {
        Secret(&self.0)
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Secret<U> {
        Secret(f(self.0))
    }

    pub fn and_then<U>(self, f: impl FnOnce(T) -> Secret<U>) -> Secret<U> {
        f(self.0)
    }

    pub fn expose_secret(&self) -> &T {
        &self.0
    }

    pub fn expose_secret_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T> Secret<Option<T>> {
    pub fn transpose(self) -> Option<Secret<T>> {
        self.0.map(Secret)
    }
}

impl Secret {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
