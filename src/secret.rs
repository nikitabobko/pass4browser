#[derive(Clone, Default)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Secret {
        Secret(value)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    pub fn expose_secret_mut(&mut self) -> &mut String {
        &mut self.0
    }
}
