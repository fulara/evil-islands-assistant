use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KeyName {
    Ctrl,
    Alt,
    Shift,
    B,
    C,
    N,
    F,
    One,
    Two,
    Three,
    Four,
    P,
    O,
    J,
}

impl KeyName {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ctrl => "CTRL",
            Self::Shift => "SHIFT",
            Self::Alt => "ALT",
            Self::B => "B",
            Self::C => "C",
            Self::N => "N",
            Self::F => "F",
            Self::One => "1",
            Self::Two => "2",
            Self::Three => "3",
            Self::Four => "4",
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

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClientKeyPhase {
    Down,
    Up,
}

impl ClientKeyPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientAssistantKeyEvent {
    pub phase: ClientKeyPhase,
    pub key: String,
    pub virtual_key: u32,
    pub scan_code: Option<u32>,
    pub extended: bool,
    pub modifiers: Vec<KeyName>,
    pub repeat: bool,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClientMouseEventKind {
    Move,
    Down,
    Up,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientAssistantMouseEvent {
    pub kind: ClientMouseEventKind,
    pub button: Option<MouseButton>,
    pub x: i32,
    pub y: i32,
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
    pub mp_status: Option<String>,
    pub mp_percent: Option<f32>,
    pub mp_confidence: Option<f32>,
    pub mp_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientPlayerMarkerStatus {
    pub layout: String,
    pub status: String,
    pub normalized_radius: Option<f32>,
    pub offset_x: Option<f32>,
    pub offset_y: Option<f32>,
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
struct RawClientAssistantKeyEvent {
    #[serde(rename = "type")]
    kind: String,
    phase: ClientKeyPhase,
    key: String,
    virtual_key: u32,
    scan_code: Option<u32>,
    #[serde(default)]
    extended: bool,
    #[serde(default)]
    modifiers: Vec<KeyName>,
    #[serde(default)]
    repeat: bool,
}

#[derive(Debug, Deserialize)]
struct RawClientAssistantMouseEvent {
    #[serde(rename = "type")]
    kind: String,
    event: ClientMouseEventKind,
    button: Option<MouseButton>,
    x: i32,
    y: i32,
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
    mp_status: Option<String>,
    mp_percent: Option<f32>,
    mp_confidence: Option<f32>,
    mp_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawClientPlayerMarkerStatus {
    #[serde(rename = "type")]
    kind: String,
    layout: String,
    status: String,
    normalized_radius: Option<f32>,
    offset_x: Option<f32>,
    offset_y: Option<f32>,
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

pub fn parse_client_assistant_key_event_line(line: &str) -> Option<ClientAssistantKeyEvent> {
    let raw: RawClientAssistantKeyEvent = serde_json::from_str(line).ok()?;
    if raw.kind != "assistant_key_event" {
        return None;
    }

    Some(ClientAssistantKeyEvent {
        phase: raw.phase,
        key: raw.key,
        virtual_key: raw.virtual_key,
        scan_code: raw.scan_code,
        extended: raw.extended,
        modifiers: raw.modifiers,
        repeat: raw.repeat,
    })
}

pub fn parse_client_assistant_mouse_event_line(line: &str) -> Option<ClientAssistantMouseEvent> {
    let raw: RawClientAssistantMouseEvent = serde_json::from_str(line).ok()?;
    if raw.kind != "assistant_mouse_event" {
        return None;
    }

    Some(ClientAssistantMouseEvent {
        kind: raw.event,
        button: raw.button,
        x: raw.x,
        y: raw.y,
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
                mp_status: player.mp_status,
                mp_percent: player.mp_percent,
                mp_confidence: player.mp_confidence,
                mp_reason: player.mp_reason,
            })
            .collect(),
    })
}

pub fn parse_client_player_marker_line(line: &str) -> Option<ClientPlayerMarkerStatus> {
    let raw: RawClientPlayerMarkerStatus = serde_json::from_str(line).ok()?;
    if raw.kind != "player_marker" {
        return None;
    }

    Some(ClientPlayerMarkerStatus {
        layout: raw.layout,
        status: raw.status,
        normalized_radius: raw.normalized_radius,
        offset_x: raw.offset_x,
        offset_y: raw.offset_y,
        reason: raw.reason,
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

#[derive(Debug, Serialize)]
pub struct ForwardAssistantKeyCommand<'a> {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub phase: ClientKeyPhase,
    pub key: &'a str,
    pub virtual_key: u32,
    pub scan_code: Option<u32>,
    pub extended: bool,
    pub modifiers: &'a [KeyName],
    pub repeat: bool,
}
#[derive(Debug, Serialize)]
pub struct ForwardAssistantMouseCommand {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub event: ClientMouseEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<MouseButton>,
    pub x: i32,
    pub y: i32,
}

impl ForwardAssistantMouseCommand {
    pub fn assistant_mouse_event(event: &ClientAssistantMouseEvent) -> Self {
        Self {
            kind: "assistant_mouse_event",
            event: event.kind,
            button: event.button,
            x: event.x,
            y: event.y,
        }
    }
}

impl<'a> ForwardAssistantKeyCommand<'a> {
    pub fn assistant_key_event(event: &'a ClientAssistantKeyEvent) -> Self {
        Self {
            kind: "assistant_key_event",
            phase: event.phase,
            key: &event.key,
            virtual_key: event.virtual_key,
            scan_code: event.scan_code,
            extended: event.extended,
            modifiers: &event.modifiers,
            repeat: event.repeat,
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
    fn parses_client_assistant_key_event_lines() {
        let event = parse_client_assistant_key_event_line(
            r#"{"type":"assistant_key_event","phase":"down","key":"1","virtual_key":49,"scan_code":2,"extended":true,"modifiers":["N"],"repeat":false}"#,
        )
        .expect("parse assistant key event");

        assert_eq!(event.phase, ClientKeyPhase::Down);
        assert_eq!(event.key, "1");
        assert_eq!(event.virtual_key, 49);
        assert_eq!(event.scan_code, Some(2));
        assert!(event.extended);
        assert_eq!(event.modifiers, vec![KeyName::N]);
        assert!(!event.repeat);
    }
    #[test]
    fn parses_client_assistant_mouse_event_lines() {
        let event = parse_client_assistant_mouse_event_line(
            r#"{"type":"assistant_mouse_event","event":"down","button":"left","x":640,"y":360}"#,
        )
        .expect("parse assistant mouse event");

        assert_eq!(event.kind, ClientMouseEventKind::Down);
        assert_eq!(event.button, Some(MouseButton::Left));
        assert_eq!(event.x, 640);
        assert_eq!(event.y, 360);
    }

    #[test]
    fn parses_known_hp_status_lines() {
        let status = parse_client_hp_status_line(
            r#"{"type":"hp_status","layout":"evil-islands-1024x768","players":[{"target":"player","status":"known","hp_percent":87.5,"confidence":0.9,"mp_status":"known","mp_percent":62.5,"mp_confidence":0.8},{"target":"player_2","status":"known","hp_percent":50.0,"confidence":0.8,"mp_status":"unknown","mp_confidence":0.2,"mp_reason":"no_blue_mp_fill"}]}"#,
        )
        .expect("parse HP status");

        assert_eq!(status.layout, "evil-islands-1024x768");
        assert_eq!(status.players.len(), 2);
        assert_eq!(status.players[0].target, "player");
        assert_eq!(status.players[0].status, "known");
        assert_eq!(status.players[0].hp_percent, Some(87.5));
        assert_eq!(status.players[0].confidence, Some(0.9));
        assert_eq!(status.players[0].mp_status.as_deref(), Some("known"));
        assert_eq!(status.players[0].mp_percent, Some(62.5));
        assert_eq!(status.players[0].mp_confidence, Some(0.8));
        assert_eq!(status.players[1].mp_status.as_deref(), Some("unknown"));
        assert_eq!(status.players[1].mp_percent, None);
        assert_eq!(status.players[1].mp_confidence, Some(0.2));
        assert_eq!(
            status.players[1].mp_reason.as_deref(),
            Some("no_blue_mp_fill")
        );
    }

    #[test]
    fn parses_unknown_hp_status_lines() {
        let status = parse_client_hp_status_line(
            r#"{"type":"hp_status","layout":"evil-islands-1024x768","players":[{"target":"player","status":"unsupported_resolution","reason":"expected_1024x768","mp_status":"unsupported_resolution","mp_reason":"expected_1024x768"}]}"#,
        )
        .expect("parse unknown HP status");

        assert_eq!(status.players[0].status, "unsupported_resolution");
        assert_eq!(status.players[0].hp_percent, None);
        assert_eq!(
            status.players[0].reason.as_deref(),
            Some("expected_1024x768")
        );
        assert_eq!(
            status.players[0].mp_status.as_deref(),
            Some("unsupported_resolution")
        );
        assert_eq!(status.players[0].mp_percent, None);
        assert_eq!(
            status.players[0].mp_reason.as_deref(),
            Some("expected_1024x768")
        );
    }

    #[test]
    fn parses_known_player_marker_lines() {
        let marker = parse_client_player_marker_line(
            r#"{"type":"player_marker","layout":"evil-islands-1024x768","status":"known","normalized_radius":0.25,"offset_x":0.1,"offset_y":-0.2}"#,
        )
        .expect("parse player marker");

        assert_eq!(marker.layout, "evil-islands-1024x768");
        assert_eq!(marker.status, "known");
        assert_eq!(marker.normalized_radius, Some(0.25));
        assert_eq!(marker.offset_x, Some(0.1));
        assert_eq!(marker.offset_y, Some(-0.2));
    }

    #[test]
    fn parses_unknown_player_marker_lines() {
        let marker = parse_client_player_marker_line(
            r#"{"type":"player_marker","layout":"evil-islands-1024x768","status":"unknown","reason":"marker_not_found"}"#,
        )
        .expect("parse unknown player marker");

        assert_eq!(marker.status, "unknown");
        assert_eq!(marker.reason.as_deref(), Some("marker_not_found"));
        assert_eq!(marker.normalized_radius, None);
    }
}
