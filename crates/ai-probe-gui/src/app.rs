use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::hotkeys::HotkeyEvent;
use crate::network::{NetworkEvent, NetworkState, UiCommand};
use crate::protocol::{ClientHpStatus, KeyName};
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
enum HpSlotKind {
    Unknown,
    Known,
    UnsupportedResolution,
    CaptureError,
}

#[derive(Clone, Debug)]
struct HpSlotState {
    kind: HpSlotKind,
    percent: Option<f32>,
    confidence: Option<f32>,
    reason: String,
    received_at: Option<Instant>,
}

impl Default for HpSlotState {
    fn default() -> Self {
        Self {
            kind: HpSlotKind::Unknown,
            percent: None,
            confidence: None,
            reason: "no telemetry yet".to_owned(),
            received_at: None,
        }
    }
}

impl HpSlotState {
    fn from_telemetry(
        status: &str,
        percent: Option<f32>,
        confidence: Option<f32>,
        reason: Option<String>,
        received_at: Instant,
    ) -> Self {
        let kind = match status {
            "known" => HpSlotKind::Known,
            "unsupported_resolution" => HpSlotKind::UnsupportedResolution,
            "capture_error" => HpSlotKind::CaptureError,
            _ => HpSlotKind::Unknown,
        };
        Self {
            kind,
            percent: if kind == HpSlotKind::Known {
                percent
            } else {
                None
            },
            confidence,
            reason: reason.unwrap_or_else(|| status.to_owned()),
            received_at: Some(received_at),
        }
    }

    fn display_text(&self, now: Instant) -> String {
        if self.is_stale(now) {
            return "stale".to_owned();
        }
        match self.kind {
            HpSlotKind::Known => format!(
                "{:.0}% HP, confidence {:.2}",
                self.percent.unwrap_or(0.0),
                self.confidence.unwrap_or(0.0)
            ),
            HpSlotKind::Unknown => format!("unknown: {}", self.reason),
            HpSlotKind::UnsupportedResolution => format!("unsupported: {}", self.reason),
            HpSlotKind::CaptureError => format!("capture error: {}", self.reason),
        }
    }

    fn is_stale(&self, now: Instant) -> bool {
        self.received_at
            .is_none_or(|received_at| now.duration_since(received_at) > HP_STALE_AFTER)
    }

    fn fresh_known_percent(&self, now: Instant) -> Result<f32, String> {
        if self.is_stale(now) {
            return Err("HP telemetry stale".to_owned());
        }
        if self.kind != HpSlotKind::Known {
            return Err(format!("HP telemetry not known: {}", self.reason));
        }
        let confidence = self.confidence.unwrap_or(0.0);
        if confidence < HP_MIN_CONFIDENCE {
            return Err(format!("HP confidence too low: {confidence:.2}"));
        }
        self.percent
            .ok_or_else(|| "known HP missing percent".to_owned())
    }
}

#[derive(Clone, Debug, Default)]
struct PartyHpState {
    first: HpSlotState,
    second: HpSlotState,
}

impl PartyHpState {
    fn get(&self, target: TargetPortrait) -> &HpSlotState {
        match target {
            TargetPortrait::First => &self.first,
            TargetPortrait::Second => &self.second,
        }
    }

