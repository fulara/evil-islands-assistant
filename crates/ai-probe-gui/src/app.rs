use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::hotkeys::HotkeyEvent;
use crate::network::{NetworkEvent, NetworkState, UiCommand};
use crate::protocol::{
    ClientAssistantKeyEvent, ClientAssistantMouseEvent, ClientHpStatus, ClientKeyPhase,
    ClientMouseEventKind, ClientPlayerMarkerStatus, KeyName, MouseButton,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetPortrait {
    First,
    Second,
}

impl TargetPortrait {
    fn command_suffix(self) -> &'static str {
        match self {
            Self::First => "player",
            Self::Second => "player_2",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::First => "1st portrait",
            Self::Second => "2nd portrait",
        }
    }

    fn from_hp_target(target: &str) -> Option<Self> {
        match target {
            "player" => Some(Self::First),
            "player_2" => Some(Self::Second),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionTemplate {
    HpBelowThreshold,
    Periodic,
}

impl ActionTemplate {
    fn label(self) -> &'static str {
        match self {
            Self::HpBelowThreshold => "Cast spell when HP below threshold",
            Self::Periodic => "Cast spell every interval",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResourceSlotKind {
    Unknown,
    Known,
    UnsupportedResolution,
    CaptureError,
}

#[derive(Clone, Debug)]
struct ResourceSlotState {
    kind: ResourceSlotKind,
    percent: Option<f32>,
    confidence: Option<f32>,
    reason: String,
    received_at: Option<Instant>,
}

impl Default for ResourceSlotState {
    fn default() -> Self {
        Self {
            kind: ResourceSlotKind::Unknown,
            percent: None,
            confidence: None,
            reason: "no telemetry yet".to_owned(),
            received_at: None,
        }
    }
}

impl ResourceSlotState {
    fn from_telemetry(
        status: &str,
        percent: Option<f32>,
        confidence: Option<f32>,
        reason: Option<String>,
        received_at: Instant,
    ) -> Self {
        let kind = match status {
            "known" => ResourceSlotKind::Known,
            "unsupported_resolution" => ResourceSlotKind::UnsupportedResolution,
            "capture_error" => ResourceSlotKind::CaptureError,
            _ => ResourceSlotKind::Unknown,
        };
        Self {
            kind,
            percent: if kind == ResourceSlotKind::Known {
                percent
            } else {
                None
            },
            confidence,
            reason: reason.unwrap_or_else(|| status.to_owned()),
            received_at: Some(received_at),
        }
    }

    fn display_text(&self, now: Instant, resource_name: &str) -> String {
        if self.is_stale(now) {
            return format!("{resource_name} stale");
        }
        match self.kind {
            ResourceSlotKind::Known => format!(
                "{:.0}% {resource_name}, confidence {:.2}",
                self.percent.unwrap_or(0.0),
                self.confidence.unwrap_or(0.0)
            ),
            ResourceSlotKind::Unknown => format!("{resource_name} unknown: {}", self.reason),
            ResourceSlotKind::UnsupportedResolution => {
                format!("{resource_name} unsupported: {}", self.reason)
            }
            ResourceSlotKind::CaptureError => format!("{resource_name} capture error: {}", self.reason),
        }
    }

    fn is_stale(&self, now: Instant) -> bool {
        self.received_at
            .is_none_or(|received_at| now.duration_since(received_at) > HP_STALE_AFTER)
    }

    fn fresh_known_percent(&self, now: Instant, resource_name: &str) -> Result<f32, String> {
        if self.is_stale(now) {
            return Err(format!("{resource_name} telemetry stale"));
        }
        if self.kind != ResourceSlotKind::Known {
            return Err(format!("{resource_name} telemetry not known: {}", self.reason));
        }
        let confidence = self.confidence.unwrap_or(0.0);
        if confidence < HP_MIN_CONFIDENCE {
            return Err(format!("{resource_name} confidence too low: {confidence:.2}"));
        }
        self.percent
            .ok_or_else(|| format!("known {resource_name} missing percent"))
    }
}

#[derive(Clone, Debug, Default)]
struct PartyResourceState {
    first: ResourceSlotState,
    second: ResourceSlotState,
}

impl PartyResourceState {
    fn get(&self, target: TargetPortrait) -> &ResourceSlotState {
        match target {
            TargetPortrait::First => &self.first,
            TargetPortrait::Second => &self.second,
        }
    }

    fn get_mut(&mut self, target: TargetPortrait) -> &mut ResourceSlotState {
        match target {
            TargetPortrait::First => &mut self.first,
            TargetPortrait::Second => &mut self.second,
        }
    }
}

#[derive(Clone, Debug)]
struct PlayerMarkerState {
    status: String,
    normalized_radius: Option<f32>,
    reason: String,
    received_at: Option<Instant>,
}

impl Default for PlayerMarkerState {
    fn default() -> Self {
        Self {
            status: "unknown".to_owned(),
            normalized_radius: None,
            reason: "no telemetry yet".to_owned(),
            received_at: None,
        }
    }
}

impl PlayerMarkerState {
    fn from_telemetry(status: ClientPlayerMarkerStatus, received_at: Instant) -> Self {
        Self {
            reason: status.reason.unwrap_or_else(|| status.status.clone()),
            status: status.status,
            normalized_radius: status.normalized_radius,
            received_at: Some(received_at),
        }
    }

    fn display_text(&self, now: Instant) -> String {
        if self
            .received_at
            .is_none_or(|received_at| now.duration_since(received_at) > HP_STALE_AFTER)
        {
            return "stale".to_owned();
        }
        match self.normalized_radius {
            Some(radius) if self.status == "known" => {
                format!("{radius:.3} of max radius")
            }
            _ => format!("{}: {}", self.status, self.reason),
        }
    }
}

#[derive(Clone, Debug)]
struct AutomationAction {
    id: u64,
    enabled: bool,
    target: TargetPortrait,
    hotkey: u8,
    kind: AutomationActionKind,
    last_cast_at: Option<Instant>,
    status: String,
}

#[derive(Clone, Debug)]
enum AutomationActionKind {
    HpBelowThreshold {
        threshold_percent: f32,
        minimum_first_mp_percent: Option<f32>,
    },
    Periodic {
        interval_seconds: f32,
    },
}

impl AutomationAction {
    fn from_template(id: u64, template: ActionTemplate) -> Self {
        let kind = match template {
            ActionTemplate::HpBelowThreshold => AutomationActionKind::HpBelowThreshold {
                threshold_percent: 70.0,
                minimum_first_mp_percent: None,
            },
            ActionTemplate::Periodic => AutomationActionKind::Periodic {
                interval_seconds: 30.0,
            },
        };
        Self {
            id,
            enabled: true,
            target: TargetPortrait::First,
            hotkey: b'1',
            kind,
            last_cast_at: None,
            status: "waiting".to_owned(),
        }
    }
}

enum AutomationDecision {
    Cast { target: TargetPortrait, hotkey: u8 },
    Wait(String),
}

const HP_STALE_AFTER: Duration = Duration::from_secs(2);
const HP_MIN_CONFIDENCE: f32 = 0.75;
const HP_THRESHOLD_CAST_COOLDOWN: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantAction {
    CastFirstSpell,
    CastSecondSpell,
    Follow,
    ClickCenter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SnapshotAction {
    Assistant(AssistantAction),
    SpellHotkey(u8),
}

impl SnapshotAction {
    fn label(self) -> String {
        match self {
            Self::Assistant(action) => action.label().to_owned(),
            Self::SpellHotkey(hotkey) => format!("Cast spell {}", hotkey as char),
        }
    }
}

impl AssistantAction {
    fn command(self, target: TargetPortrait) -> String {
        match self {
            Self::CastFirstSpell => format!("cast_first_spell_on_{}", target.command_suffix()),
            Self::CastSecondSpell => format!("cast_second_spell_on_{}", target.command_suffix()),
            Self::Follow => format!("follow_{}", target.command_suffix()),
            Self::ClickCenter => "click_center".to_owned(),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::CastFirstSpell => "Cast first spell",
            Self::CastSecondSpell => "Cast second spell",
            Self::Follow => "Follow",
            Self::ClickCenter => "Click center",
        }
    }

    fn hotkey_label(self) -> Option<&'static str> {
        match self {
            Self::CastFirstSpell => Some("N+1"),
            Self::CastSecondSpell => Some("N+2"),
            Self::Follow => Some("N+F"),
            Self::ClickCenter => None,
        }
    }

    fn button_label(self) -> String {
        match self.hotkey_label() {
            Some(hotkey) => format!("{} ({hotkey})", self.label()),
            None => self.label().to_owned(),
        }
    }
}

fn action_for_key_snapshot(
    trigger: KeyName,
    keys: &[KeyName],
    repeat: bool,
) -> Option<SnapshotAction> {
    if repeat || !keys.contains(&KeyName::N) {
        return None;
    }

    match trigger {
        KeyName::One => Some(SnapshotAction::SpellHotkey(b'1')),
        KeyName::Two => Some(SnapshotAction::SpellHotkey(b'2')),
        KeyName::Three => Some(SnapshotAction::SpellHotkey(b'3')),
        KeyName::Four => Some(SnapshotAction::SpellHotkey(b'4')),
        KeyName::F => Some(SnapshotAction::Assistant(AssistantAction::Follow)),
        KeyName::Ctrl
        | KeyName::Alt
        | KeyName::Shift
        | KeyName::B
        | KeyName::C
        | KeyName::N
        | KeyName::P
        | KeyName::O
        | KeyName::J => None,
    }
}

fn format_key_chord(keys: &[KeyName]) -> String {
    let mut chord = String::new();
    for key in keys {
        if !chord.is_empty() {
            chord.push('+');
        }
        chord.push_str(key.label());
    }
    chord
}
fn mouse_button_label(button: MouseButton) -> &'static str {
    match button {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
    }
}


pub struct ProbeGuiApp {
    network_state: NetworkState,
    network_event_rx: mpsc::Receiver<NetworkEvent>,
    ui_command_tx: mpsc::Sender<UiCommand>,
    hotkey_event_rx: mpsc::Receiver<HotkeyEvent>,
    clients: BTreeMap<u64, ClientRow>,
    log_entries: Vec<LogEntry>,
    selected_client_id: Option<u64>,
    outgoing_text: String,
    active_agent_client_id: Option<u64>,
    player_client_id: Option<u64>,
    target_portrait: TargetPortrait,
    hp_state: PartyResourceState,
    mp_state: PartyResourceState,
    player_marker_state: PlayerMarkerState,
    automation_enabled: bool,
    new_action_template: ActionTemplate,
    automation_actions: Vec<AutomationAction>,
    next_action_id: u64,
}
#[derive(Debug)]
struct ClientRow {
    peer_addr: String,
    connected: bool,
}

#[derive(Debug)]
struct LogEntry {
    client_id: Option<u64>,
    direction: &'static str,
    text: String,
}

impl ProbeGuiApp {
    pub fn new(
        network_state: NetworkState,
        network_event_rx: mpsc::Receiver<NetworkEvent>,
        ui_command_tx: mpsc::Sender<UiCommand>,
        hotkey_event_rx: mpsc::Receiver<HotkeyEvent>,
    ) -> Self {
        Self {
            network_state,
            network_event_rx,
            ui_command_tx,
            hotkey_event_rx,
            clients: BTreeMap::new(),
            log_entries: Vec::new(),
            selected_client_id: None,
            outgoing_text: String::new(),
            active_agent_client_id: None,
            player_client_id: None,
            target_portrait: TargetPortrait::First,
            hp_state: PartyResourceState::default(),
            mp_state: PartyResourceState::default(),
            player_marker_state: PlayerMarkerState::default(),
            automation_enabled: false,
            new_action_template: ActionTemplate::HpBelowThreshold,
            automation_actions: Vec::new(),
            next_action_id: 1,
        }
    }

    fn drain_network_events(&mut self) {
        while let Ok(event) = self.network_event_rx.try_recv() {
            match event {
                NetworkEvent::ServerStarted { listen_addr } => {
                    self.push_log(None, "sys", format!("listening on {listen_addr}"));
                }
                NetworkEvent::ServerStartFailed { listen_addr, error } => {
                    self.push_log(
                        None,
                        "err",
                        format!("failed to bind {listen_addr}: {error}"),
                    );
                }
                NetworkEvent::ClientConnected {
                    client_id,
                    peer_addr,
                } => {
                    self.clients.insert(
                        client_id,
                        ClientRow {
                            peer_addr: peer_addr.clone(),
                            connected: true,
                        },
                    );
                    self.selected_client_id.get_or_insert(client_id);
                    self.push_log(
                        Some(client_id),
                        "sys",
                        format!("connected from {peer_addr}"),
                    );
                }
                NetworkEvent::ClientDisconnected { client_id, reason } => {
                    if let Some(client) = self.clients.get_mut(&client_id) {
                        client.connected = false;
                    }
                    self.push_log(Some(client_id), "sys", format!("disconnected: {reason}"));
                    if self.active_agent_client_id == Some(client_id) {
                        self.active_agent_client_id = None;
                        self.push_log(
                            Some(client_id),
                            "role",
                            "agent cleared because client disconnected".to_owned(),
                        );
                    }
                    if self.player_client_id == Some(client_id) {
                        self.player_client_id = None;
                        self.push_log(
                            Some(client_id),
                            "role",
                            "player cleared because client disconnected".to_owned(),
                        );
                    }
                }
                NetworkEvent::ClientLine { client_id, line } => {
                    self.push_log(Some(client_id), "in", line);
                }
                NetworkEvent::ClientKeySnapshot {
                    client_id,
                    trigger,
                    keys,
                    repeat,
                } => {
                    self.handle_client_key_snapshot(client_id, trigger, keys, repeat);
                }
                NetworkEvent::ClientAssistantKey { client_id, event } => {
                    self.handle_client_assistant_key_event(client_id, event);
                }
                NetworkEvent::ClientAssistantMouse { client_id, event } => {
                    self.handle_client_assistant_mouse_event(client_id, event);
                }
                NetworkEvent::HpStatus { client_id, status } => {
                    self.apply_hp_status(client_id, status, Instant::now());
                }
                NetworkEvent::PlayerMarker { client_id, status } => {
                    self.apply_player_marker_status(client_id, status, Instant::now());
                }
                NetworkEvent::CommandSent { client_id, line } => {
                    self.push_log(Some(client_id), "out", line);
                }
                NetworkEvent::CommandRejected { client_id, reason } => {
                    self.push_log(client_id, "err", reason);
                }
            }
        }
    }

    fn selected_client_is_connected(&self) -> bool {
        self.selected_client_id
            .and_then(|client_id| self.clients.get(&client_id))
            .is_some_and(|client| client.connected)
    }

    fn client_is_connected(&self, client_id: u64) -> bool {
        self.clients
            .get(&client_id)
            .is_some_and(|client| client.connected)
    }

    fn drain_hotkey_events(&mut self) {
        while let Ok(event) = self.hotkey_event_rx.try_recv() {
            match event {}
        }
    }

    fn handle_client_key_snapshot(
        &mut self,
        client_id: u64,
        trigger: KeyName,
        keys: Vec<KeyName>,
        repeat: bool,
    ) {
        if !self.client_is_player(client_id) {
            self.push_log(
                Some(client_id),
                "hotkey",
                "ignored key_snapshot from non-player client".to_owned(),
            );
            return;
        }

        let Some(action) = action_for_key_snapshot(trigger, &keys, repeat) else {
            return;
        };

        self.push_log(
            Some(client_id),
            "hotkey",
            format!(
                "key_snapshot {} -> {}",
                format_key_chord(&keys),
                action.label()
            ),
        );
        self.send_snapshot_action(action);
    }

    fn handle_client_assistant_key_event(
        &mut self,
        client_id: u64,
        event: ClientAssistantKeyEvent,
    ) {
        if !self.client_is_player(client_id) {
            self.push_log(
                Some(client_id),
                "assistant-key",
                "ignored assistant key from non-player client".to_owned(),
            );
            return;
        }

        let chord = if event.modifiers.is_empty() {
            event.key.clone()
        } else {
            format!("{}+{}", format_key_chord(&event.modifiers), event.key)
        };
        self.push_log(
            Some(client_id),
            "assistant-key",
            format!(
                "{} {} vk={} scan={:?} repeat={}",
                event.phase.label(),
                chord,
                event.virtual_key,
                event.scan_code,
                event.repeat
            ),
        );

        if let Err(error) = self.send_assistant_key_to_active_agent(event) {
            self.push_log(
                Some(client_id),
                "err",
                format!("{error} for assistant key {chord}"),
            );
        }
    }
    fn handle_client_assistant_mouse_event(
        &mut self,
        client_id: u64,
        event: ClientAssistantMouseEvent,
    ) {
        if !self.client_is_player(client_id) {
            self.push_log(
                Some(client_id),
                "assistant-mouse",
                "ignored assistant mouse from non-player client".to_owned(),
            );
            return;
        }

        let description = match (event.kind, event.button) {
            (ClientMouseEventKind::Move, _) => format!("move x={} y={}", event.x, event.y),
            (ClientMouseEventKind::Down, Some(button)) => {
                format!("{} down x={} y={}", mouse_button_label(button), event.x, event.y)
            }
            (ClientMouseEventKind::Up, Some(button)) => {
                format!("{} up x={} y={}", mouse_button_label(button), event.x, event.y)
            }
            (kind, None) => format!("{kind:?} x={} y={}", event.x, event.y),
        };
        self.push_log(Some(client_id), "assistant-mouse", description.clone());

        if let Err(error) = self.send_assistant_mouse_to_active_agent(event) {
            self.push_log(
                Some(client_id),
                "err",
                format!("{error} for assistant mouse {description}"),
            );
        }
    }


    fn activate_agent(&mut self, client_id: u64) {
        if !self.client_is_connected(client_id) {
            self.push_log(
                Some(client_id),
                "err",
                "cannot activate agent for a disconnected client".to_owned(),
            );
            return;
        }

        if let Some(previous_client_id) = self.active_agent_client_id.replace(client_id)
            && previous_client_id != client_id
        {
            self.push_log(
                Some(previous_client_id),
                "role",
                "agent disabled because another client was activated".to_owned(),
            );
        }
        self.push_log(Some(client_id), "role", "agent activated".to_owned());
    }

    fn disable_agent(&mut self) {
        if let Some(client_id) = self.active_agent_client_id.take() {
            self.push_log(Some(client_id), "role", "agent disabled".to_owned());
        }
    }

    fn activate_player(&mut self, client_id: u64) {
        if !self.client_is_connected(client_id) {
            self.push_log(
                Some(client_id),
                "err",
                "cannot mark player for a disconnected client".to_owned(),
            );
            return;
        }

        if let Some(previous_client_id) = self.player_client_id.replace(client_id)
            && previous_client_id != client_id
        {
            self.push_log(
                Some(previous_client_id),
                "role",
                "player disabled because another client was marked".to_owned(),
            );
        }
        self.push_log(Some(client_id), "role", "player marked".to_owned());
    }

    fn disable_player(&mut self) {
        if let Some(client_id) = self.player_client_id.take() {
            self.push_log(Some(client_id), "role", "player disabled".to_owned());
        }
    }

    fn client_is_player(&self, client_id: u64) -> bool {
        self.player_client_id == Some(client_id) && self.client_is_connected(client_id)
    }
    fn client_is_active_agent(&self, client_id: u64) -> bool {
        self.active_agent_client_id == Some(client_id) && self.client_is_connected(client_id)
    }


    fn apply_hp_status(&mut self, client_id: u64, status: ClientHpStatus, received_at: Instant) {
        if !self.client_is_active_agent(client_id) {
            return;
        }
        for player in status.players {
            let Some(target) = TargetPortrait::from_hp_target(&player.target) else {
                continue;
            };
            *self.hp_state.get_mut(target) = ResourceSlotState::from_telemetry(
                &player.status,
                player.hp_percent,
                player.confidence,
                player.reason,
                received_at,
            );
            *self.mp_state.get_mut(target) = ResourceSlotState::from_telemetry(
                player.mp_status.as_deref().unwrap_or("unknown"),
                player.mp_percent,
                player.mp_confidence,
                player.mp_reason,
                received_at,
            );
        }
    }

    fn apply_player_marker_status(
        &mut self,
        client_id: u64,
        status: ClientPlayerMarkerStatus,
        received_at: Instant,
    ) {
        if !self.client_is_active_agent(client_id) {
            return;
        }
        self.player_marker_state = PlayerMarkerState::from_telemetry(status, received_at);
    }

    fn add_automation_action(&mut self, template: ActionTemplate) {
        let id = self.next_action_id;
        self.next_action_id += 1;
        self.automation_actions
            .push(AutomationAction::from_template(id, template));
    }

    fn spell_command(target: TargetPortrait, hotkey: u8) -> String {
        format!(
            "cast_spell_on_{} hotkey={}",
            target.command_suffix(),
            hotkey as char
        )
    }

    fn send_text_to_active_agent(&mut self, text: String) -> Result<(), String> {
        let Some(agent_client_id) = self.active_agent_client_id else {
            return Err("no active agent selected".to_owned());
        };
        if !self.client_is_connected(agent_client_id) {
            self.active_agent_client_id = None;
            return Err("active agent is disconnected".to_owned());
        }

        self.ui_command_tx
            .send(UiCommand::SendString {
                client_id: agent_client_id,
                text,
            })
            .map_err(|_| "command queue is unavailable".to_owned())
    }

    fn send_assistant_key_to_active_agent(
        &mut self,
        event: ClientAssistantKeyEvent,
    ) -> Result<(), String> {
        let Some(agent_client_id) = self.active_agent_client_id else {
            return Err("no active agent selected".to_owned());
        };
        if !self.client_is_connected(agent_client_id) {
            self.active_agent_client_id = None;
            return Err("active agent is disconnected".to_owned());
        }

        self.ui_command_tx
            .send(UiCommand::SendAssistantKey {
                client_id: agent_client_id,
                event,
            })
            .map_err(|_| "command queue is unavailable".to_owned())
    }
    fn send_assistant_mouse_to_active_agent(
        &mut self,
        event: ClientAssistantMouseEvent,
    ) -> Result<(), String> {
        let Some(agent_client_id) = self.active_agent_client_id else {
            return Err("no active agent selected".to_owned());
        };
        if !self.client_is_connected(agent_client_id) {
            self.active_agent_client_id = None;
            return Err("active agent is disconnected".to_owned());
        }

        self.ui_command_tx
            .send(UiCommand::SendAssistantMouse {
                client_id: agent_client_id,
                event,
            })
            .map_err(|_| "command queue is unavailable".to_owned())
    }

    fn evaluate_automation_action(
        &self,
        action: &AutomationAction,
        now: Instant,
    ) -> AutomationDecision {
        if !action.enabled {
            return AutomationDecision::Wait("disabled".to_owned());
        }
        if self.active_agent_client_id.is_none() {
            return AutomationDecision::Wait("no active agent selected".to_owned());
        }

        let hp_percent = match self.hp_state.get(action.target).fresh_known_percent(now, "HP") {
            Ok(percent) => percent,
            Err(reason) => return AutomationDecision::Wait(reason),
        };

        match action.kind {
            AutomationActionKind::HpBelowThreshold {
                threshold_percent,
                minimum_first_mp_percent,
            } => {
                if hp_percent >= threshold_percent {
                    return AutomationDecision::Wait(format!(
                        "waiting: HP {:.0}% >= threshold {:.0}%",
                        hp_percent, threshold_percent
                    ));
                }
                if let Some(minimum_first_mp_percent) = minimum_first_mp_percent {
                    let first_mp_percent = match self
                        .mp_state
                        .get(TargetPortrait::First)
                        .fresh_known_percent(now, "MP")
                    {
                        Ok(percent) => percent,
                        Err(reason) => return AutomationDecision::Wait(reason),
                    };
                    if first_mp_percent < minimum_first_mp_percent {
                        return AutomationDecision::Wait(format!(
                            "waiting: player 1 MP {:.0}% < minimum {:.0}%",
                            first_mp_percent, minimum_first_mp_percent
                        ));
                    }
                }
                if let Some(last_cast_at) = action.last_cast_at
                    && now.duration_since(last_cast_at) < HP_THRESHOLD_CAST_COOLDOWN
                {
                    return AutomationDecision::Wait("cooldown".to_owned());
                }
                AutomationDecision::Cast {
                    target: action.target,
                    hotkey: action.hotkey,
                }
            }
            AutomationActionKind::Periodic { interval_seconds } => {
                let interval = Duration::from_secs_f32(interval_seconds.max(0.1));
                if let Some(last_cast_at) = action.last_cast_at
                    && now.duration_since(last_cast_at) < interval
                {
                    return AutomationDecision::Wait("waiting for interval".to_owned());
                }
                AutomationDecision::Cast {
                    target: action.target,
                    hotkey: action.hotkey,
                }
            }
        }
    }

    fn tick_automation(&mut self, now: Instant) {
        if !self.automation_enabled {
            return;
        }

        for index in 0..self.automation_actions.len() {
            let decision = {
                let action = &self.automation_actions[index];
                self.evaluate_automation_action(action, now)
            };
            match decision {
                AutomationDecision::Wait(status) => {
                    self.automation_actions[index].status = status;
                }
                AutomationDecision::Cast { target, hotkey } => {
                    let command = Self::spell_command(target, hotkey);
                    let action_id = self.automation_actions[index].id;
                    match self.send_text_to_active_agent(command.clone()) {
                        Ok(()) => {
                            let action = &mut self.automation_actions[index];
                            action.last_cast_at = Some(now);
                            action.status = format!("last cast: {command}");
                            self.push_log(
                                None,
                                "auto",
                                format!("action #{action_id} sent {command}"),
                            );
                        }
                        Err(error) => {
                            self.automation_actions[index].status = error.clone();
                            self.push_log(None, "auto", format!("action #{action_id}: {error}"));
                        }
                    }
                }
            }
        }
    }

    fn send_assistant_action(&mut self, action: AssistantAction) {
        let text = action.command(self.target_portrait);
        if let Err(error) = self.send_text_to_active_agent(text) {
            self.push_log(None, "err", format!("{error} for {}", action.label()));
        }
    }
    fn send_snapshot_action(&mut self, action: SnapshotAction) {
        match action {
            SnapshotAction::Assistant(action) => self.send_assistant_action(action),
            SnapshotAction::SpellHotkey(hotkey) => {
                let command = Self::spell_command(self.target_portrait, hotkey);
                if let Err(error) = self.send_text_to_active_agent(command) {
                    self.push_log(None, "err", format!("{error} for cast spell {}", hotkey as char));
                }
            }
        }
    }

    fn send_selected_command(&mut self) {
        let Some(client_id) = self.selected_client_id else {
            return;
        };

        if self.outgoing_text.trim().is_empty() {
            return;
        }

        let text = self.outgoing_text.clone();

        if self
            .ui_command_tx
            .send(UiCommand::SendString { client_id, text })
            .is_ok()
        {
            self.outgoing_text.clear();
        } else {
            self.push_log(
                Some(client_id),
                "err",
                "command queue is unavailable".to_owned(),
            );
        }
    }

    fn push_log(&mut self, client_id: Option<u64>, direction: &'static str, text: String) {
        self.log_entries.push(LogEntry {
            client_id,
            direction,
            text,
        });
    }
}

impl eframe::App for ProbeGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_network_events();
        self.drain_hotkey_events();
        let now = Instant::now();
        self.tick_automation(now);
        ctx.request_repaint_after(Duration::from_millis(250));

        egui::SidePanel::left("clients")
            .resizable(true)
            .default_width(220.0)
            .show(ctx, |ui| {
                ui.heading("Clients");
                ui.label(format!("Server: {}", self.network_state.listen_addr));
                ui.separator();

                if self.clients.is_empty() {
                    ui.label("Waiting for localhost clients...");
                    return;
                }

                let client_rows: Vec<_> = self
                    .clients
                    .iter()
                    .rev()
                    .map(|(&client_id, client)| {
                        (
                            client_id,
                            client.peer_addr.clone(),
                            client.connected,
                            self.active_agent_client_id == Some(client_id),
                            self.player_client_id == Some(client_id),
                        )
                    })
                    .collect();

                for (client_id, peer_addr, connected, is_agent, is_player) in client_rows {
                    let status = if connected { "connected" } else { "closed" };
                    let label = format!("#{client_id}  {status}\n{peer_addr}");
                    let selected = self.selected_client_id == Some(client_id);
                    ui.group(|ui| {
                        if ui.selectable_label(selected, label).clicked() {
                            self.selected_client_id = Some(client_id);
                        }
                        if is_agent {
                            ui.label("active agent");
                        }
                        if is_player {
                            ui.label("player input source");
                        }
                        let agent_label = if is_agent {
                            "Disable agent"
                        } else {
                            "Activate agent"
                        };
                        if ui
                            .add_enabled(connected, egui::Button::new(agent_label))
                            .clicked()
                        {
                            if is_agent {
                                self.disable_agent();
                            } else {
                                self.activate_agent(client_id);
                            }
                        }
                        let player_label = if is_player {
                            "Unmark player"
                        } else {
                            "Mark player"
                        };
                        if ui
                            .add_enabled(connected, egui::Button::new(player_label))
                            .clicked()
                        {
                            if is_player {
                                self.disable_player();
                            } else {
                                self.activate_player(client_id);
                            }
                        }
                    });
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("AI Probe GUI");
            ui.label("Incoming JSONL is appended below. Outgoing text is wrapped as send_string.");
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("Selected client:");
                match self.selected_client_id {
                    Some(client_id) => {
                        let status = if self.selected_client_is_connected() {
                            "connected"
                        } else {
                            "closed"
                        };
                        ui.monospace(format!("#{client_id} ({status})"));
                    }
                    None => {
                        ui.monospace("none");
                    }
                }
            });

            ui.separator();
            ui.heading("Party HP / MP");
            ui.horizontal_wrapped(|ui| {
                ui.label("Player 1:");
                ui.monospace(format!(
                    "{} | {}",
                    self.hp_state.first.display_text(now, "HP"),
                    self.mp_state.first.display_text(now, "MP")
                ));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Player 2:");
                ui.monospace(format!(
                    "{} | {}",
                    self.hp_state.second.display_text(now, "HP"),
                    self.mp_state.second.display_text(now, "MP")
                ));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Tracked player:");
                ui.monospace(self.player_marker_state.display_text(now));
            });

            ui.separator();
            ui.heading("Actions");
            ui.horizontal(|ui| {
                ui.label("Target portrait:");
                egui::ComboBox::from_id_salt("target_portrait")
                    .selected_text(self.target_portrait.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.target_portrait,
                            TargetPortrait::First,
                            TargetPortrait::First.label(),
                        );
                        ui.selectable_value(
                            &mut self.target_portrait,
                            TargetPortrait::Second,
                            TargetPortrait::Second.label(),
                        );
                    });
            });
            ui.horizontal_wrapped(|ui| {
                for action in [
                    AssistantAction::CastFirstSpell,
                    AssistantAction::CastSecondSpell,
                    AssistantAction::Follow,
                    AssistantAction::ClickCenter,
                ] {
                    if ui.button(action.button_label()).clicked() {
                        self.send_assistant_action(action);
                    }
                }
            });

            ui.separator();
            ui.heading("Automation");
            ui.checkbox(&mut self.automation_enabled, "Enable automation");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("new_action_template")
                    .selected_text(self.new_action_template.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.new_action_template,
                            ActionTemplate::HpBelowThreshold,
                            ActionTemplate::HpBelowThreshold.label(),
                        );
                        ui.selectable_value(
                            &mut self.new_action_template,
                            ActionTemplate::Periodic,
                            ActionTemplate::Periodic.label(),
                        );
                    });
                if ui.button("Add action").clicked() {
                    self.add_automation_action(self.new_action_template);
                }
            });

            let mut remove_action_id = None;
            for action in &mut self.automation_actions {
                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut action.enabled, "");
                        ui.label(format!("#{}", action.id));
                        ui.label(match &action.kind {
                            AutomationActionKind::HpBelowThreshold { .. } => {
                                ActionTemplate::HpBelowThreshold.label()
                            }
                            AutomationActionKind::Periodic { .. } => {
                                ActionTemplate::Periodic.label()
                            }
                        });
                        if ui.button("Remove").clicked() {
                            remove_action_id = Some(action.id);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Character:");
                        egui::ComboBox::from_id_salt(("automation_target", action.id))
                            .selected_text(action.target.label())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut action.target,
                                    TargetPortrait::First,
                                    TargetPortrait::First.label(),
                                );
                                ui.selectable_value(
                                    &mut action.target,
                                    TargetPortrait::Second,
                                    TargetPortrait::Second.label(),
                                );
                            });
                        ui.label("Spell:");
                        egui::ComboBox::from_id_salt(("automation_hotkey", action.id))
                            .selected_text((action.hotkey as char).to_string())
                            .show_ui(ui, |ui| {
                                for hotkey in b'1'..=b'4' {
                                    ui.selectable_value(
                                        &mut action.hotkey,
                                        hotkey,
                                        (hotkey as char).to_string(),
                                    );
                                }
                            });
                    });
                    match &mut action.kind {
                        AutomationActionKind::HpBelowThreshold {
                            threshold_percent,
                            minimum_first_mp_percent,
                        } => {
                            ui.add(
                                egui::Slider::new(threshold_percent, 1.0..=100.0)
                                    .text("HP threshold %"),
                            );
                            let mut mp_gate_enabled = minimum_first_mp_percent.is_some();
                            if ui
                                .checkbox(&mut mp_gate_enabled, "Require player 1 MP before cast")
                                .changed()
                            {
                                if mp_gate_enabled {
                                    minimum_first_mp_percent.get_or_insert(25.0);
                                } else {
                                    *minimum_first_mp_percent = None;
                                }
                            }
                            if let Some(minimum_first_mp_percent) = minimum_first_mp_percent.as_mut()
                            {
                                ui.add(
                                    egui::Slider::new(minimum_first_mp_percent, 1.0..=100.0)
                                        .text("Minimum player 1 MP % before cast"),
                                );
                            }
                        }
                        AutomationActionKind::Periodic { interval_seconds } => {
                            ui.add(
                                egui::Slider::new(interval_seconds, 1.0..=600.0)
                                    .text("interval seconds"),
                            );
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Status:");
                        ui.monospace(&action.status);
                    });
                });
            }
            if let Some(action_id) = remove_action_id {
                self.automation_actions
                    .retain(|action| action.id != action_id);
            }

            ui.horizontal(|ui| {
                let can_send = self.selected_client_is_connected();
                let text_edit = egui::TextEdit::singleline(&mut self.outgoing_text)
                    .desired_width(f32::INFINITY)
                    .hint_text("raw string to wrap in {\"type\":\"send_string\",...}");
                let response = ui.add_enabled(can_send, text_edit);

                let send_clicked = ui
                    .add_enabled(can_send, egui::Button::new("Send"))
                    .clicked();
                let submit_by_enter =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));

                if send_clicked || submit_by_enter {
                    self.send_selected_command();
                }
            });

            ui.separator();
            ui.heading("Log");

            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    for entry in &self.log_entries {
                        let prefix = match entry.client_id {
                            Some(client_id) => format!("[#{client_id} {}]", entry.direction),
                            None => format!("[{}]", entry.direction),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.monospace(prefix);
                            ui.label(&entry.text);
                        });
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ClientHpPlayerStatus;
    use std::time::Duration;

    fn test_app() -> (ProbeGuiApp, mpsc::Receiver<UiCommand>) {
        let (_network_event_tx, network_event_rx) = mpsc::channel();
        let (ui_command_tx, ui_command_rx) = mpsc::channel();
        let (_hotkey_event_tx, hotkey_event_rx) = mpsc::channel();
        let app = ProbeGuiApp::new(
            NetworkState {
                listen_addr: "127.0.0.1:0".to_owned(),
            },
            network_event_rx,
            ui_command_tx,
            hotkey_event_rx,
        );
        (app, ui_command_rx)
    }

    fn insert_connected_client(app: &mut ProbeGuiApp, client_id: u64) {
        app.clients.insert(
            client_id,
            ClientRow {
                peer_addr: format!("127.0.0.1:{}", 4000 + client_id),
                connected: true,
            },
        );
    }

    fn hp_status(
        target: &str,
        status: &str,
        hp_percent: Option<f32>,
        confidence: Option<f32>,
    ) -> ClientHpStatus {
        ClientHpStatus {
            layout: "evil-islands-1024x768".to_owned(),
            players: vec![ClientHpPlayerStatus {
                target: target.to_owned(),
                status: status.to_owned(),
                hp_percent,
                confidence,
                reason: None,
                mp_status: None,
                mp_percent: None,
                mp_confidence: None,
                mp_reason: None,
            }],
        }
    }
    fn hp_status_with_mp(
        target: &str,
        hp_status_name: &str,
        hp_percent: Option<f32>,
        hp_confidence: Option<f32>,
        mp_status_name: &str,
        mp_percent: Option<f32>,
        mp_confidence: Option<f32>,
    ) -> ClientHpStatus {
        ClientHpStatus {
            layout: "evil-islands-1024x768".to_owned(),
            players: vec![ClientHpPlayerStatus {
                target: target.to_owned(),
                status: hp_status_name.to_owned(),
                hp_percent,
                confidence: hp_confidence,
                reason: None,
                mp_status: Some(mp_status_name.to_owned()),
                mp_percent,
                mp_confidence,
                mp_reason: None,
            }],
        }
    }


    fn player_marker_status(
        status: &str,
        normalized_radius: Option<f32>,
        offset_x: Option<f32>,
        offset_y: Option<f32>,
        reason: Option<&str>,
    ) -> ClientPlayerMarkerStatus {
        ClientPlayerMarkerStatus {
            layout: "evil-islands-1024x768".to_owned(),
            status: status.to_owned(),
            normalized_radius,
            offset_x,
            offset_y,
            reason: reason.map(str::to_owned),
        }
    }

    fn activate_clients(app: &mut ProbeGuiApp) {
        insert_connected_client(app, 1);
        app.activate_agent(1);
        app.activate_player(1);
    }

    fn assert_send_string(command: UiCommand, expected_client_id: u64, expected_text: &str) {
        match command {
            UiCommand::SendString { client_id, text } => {
                assert_eq!(client_id, expected_client_id);
                assert_eq!(text, expected_text);
            }
            other => panic!("expected SendString, got {other:?}"),
        }
    }

    #[test]
    fn agent_activation_replaces_previous_agent() {
        let (mut app, _ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);

        app.activate_agent(1);
        assert_eq!(app.active_agent_client_id, Some(1));

        app.activate_agent(2);
        assert_eq!(app.active_agent_client_id, Some(2));
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "role"
                && entry.text == "agent disabled because another client was activated"
        }));

        app.disable_agent();
        assert_eq!(app.active_agent_client_id, None);
    }

    #[test]
    fn player_marker_replaces_previous_player_source() {
        let (mut app, _ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);

        app.activate_player(1);
        assert_eq!(app.player_client_id, Some(1));

        app.activate_player(2);
        assert_eq!(app.player_client_id, Some(2));
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "role"
                && entry.text == "player disabled because another client was marked"
        }));

        app.disable_player();
        assert_eq!(app.player_client_id, None);
    }

    #[test]
    fn action_button_labels_include_hotkeys() {
        assert_eq!(
            AssistantAction::CastFirstSpell.button_label(),
            "Cast first spell (N+1)"
        );
        assert_eq!(AssistantAction::ClickCenter.button_label(), "Click center");
        assert_eq!(
            AssistantAction::CastSecondSpell.button_label(),
            "Cast second spell (N+2)"
        );
        assert_eq!(AssistantAction::Follow.button_label(), "Follow (N+F)");
    }

    #[test]
    fn key_snapshot_action_mapping_requires_n_leader_and_non_repeat() {
        assert_eq!(
            action_for_key_snapshot(KeyName::Two, &[KeyName::N, KeyName::Two], false),
            Some(SnapshotAction::SpellHotkey(b'2'))
        );
        assert_eq!(
            action_for_key_snapshot(KeyName::Two, &[KeyName::N, KeyName::Two], true),
            None
        );
        assert_eq!(
            action_for_key_snapshot(KeyName::Two, &[KeyName::Ctrl, KeyName::Two], false),
            None
        );
        assert_eq!(
            action_for_key_snapshot(KeyName::N, &[KeyName::N, KeyName::Two], false),
            None
        );
    }

    #[test]
    fn n_f_key_snapshot_maps_to_follow() {
        assert_eq!(
            action_for_key_snapshot(KeyName::F, &[KeyName::N, KeyName::F], false),
            Some(SnapshotAction::Assistant(AssistantAction::Follow))
        );
    }

    #[test]
    fn assistant_action_sends_named_command_to_active_agent() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);

        app.send_assistant_action(AssistantAction::CastSecondSpell);

        assert_send_string(
            ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("assistant action command"),
            1,
            "cast_second_spell_on_player",
        );
    }

    #[test]
    fn click_center_action_sends_center_command_to_active_agent() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);

        app.send_assistant_action(AssistantAction::ClickCenter);

        assert_send_string(
            ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("click center command"),
            1,
            "click_center",
        );
    }

    #[test]
    fn client_key_snapshot_routes_spell_hotkey_to_agent() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);
        app.activate_player(1);

        app.handle_client_key_snapshot(1, KeyName::Two, vec![KeyName::N, KeyName::Two], false);

        assert_send_string(
            ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("assistant action command"),
            1,
            "cast_spell_on_player hotkey=2",
        );
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "hotkey"
                && entry.text == "key_snapshot N+2 -> Cast spell 2"
        }));
    }

    #[test]
    fn assistant_key_event_logs_and_forwards_down_up_to_active_agent() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);
        app.activate_player(1);

        app.handle_client_assistant_key_event(
            1,
            ClientAssistantKeyEvent {
                phase: ClientKeyPhase::Down,
                key: "1".to_owned(),
                virtual_key: 49,
                scan_code: Some(2),
                extended: false,
                modifiers: Vec::new(),
                repeat: false,
            },
        );
        app.handle_client_assistant_key_event(
            1,
            ClientAssistantKeyEvent {
                phase: ClientKeyPhase::Up,
                key: "1".to_owned(),
                virtual_key: 49,
                scan_code: Some(2),
                extended: true,
                modifiers: Vec::new(),
                repeat: false,
            },
        );

        for expected_phase in [ClientKeyPhase::Down, ClientKeyPhase::Up] {
            match ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("assistant key command")
            {
                UiCommand::SendAssistantKey { client_id, event } => {
                    assert_eq!(client_id, 1);
                    assert_eq!(event.phase, expected_phase);
                    assert_eq!(event.key, "1");
                    assert_eq!(event.virtual_key, 49);
                    assert_eq!(event.scan_code, Some(2));
                    assert_eq!(event.extended, expected_phase == ClientKeyPhase::Up);
                    assert!(!event.repeat);
                }
                other => panic!("expected SendAssistantKey, got {other:?}"),
            }
        }

        assert!(app.outgoing_text.is_empty());
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "assistant-key"
                && entry.text == "down 1 vk=49 scan=Some(2) repeat=false"
        }));
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "assistant-key"
                && entry.text == "up 1 vk=49 scan=Some(2) repeat=false"
        }));
    }
    #[test]
    fn assistant_mouse_event_logs_and_forwards_to_active_agent() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);
        app.activate_player(1);

        app.handle_client_assistant_mouse_event(
            1,
            ClientAssistantMouseEvent {
                kind: ClientMouseEventKind::Move,
                button: None,
                x: 640,
                y: 360,
            },
        );
        app.handle_client_assistant_mouse_event(
            1,
            ClientAssistantMouseEvent {
                kind: ClientMouseEventKind::Down,
                button: Some(MouseButton::Left),
                x: 640,
                y: 360,
            },
        );

        match ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("assistant mouse move command")
        {
            UiCommand::SendAssistantMouse { client_id, event } => {
                assert_eq!(client_id, 1);
                assert_eq!(event.kind, ClientMouseEventKind::Move);
                assert_eq!(event.button, None);
                assert_eq!(event.x, 640);
                assert_eq!(event.y, 360);
            }
            other => panic!("expected SendAssistantMouse, got {other:?}"),
        }
        match ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("assistant mouse button command")
        {
            UiCommand::SendAssistantMouse { client_id, event } => {
                assert_eq!(client_id, 1);
                assert_eq!(event.kind, ClientMouseEventKind::Down);
                assert_eq!(event.button, Some(MouseButton::Left));
                assert_eq!(event.x, 640);
                assert_eq!(event.y, 360);
            }
            other => panic!("expected SendAssistantMouse, got {other:?}"),
        }

        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "assistant-mouse"
                && entry.text == "move x=640 y=360"
        }));
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "assistant-mouse"
                && entry.text == "left down x=640 y=360"
        }));
    }


    #[test]
    fn vm_keyboard_and_mouse_events_from_non_player_client_are_ignored() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);
        app.activate_agent(1);
        app.activate_player(2);

        app.handle_client_key_snapshot(1, KeyName::Two, vec![KeyName::N, KeyName::Two], false);
        app.handle_client_assistant_key_event(
            1,
            ClientAssistantKeyEvent {
                phase: ClientKeyPhase::Down,
                key: "1".to_owned(),
                virtual_key: 49,
                scan_code: Some(2),
                extended: false,
                modifiers: Vec::new(),
                repeat: false,
            },
        );
        app.handle_client_assistant_mouse_event(
            1,
            ClientAssistantMouseEvent {
                kind: ClientMouseEventKind::Down,
                button: Some(MouseButton::Left),
                x: 640,
                y: 360,
            },
        );

        assert!(ui_command_rx.try_recv().is_err());
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "hotkey"
                && entry.text == "ignored key_snapshot from non-player client"
        }));
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "assistant-key"
                && entry.text == "ignored assistant key from non-player client"
        }));
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(1)
                && entry.direction == "assistant-mouse"
                && entry.text == "ignored assistant mouse from non-player client"
        }));
    }

    #[test]
    fn assistant_action_uses_selected_second_portrait() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);
        app.target_portrait = TargetPortrait::Second;

        app.send_assistant_action(AssistantAction::CastSecondSpell);

        assert_send_string(
            ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("assistant action command"),
            1,
            "cast_second_spell_on_player_2",
        );
    }

    #[test]
    fn player_marker_status_updates_distance_display_state() {
        let (mut app, _ui_command_rx) = test_app();
        let now = Instant::now();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);

        app.apply_player_marker_status(
            1,
            player_marker_status("known", Some(0.25), Some(0.1), Some(-0.2), None),
            now,
        );

        assert_eq!(app.player_marker_state.normalized_radius, Some(0.25));
        assert_eq!(
            app.player_marker_state.display_text(now),
            "0.250 of max radius"
        );
    }

    #[test]
    fn non_active_agent_player_marker_is_ignored() {
        let (mut app, _ui_command_rx) = test_app();
        let now = Instant::now();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);
        app.activate_agent(1);

        app.apply_player_marker_status(
            2,
            player_marker_status("known", Some(0.25), Some(0.1), Some(-0.2), None),
            now,
        );

        assert_eq!(app.player_marker_state.normalized_radius, None);
        assert_eq!(app.player_marker_state.reason, "no telemetry yet");
    }

    #[test]
    fn hp_status_updates_party_state() {
        let (mut app, _ui_command_rx) = test_app();
        let now = Instant::now();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);

        app.apply_hp_status(1, hp_status("player", "known", Some(66.0), Some(0.9)), now);

        assert_eq!(app.hp_state.first.kind, ResourceSlotKind::Known);
        assert_eq!(app.hp_state.first.percent, Some(66.0));
        assert_eq!(app.hp_state.first.confidence, Some(0.9));
    }
    #[test]
    fn hp_and_mp_status_render_together() {
        let (mut app, _ui_command_rx) = test_app();
        let now = Instant::now();
        insert_connected_client(&mut app, 1);
        app.activate_agent(1);

        app.apply_hp_status(
            1,
            hp_status_with_mp(
                "player",
                "known",
                Some(66.0),
                Some(0.9),
                "known",
                Some(44.0),
                Some(0.8),
            ),
            now,
        );

        assert_eq!(
            app.hp_state.first.display_text(now, "HP"),
            "66% HP, confidence 0.90"
        );
        assert_eq!(
            app.mp_state.first.display_text(now, "MP"),
            "44% MP, confidence 0.80"
        );
    }

    #[test]
    fn non_active_agent_hp_status_is_ignored() {
        let (mut app, _ui_command_rx) = test_app();
        let now = Instant::now();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);
        app.activate_agent(1);

        app.apply_hp_status(2, hp_status("player", "known", Some(66.0), Some(0.9)), now);

        assert_eq!(app.hp_state.first.kind, ResourceSlotKind::Unknown);
        assert_eq!(app.hp_state.first.percent, None);
        assert_eq!(app.hp_state.first.reason, "no telemetry yet");
    }

    #[test]
    fn adding_action_templates_creates_editable_entries() {
        let (mut app, _ui_command_rx) = test_app();

        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.add_automation_action(ActionTemplate::Periodic);

        assert_eq!(app.automation_actions.len(), 2);
        assert!(app.automation_actions[0].enabled);
        assert_eq!(app.automation_actions[0].target, TargetPortrait::First);
        assert_eq!(app.automation_actions[0].hotkey, b'1');
        assert!(matches!(
            app.automation_actions[0].kind,
            AutomationActionKind::HpBelowThreshold { .. }
        ));
        assert!(matches!(
            app.automation_actions[1].kind,
            AutomationActionKind::Periodic { .. }
        ));
    }

    #[test]
    fn disabled_action_entries_send_nothing() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].enabled = false;
        app.apply_hp_status(
            1,
            hp_status("player", "known", Some(20.0), Some(0.9)),
            Instant::now(),
        );

        app.tick_automation(Instant::now());

        assert!(ui_command_rx.try_recv().is_err());
        assert_eq!(app.automation_actions[0].status, "disabled");
    }

    #[test]
    fn automation_sends_nothing_without_active_agent() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].kind = AutomationActionKind::HpBelowThreshold {
            threshold_percent: 50.0,
            minimum_first_mp_percent: None,
        };
        app.apply_hp_status(1, hp_status("player", "known", Some(25.0), Some(0.9)), now);

        app.tick_automation(now);

        assert!(ui_command_rx.try_recv().is_err());
        assert_eq!(app.automation_actions[0].status, "no active agent selected");
    }

    #[test]
    fn hp_threshold_action_sends_once_when_fresh_below_threshold() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].hotkey = b'3';
        app.automation_actions[0].kind = AutomationActionKind::HpBelowThreshold {
            threshold_percent: 50.0,
            minimum_first_mp_percent: None,
        };
        app.apply_hp_status(1, hp_status("player", "known", Some(25.0), Some(0.9)), now);

        app.tick_automation(now);
        app.tick_automation(now + Duration::from_millis(100));

        assert_send_string(
            ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("automatic command"),
            1,
            "cast_spell_on_player hotkey=3",
        );
        assert!(ui_command_rx.try_recv().is_err());
    }
    #[test]
    fn hp_threshold_action_waits_for_first_player_mp_gate() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].kind = AutomationActionKind::HpBelowThreshold {
            threshold_percent: 50.0,
            minimum_first_mp_percent: Some(30.0),
        };
        app.apply_hp_status(
            1,
            hp_status_with_mp(
                "player",
                "known",
                Some(25.0),
                Some(0.9),
                "known",
                Some(20.0),
                Some(0.8),
            ),
            now,
        );

        app.tick_automation(now);

        assert!(ui_command_rx.try_recv().is_err());
        assert_eq!(
            app.automation_actions[0].status,
            "waiting: player 1 MP 20% < minimum 30%"
        );
    }

    #[test]
    fn hp_threshold_action_casts_when_first_player_mp_gate_is_met() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].hotkey = b'4';
        app.automation_actions[0].kind = AutomationActionKind::HpBelowThreshold {
            threshold_percent: 50.0,
            minimum_first_mp_percent: Some(30.0),
        };
        app.apply_hp_status(
            1,
            hp_status_with_mp(
                "player",
                "known",
                Some(25.0),
                Some(0.9),
                "known",
                Some(45.0),
                Some(0.8),
            ),
            now,
        );

        app.tick_automation(now);

        assert_send_string(
            ui_command_rx
                .recv_timeout(Duration::from_secs(1))
                .expect("automatic command"),
            1,
            "cast_spell_on_player hotkey=4",
        );
        assert!(ui_command_rx.try_recv().is_err());
    }

    #[test]
    fn hp_threshold_action_sends_nothing_for_unknown_or_stale_hp() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.apply_hp_status(1, hp_status("player", "unknown", None, Some(0.0)), now);

        app.tick_automation(now);
        assert!(ui_command_rx.try_recv().is_err());

        app.apply_hp_status(1, hp_status("player", "known", Some(25.0), Some(0.9)), now);
        app.tick_automation(now + HP_STALE_AFTER + Duration::from_millis(1));
        assert!(ui_command_rx.try_recv().is_err());
    }

    #[test]
    fn periodic_action_respects_interval_and_target_hotkey() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::Periodic);
        app.automation_actions[0].target = TargetPortrait::Second;
        app.automation_actions[0].hotkey = b'4';
        app.automation_actions[0].kind = AutomationActionKind::Periodic {
            interval_seconds: 10.0,
        };
        app.apply_hp_status(
            1,
            hp_status("player_2", "known", Some(99.0), Some(0.9)),
            now,
        );

        app.tick_automation(now);
        app.tick_automation(now + Duration::from_secs(5));
        app.apply_hp_status(
            1,
            hp_status("player_2", "known", Some(99.0), Some(0.9)),
            now + Duration::from_secs(11),
        );
        app.tick_automation(now + Duration::from_secs(11));

        let first = ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("first periodic command");
        let second = ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("second periodic command");
        for command in [first, second] {
            assert_send_string(command, 1, "cast_spell_on_player_2 hotkey=4");
        }
        assert!(ui_command_rx.try_recv().is_err());
    }

    #[test]
    fn multiple_actions_keep_independent_cooldowns() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].hotkey = b'1';
        app.automation_actions[1].hotkey = b'2';
        app.apply_hp_status(1, hp_status("player", "known", Some(10.0), Some(0.9)), now);

        app.tick_automation(now);

        let commands: Vec<_> = (0..2)
            .map(|_| {
                ui_command_rx
                    .recv_timeout(Duration::from_secs(1))
                    .expect("automatic command")
            })
            .collect();
        assert_eq!(commands.len(), 2);
        assert!(ui_command_rx.try_recv().is_err());
    }
}
