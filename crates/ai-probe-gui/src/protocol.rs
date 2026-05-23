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

#[derive(Clone, Debug, PartialEq)]
pub struct ClientHpStatus {
    pub layout: String,
    pub players: Vec<ClientHpPlayerStatus>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientHpPlayerStatus {
    pub target: String,
    pub status: String,
    pub hp_percent: Option<f32>,
    pub confidence: Option<f32>,
    pub reason: Option<String>,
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

#[derive(Debug, Deserialize)]
struct RawClientHpStatus {
    #[serde(rename = "type")]
    kind: String,
    layout: String,
    players: Vec<RawClientHpPlayerStatus>,
}

#[derive(Debug, Deserialize)]
struct RawClientHpPlayerStatus {
    target: String,
    status: String,
    hp_percent: Option<f32>,
    confidence: Option<f32>,
    reason: Option<String>,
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

pub fn parse_client_hp_status_line(line: &str) -> Option<ClientHpStatus> {
    let raw: RawClientHpStatus = serde_json::from_str(line).ok()?;
    if raw.kind != "hp_status" {
        return None;
    }

    Some(ClientHpStatus {
        layout: raw.layout,
        players: raw
            .players
            .into_iter()
            .map(|player| ClientHpPlayerStatus {
                target: player.target,
                status: player.status,
                hp_percent: player.hp_percent,
                confidence: player.confidence,
                reason: player.reason,
            })
            .collect(),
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

    #[test]
    fn parses_known_hp_status_lines() {
        let status = parse_client_hp_status_line(
            r#"{"type":"hp_status","layout":"evil-islands-1024x768","players":[{"target":"player","status":"known","hp_percent":87.5,"confidence":0.9},{"target":"player_2","status":"known","hp_percent":50.0,"confidence":0.8}]}"#,
        )
        .expect("parse HP status");

        assert_eq!(status.layout, "evil-islands-1024x768");
        assert_eq!(status.players.len(), 2);
        assert_eq!(status.players[0].target, "player");
        assert_eq!(status.players[0].status, "known");
        assert_eq!(status.players[0].hp_percent, Some(87.5));
        assert_eq!(status.players[0].confidence, Some(0.9));
    }

    #[test]
    fn parses_unknown_hp_status_lines() {
        let status = parse_client_hp_status_line(
            r#"{"type":"hp_status","layout":"evil-islands-1024x768","players":[{"target":"player","status":"unsupported_resolution","reason":"expected_1024x768"}]}"#,
        )
        .expect("parse unknown HP status");

        assert_eq!(status.players[0].status, "unsupported_resolution");
        assert_eq!(status.players[0].hp_percent, None);
        assert_eq!(
            status.players[0].reason.as_deref(),
            Some("expected_1024x768")
        );
    }
}
