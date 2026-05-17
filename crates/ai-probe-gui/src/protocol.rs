use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct SendStringCommand<'a> {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub text: &'a str,
}

impl<'a> SendStringCommand<'a> {
    pub fn send_string(text: &'a str) -> Self {
        Self {
            kind: "send_string",
            text,
        }
    }
}
