use std::collections::BTreeMap;
use std::sync::mpsc;

use eframe::egui;

use crate::hotkeys::HotkeyEvent;
use crate::network::{NetworkEvent, NetworkState, UiCommand};
use crate::protocol::KeyName;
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
}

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

    fn send_assistant_action(&mut self, action: AssistantAction) {
        let Some(assistant_client_id) = self.active_assistant_client_id else {
            self.push_log(
                None,
                "err",
                format!("no active assistant selected for {}", action.label()),
            );
            return;
        };
        if !self.client_is_connected(assistant_client_id) {
            self.active_assistant_client_id = None;
            self.push_log(
                Some(assistant_client_id),
                "err",
                "active assistant is disconnected".to_owned(),
            );
            return;
        }

        let Some(player_client_id) = self.active_player_client_id else {
            self.push_log(
                None,
                "err",
                format!("no active player selected for {}", action.label()),
            );
            return;
        };
        if !self.client_is_connected(player_client_id) {
            self.active_player_client_id = None;
            self.push_log(
                Some(player_client_id),
                "err",
                "active player is disconnected".to_owned(),
            );
            return;
        }

        let text = action.command(self.target_portrait);
        if self
            .ui_command_tx
            .send(UiCommand::SendString {
                client_id: assistant_client_id,
                text,
            })
            .is_err()
        {
            self.push_log(
                Some(assistant_client_id),
                "err",
                "command queue is unavailable".to_owned(),
            );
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
}
