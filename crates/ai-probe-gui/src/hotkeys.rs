use std::sync::mpsc;
use std::thread;

use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
use ashpd::desktop::CreateSessionOptions;
use eframe::egui;
use futures_util::StreamExt;
use rdev::{Event, EventType, Key, listen};

use crate::app::AssistantAction;

#[derive(Debug)]
pub enum HotkeyEvent {
    Action(AssistantAction),
    ListenerStarted(String),
    ListenerFailed(String),
}

#[derive(Default)]
struct HotkeyState {
    control_down: bool,
    alt_down: bool,
    key_p_down: bool,
    key_o_down: bool,
    key_j_down: bool,
}

impl HotkeyState {
    fn handle_event(&mut self, event: Event) -> Option<AssistantAction> {
        match event.event_type {
            EventType::KeyPress(key) => self.handle_key_press(key),
            EventType::KeyRelease(key) => {
                self.handle_key_release(key);
                None
            }
            _ => None,
        }
    }

    fn handle_key_press(&mut self, key: Key) -> Option<AssistantAction> {
        match key {
            Key::ControlLeft | Key::ControlRight => {
                self.control_down = true;
                None
            }
            Key::Alt | Key::AltGr => {
                self.alt_down = true;
                None
            }
            Key::KeyP => {
                if self.key_p_down {
                    return None;
                }
                self.key_p_down = true;
                (self.control_down && self.alt_down).then_some(AssistantAction::CastFirstSpell)
            }
            Key::KeyO => {
                if self.key_o_down {
                    return None;
                }
                self.key_o_down = true;
                (self.control_down && self.alt_down).then_some(AssistantAction::CastSecondSpell)
            }
            Key::KeyJ => {
                if self.key_j_down {
                    return None;
                }
                self.key_j_down = true;
                (self.control_down && self.alt_down).then_some(AssistantAction::Follow)
            }
            _ => None,
        }
    }

    fn handle_key_release(&mut self, key: Key) {
        match key {
            Key::ControlLeft | Key::ControlRight => self.control_down = false,
            Key::Alt | Key::AltGr => self.alt_down = false,
            Key::KeyP => self.key_p_down = false,
            Key::KeyO => self.key_o_down = false,
            Key::KeyJ => self.key_j_down = false,
            _ => {}
        }
    }
}

const PORTAL_APP_ID: &str = "com.ohmypi.AIProbeGui";
const PORTAL_CAST_FIRST_ID: &str = "cast_first_spell";
const PORTAL_CAST_SECOND_ID: &str = "cast_second_spell";
const PORTAL_FOLLOW_ID: &str = "follow";

pub fn spawn_listener(egui_ctx: egui::Context, event_tx: mpsc::Sender<HotkeyEvent>) {
    let thread_ctx = egui_ctx.clone();
    let thread_tx = event_tx.clone();
    let spawn_result = thread::Builder::new()
        .name("ai-probe-hotkeys".to_owned())
        .spawn(move || {
            emit_event(
                &thread_ctx,
                &thread_tx,
                HotkeyEvent::ListenerStarted(
                    "rdev global hotkey listener started for Ctrl+Alt+P/O/J".to_owned(),
                ),
            );
            let mut state = HotkeyState::default();
            let callback_ctx = thread_ctx.clone();
            let callback_tx = thread_tx.clone();
            let listen_result = listen(move |event| {
                if let Some(action) = state.handle_event(event) {
                    emit_event(&callback_ctx, &callback_tx, HotkeyEvent::Action(action));
                }
            });

            if let Err(error) = listen_result {
                emit_event(
                    &thread_ctx,
                    &thread_tx,
                    HotkeyEvent::ListenerFailed(format!("rdev: {error:?}")),
                );
            }
        });

    if let Err(error) = spawn_result {
        emit_event(
            &egui_ctx,
            &event_tx,
            HotkeyEvent::ListenerFailed(error.to_string()),
        );
    }

    spawn_portal_listener(egui_ctx, event_tx);
}