    fn get_mut(&mut self, target: TargetPortrait) -> &mut HpSlotState {
        match target {
            TargetPortrait::First => &mut self.first,
            TargetPortrait::Second => &mut self.second,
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
    HpBelowThreshold { threshold_percent: f32 },
    Periodic { interval_seconds: f32 },
}

impl AutomationAction {
    fn from_template(id: u64, template: ActionTemplate) -> Self {
        let kind = match template {
            ActionTemplate::HpBelowThreshold => AutomationActionKind::HpBelowThreshold {
                threshold_percent: 70.0,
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
}

impl AssistantAction {
    fn command(self, target: TargetPortrait) -> String {
        match self {
            Self::CastFirstSpell => format!("cast_first_spell_on_{}", target.command_suffix()),
            Self::CastSecondSpell => format!("cast_second_spell_on_{}", target.command_suffix()),
            Self::Follow => format!("follow_{}", target.command_suffix()),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::CastFirstSpell => "Cast first spell",
            Self::CastSecondSpell => "Cast second spell",
            Self::Follow => "Follow",
        }
    }

    fn hotkey_label(self) -> &'static str {
        match self {
            Self::CastFirstSpell => "Ctrl+Alt+P",
            Self::CastSecondSpell => "Ctrl+Alt+O",
            Self::Follow => "Ctrl+Alt+J",
        }
    }

    fn button_label(self) -> String {
        format!("{} ({})", self.label(), self.hotkey_label())
    }
}

fn action_for_key_snapshot(
    trigger: KeyName,
    keys: &[KeyName],
    repeat: bool,
) -> Option<AssistantAction> {
    if repeat || !keys.contains(&KeyName::Ctrl) || !keys.contains(&KeyName::Alt) {
        return None;
    }

    match trigger {
        KeyName::P => Some(AssistantAction::CastFirstSpell),
        KeyName::O => Some(AssistantAction::CastSecondSpell),
        KeyName::J => Some(AssistantAction::Follow),
        KeyName::Ctrl | KeyName::Alt => None,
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

pub struct ProbeGuiApp {
    network_state: NetworkState,
    network_event_rx: mpsc::Receiver<NetworkEvent>,
    ui_command_tx: mpsc::Sender<UiCommand>,
    hotkey_event_rx: mpsc::Receiver<HotkeyEvent>,
    clients: BTreeMap<u64, ClientRow>,
    log_entries: Vec<LogEntry>,
    selected_client_id: Option<u64>,
    outgoing_text: String,
    active_assistant_client_id: Option<u64>,
    active_player_client_id: Option<u64>,
    target_portrait: TargetPortrait,
    hp_state: PartyHpState,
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
            active_assistant_client_id: None,
            active_player_client_id: None,
            target_portrait: TargetPortrait::First,
            hp_state: PartyHpState::default(),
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
                    if self.active_assistant_client_id == Some(client_id) {
                        self.active_assistant_client_id = None;
                        self.push_log(
                            Some(client_id),
                            "role",
                            "assistant cleared because client disconnected".to_owned(),
                        );
                    }
                    if self.active_player_client_id == Some(client_id) {
                        self.active_player_client_id = None;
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
                NetworkEvent::HpStatus { client_id, status } => {
                    self.apply_hp_status(client_id, status, Instant::now());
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
            match event {
                HotkeyEvent::Action(action) => {
                    self.push_log(None, "hotkey", action.label().to_owned());
                    self.send_assistant_action(action);
                }
                HotkeyEvent::ListenerFailed(error) => {
                    self.push_log(
                        None,
                        "err",
                        format!("global hotkey listener failed: {error}"),
                    );
                }
            }
        }
    }

    fn handle_client_key_snapshot(
        &mut self,
        client_id: u64,
        trigger: KeyName,
        keys: Vec<KeyName>,
        repeat: bool,
    ) {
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
        self.send_assistant_action(action);
    }

    fn activate_assistant(&mut self, client_id: u64) {
        if !self.client_is_connected(client_id) {
            self.push_log(
                Some(client_id),
                "err",
                "cannot activate assistant for a disconnected client".to_owned(),
            );
            return;
        }

        if self.active_player_client_id == Some(client_id) {
            self.active_player_client_id = None;
            self.push_log(
                Some(client_id),
                "role",
                "player cleared because this client is now assistant".to_owned(),
            );
        }

        if let Some(previous_client_id) = self.active_assistant_client_id.replace(client_id)
            && previous_client_id != client_id
        {
            self.push_log(
                Some(previous_client_id),
                "role",
                "assistant disabled because another client was activated".to_owned(),
            );
        }
        self.push_log(Some(client_id), "role", "assistant activated".to_owned());
    }

    fn disable_assistant(&mut self) {
        if let Some(client_id) = self.active_assistant_client_id.take() {
            self.push_log(Some(client_id), "role", "assistant disabled".to_owned());
        }
    }

    fn activate_player(&mut self, client_id: u64) {
        if !self.client_is_connected(client_id) {
            self.push_log(
                Some(client_id),
                "err",
                "cannot activate player for a disconnected client".to_owned(),
            );
            return;
        }

        if self.active_assistant_client_id == Some(client_id) {
            self.active_assistant_client_id = None;
            self.push_log(
                Some(client_id),
                "role",
                "assistant cleared because this client is now player".to_owned(),
            );
        }

        if let Some(previous_client_id) = self.active_player_client_id.replace(client_id)
            && previous_client_id != client_id
        {
            self.push_log(
                Some(previous_client_id),
                "role",
                "player disabled because another client was activated".to_owned(),
            );
        }
        self.push_log(Some(client_id), "role", "player activated".to_owned());
    }

    fn disable_player(&mut self) {
        if let Some(client_id) = self.active_player_client_id.take() {
            self.push_log(Some(client_id), "role", "player disabled".to_owned());
        }
    }

    fn apply_hp_status(&mut self, client_id: u64, status: ClientHpStatus, received_at: Instant) {
        for player in status.players {
            let Some(target) = TargetPortrait::from_hp_target(&player.target) else {
                continue;
            };
            *self.hp_state.get_mut(target) = HpSlotState::from_telemetry(
                &player.status,
                player.hp_percent,
                player.confidence,
                player.reason,
                received_at,
            );
        }
        self.push_log(
            Some(client_id),
            "hp",
            format!("updated HP telemetry layout={}", status.layout),
        );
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

    fn send_text_to_active_assistant(&mut self, text: String) -> Result<(), String> {
        let Some(assistant_client_id) = self.active_assistant_client_id else {
            return Err("no active assistant selected".to_owned());
        };
        if !self.client_is_connected(assistant_client_id) {
            self.active_assistant_client_id = None;
            return Err("active assistant is disconnected".to_owned());
        }

        let Some(player_client_id) = self.active_player_client_id else {
            return Err("no active player selected".to_owned());
        };
        if !self.client_is_connected(player_client_id) {
            self.active_player_client_id = None;
            return Err("active player is disconnected".to_owned());
        }

        self.ui_command_tx
            .send(UiCommand::SendString {
                client_id: assistant_client_id,
                text,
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

        let hp_percent = match self.hp_state.get(action.target).fresh_known_percent(now) {
            Ok(percent) => percent,
            Err(reason) => return AutomationDecision::Wait(reason),
        };

        match action.kind {
            AutomationActionKind::HpBelowThreshold { threshold_percent } => {
                if hp_percent >= threshold_percent {
                    return AutomationDecision::Wait(format!(
                        "waiting: HP {:.0}% >= threshold {:.0}%",
                        hp_percent, threshold_percent
                    ));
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
                    match self.send_text_to_active_assistant(command.clone()) {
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
        if let Err(error) = self.send_text_to_active_assistant(text) {
            self.push_log(None, "err", format!("{error} for {}", action.label()));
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
                            self.active_assistant_client_id == Some(client_id),
                            self.active_player_client_id == Some(client_id),
                        )
                    })
                    .collect();

                for (client_id, peer_addr, connected, is_assistant, is_player) in client_rows {
                    let status = if connected { "connected" } else { "closed" };
                    let label = format!("#{client_id}  {status}\n{peer_addr}");
                    let selected = self.selected_client_id == Some(client_id);
                    ui.group(|ui| {
                        if ui.selectable_label(selected, label).clicked() {
                            self.selected_client_id = Some(client_id);
                        }
                        ui.horizontal_wrapped(|ui| {
                            if is_assistant {
                                ui.label("assistant");
                            }
                            if is_player {
                                ui.label("player");
                            }
                        });
                        ui.horizontal(|ui| {
                            let assistant_label = if is_assistant {
                                "Disable assistant"
                            } else {
                                "Activate assistant"
                            };
                            if ui
                                .add_enabled(connected, egui::Button::new(assistant_label))
                                .clicked()
                            {
                                if is_assistant {
                                    self.disable_assistant();
                                } else {
                                    self.activate_assistant(client_id);
                                }
                            }

                            let player_label = if is_player {
                                "Disable player"
                            } else {
                                "Activate player"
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
            ui.heading("Party HP");
            ui.horizontal_wrapped(|ui| {
                ui.label("Player 1:");
                ui.monospace(self.hp_state.first.display_text(now));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Player 2:");
                ui.monospace(self.hp_state.second.display_text(now));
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
                        AutomationActionKind::HpBelowThreshold { threshold_percent } => {
                            ui.add(
                                egui::Slider::new(threshold_percent, 1.0..=100.0)
                                    .text("HP threshold %"),
                            );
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
            }],
        }
    }

    fn activate_clients(app: &mut ProbeGuiApp) {
        insert_connected_client(app, 1);
        insert_connected_client(app, 2);
        app.activate_assistant(1);
        app.activate_player(2);
    }

    #[test]
    fn role_activation_is_exclusive() {
        let (mut app, _ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);

        app.activate_assistant(1);
        assert_eq!(app.active_assistant_client_id, Some(1));
        assert_eq!(app.active_player_client_id, None);

        app.activate_player(1);
        assert_eq!(app.active_assistant_client_id, None);
        assert_eq!(app.active_player_client_id, Some(1));

        app.activate_assistant(2);
        assert_eq!(app.active_assistant_client_id, Some(2));
        assert_eq!(app.active_player_client_id, Some(1));

        app.activate_player(2);
        assert_eq!(app.active_assistant_client_id, None);
        assert_eq!(app.active_player_client_id, Some(2));
    }

    #[test]
    fn action_button_labels_include_hotkeys() {
        assert_eq!(
            AssistantAction::CastFirstSpell.button_label(),
            "Cast first spell (Ctrl+Alt+P)"
        );
        assert_eq!(
            AssistantAction::CastSecondSpell.button_label(),
            "Cast second spell (Ctrl+Alt+O)"
        );
        assert_eq!(
            AssistantAction::Follow.button_label(),
            "Follow (Ctrl+Alt+J)"
        );
    }

    #[test]
    fn key_snapshot_action_mapping_requires_ctrl_alt_and_non_repeat() {
        assert_eq!(
            action_for_key_snapshot(
                KeyName::O,
                &[KeyName::Ctrl, KeyName::Alt, KeyName::O],
                false
            ),
            Some(AssistantAction::CastSecondSpell)
        );
        assert_eq!(
            action_for_key_snapshot(KeyName::O, &[KeyName::Ctrl, KeyName::Alt, KeyName::O], true),
            None
        );
        assert_eq!(
            action_for_key_snapshot(KeyName::O, &[KeyName::Ctrl, KeyName::O], false),
            None
        );
        assert_eq!(
            action_for_key_snapshot(
                KeyName::Alt,
                &[KeyName::Ctrl, KeyName::Alt, KeyName::O],
                false
            ),
            None
        );
    }

    #[test]
    fn assistant_action_sends_named_command_to_assistant() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);
        app.activate_assistant(1);
        app.activate_player(2);

        app.send_assistant_action(AssistantAction::CastSecondSpell);

        match ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("assistant action command")
        {
            UiCommand::SendString { client_id, text } => {
                assert_eq!(client_id, 1);
                assert_eq!(text, "cast_second_spell_on_player");
            }
        }
    }

    #[test]
    fn client_key_snapshot_routes_existing_assistant_action() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);
        app.activate_assistant(1);
        app.activate_player(2);

        app.handle_client_key_snapshot(
            2,
            KeyName::O,
            vec![KeyName::Ctrl, KeyName::Alt, KeyName::O],
            false,
        );

        match ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("assistant action command")
        {
            UiCommand::SendString { client_id, text } => {
                assert_eq!(client_id, 1);
                assert_eq!(text, "cast_second_spell_on_player");
            }
        }
        assert!(app.log_entries.iter().any(|entry| {
            entry.client_id == Some(2)
                && entry.direction == "hotkey"
                && entry.text == "key_snapshot CTRL+ALT+O -> Cast second spell"
        }));
    }

    #[test]
    fn assistant_action_uses_selected_second_portrait() {
        let (mut app, ui_command_rx) = test_app();
        insert_connected_client(&mut app, 1);
        insert_connected_client(&mut app, 2);
        app.activate_assistant(1);
        app.activate_player(2);
        app.target_portrait = TargetPortrait::Second;

        app.send_assistant_action(AssistantAction::CastSecondSpell);

        match ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("assistant action command")
        {
            UiCommand::SendString { client_id, text } => {
                assert_eq!(client_id, 1);
                assert_eq!(text, "cast_second_spell_on_player_2");
            }
        }
    }

    #[test]
    fn hp_status_updates_party_state() {
        let (mut app, _ui_command_rx) = test_app();
        let now = Instant::now();

        app.apply_hp_status(1, hp_status("player", "known", Some(66.0), Some(0.9)), now);

        assert_eq!(app.hp_state.first.kind, HpSlotKind::Known);
        assert_eq!(app.hp_state.first.percent, Some(66.0));
        assert_eq!(app.hp_state.first.confidence, Some(0.9));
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
    fn hp_threshold_action_sends_once_when_fresh_below_threshold() {
        let (mut app, ui_command_rx) = test_app();
        activate_clients(&mut app);
        let now = Instant::now();
        app.automation_enabled = true;
        app.add_automation_action(ActionTemplate::HpBelowThreshold);
        app.automation_actions[0].hotkey = b'3';
        app.automation_actions[0].kind = AutomationActionKind::HpBelowThreshold {
            threshold_percent: 50.0,
        };
        app.apply_hp_status(1, hp_status("player", "known", Some(25.0), Some(0.9)), now);

        app.tick_automation(now);
        app.tick_automation(now + Duration::from_millis(100));

        match ui_command_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("automatic command")
        {
            UiCommand::SendString { client_id, text } => {
                assert_eq!(client_id, 1);
                assert_eq!(text, "cast_spell_on_player hotkey=3");
            }
        }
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
            match command {
                UiCommand::SendString { client_id, text } => {
                    assert_eq!(client_id, 1);
                    assert_eq!(text, "cast_spell_on_player_2 hotkey=4");
                }
            }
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
