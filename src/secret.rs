#[derive(Clone, Default)]
pub struct Secret<T>(T);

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

impl Secret<String> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