fn spawn_portal_listener(egui_ctx: egui::Context, event_tx: mpsc::Sender<HotkeyEvent>) {
    let spawn_result = thread::Builder::new()
        .name("ai-probe-portal-hotkeys".to_owned())
        .spawn({
            let thread_ctx = egui_ctx.clone();
            let thread_tx = event_tx.clone();
            move || {
                let result = run_portal_listener(thread_ctx.clone(), thread_tx.clone());
                if let Err(error) = result {
                    emit_event(
                        &thread_ctx,
                        &thread_tx,
                        HotkeyEvent::ListenerFailed(format!("portal: {error}")),
                    );
                }
            }
        });

    if let Err(error) = spawn_result {
        emit_event(
            &egui_ctx,
            &event_tx,
            HotkeyEvent::ListenerFailed(format!("portal thread: {error}")),
        );
    }
}

fn run_portal_listener(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<HotkeyEvent>,
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("create tokio runtime failed: {error}"))?;
    runtime.block_on(run_portal_listener_async(egui_ctx, event_tx))
}

async fn run_portal_listener_async(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<HotkeyEvent>,
) -> Result<(), String> {
    if let Ok(app_id) = PORTAL_APP_ID.parse() {
        if let Err(error) = ashpd::register_host_app(app_id).await {
            emit_event(
                &egui_ctx,
                &event_tx,
                HotkeyEvent::ListenerFailed(format!(
                    "portal host app registration failed: {error}"
                )),
            );
        }
    }

    let portal = GlobalShortcuts::new()
        .await
        .map_err(|error| format!("create GlobalShortcuts proxy failed: {error}"))?;
    let version = portal.version();
    emit_event(
        &egui_ctx,
        &event_tx,
        HotkeyEvent::ListenerStarted(format!(
            "portal GlobalShortcuts v{version} binding Ctrl+Alt+P/O/J"
        )),
    );

    let session = portal
        .create_session(CreateSessionOptions::default())
        .await
        .map_err(|error| format!("CreateSession failed: {error}"))?;
    let shortcuts = [
        NewShortcut::new(PORTAL_CAST_FIRST_ID, "AI Probe: cast first spell")
            .preferred_trigger("CTRL+ALT+p"),
        NewShortcut::new(PORTAL_CAST_SECOND_ID, "AI Probe: cast second spell")
            .preferred_trigger("CTRL+ALT+o"),
        NewShortcut::new(PORTAL_FOLLOW_ID, "AI Probe: follow").preferred_trigger("CTRL+ALT+j"),
    ];
    let bind_request = portal
        .bind_shortcuts(&session, &shortcuts, None, BindShortcutsOptions::default())
        .await
        .map_err(|error| format!("BindShortcuts request failed: {error}"))?;
    let bind_response = bind_request
        .response()
        .map_err(|error| format!("BindShortcuts failed or was cancelled: {error}"))?;
    emit_event(
        &egui_ctx,
        &event_tx,
        HotkeyEvent::ListenerStarted(format!(
            "portal bound {} global shortcuts",
            bind_response.shortcuts().len()
        )),
    );

    let mut activated = portal
        .receive_activated()
        .await
        .map_err(|error| format!("receive Activated failed: {error}"))?;
    while let Some(event) = activated.next().await {
        let action = match event.shortcut_id() {
            PORTAL_CAST_FIRST_ID => AssistantAction::CastFirstSpell,
            PORTAL_CAST_SECOND_ID => AssistantAction::CastSecondSpell,
            PORTAL_FOLLOW_ID => AssistantAction::Follow,
            other => {
                emit_event(
                    &egui_ctx,
                    &event_tx,
                    HotkeyEvent::ListenerFailed(format!(
                        "portal activated unknown shortcut id {other}"
                    )),
                );
                continue;
            }
        };
        emit_event(&egui_ctx, &event_tx, HotkeyEvent::Action(action));
    }

    Err("portal Activated stream ended".to_owned())
}

fn emit_event(egui_ctx: &egui::Context, event_tx: &mpsc::Sender<HotkeyEvent>, event: HotkeyEvent) {
    let _ = event_tx.send(event);
    egui_ctx.request_repaint();
}
