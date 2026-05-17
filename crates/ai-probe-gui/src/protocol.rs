use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KeyName {
    Ctrl,
    Alt,
    P,
    O,
    J,
}

impl KeyName {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ctrl => "CTRL",
            Self::Alt => "ALT",
            Self::P => "P",
            Self::O => "O",
            Self::J => "J",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientKeySnapshot {
    pub trigger: KeyName,
    pub trigger_vk: Option<u32>,
    pub keys: Vec<KeyName>,
    pub repeat: bool,
}

#[derive(Debug, Deserialize)]
struct RawClientKeySnapshot {
    #[serde(rename = "type")]
    kind: String,
    trigger: KeyName,
    trigger_vk: Option<u32>,
    keys: Vec<KeyName>,
    #[serde(default)]
    repeat: bool,
}

pub fn parse_client_key_snapshot_line(line: &str) -> Option<ClientKeySnapshot> {
    let raw: RawClientKeySnapshot = serde_json::from_str(line).ok()?;
    if raw.kind != "key_snapshot" {
        return None;
    }

    Some(ClientKeySnapshot {
        trigger: raw.trigger,
        trigger_vk: raw.trigger_vk,
        keys: raw.keys,
        repeat: raw.repeat,
    })
}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_client_key_snapshot_lines() {
        let snapshot = parse_client_key_snapshot_line(
            r#"{"type":"key_snapshot","trigger":"O","trigger_vk":79,"keys":["CTRL","ALT","O"],"repeat":false}"#,
        )
        .expect("parse key snapshot");

        assert_eq!(snapshot.trigger, KeyName::O);
        assert_eq!(snapshot.trigger_vk, Some(79));
        assert_eq!(snapshot.keys, vec![KeyName::Ctrl, KeyName::Alt, KeyName::O]);
        assert!(!snapshot.repeat);
    }

    #[test]
    fn ignores_non_key_snapshot_lines() {
        assert!(parse_client_key_snapshot_line(r#"{"type":"hello"}"#).is_none());
    }
}
