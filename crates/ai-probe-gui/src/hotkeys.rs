use std::sync::mpsc;
use std::thread;

use eframe::egui;
use rdev::{Event, EventType, Key, listen};

use crate::app::AssistantAction;

#[derive(Debug)]
pub enum HotkeyEvent {
    Action(AssistantAction),
    ListenerFailed(String),
}

#[derive(Default)]
struct HotkeyState {
    ctrl_left_down: bool,
    ctrl_right_down: bool,
    alt_left_down: bool,
    alt_gr_down: bool,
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
            Key::ControlLeft => {
                self.ctrl_left_down = true;
                None
            }
            Key::ControlRight => {
                self.ctrl_right_down = true;
                None
            }
            Key::Alt => {
                self.alt_left_down = true;
                None
            }
            Key::AltGr => {
                self.alt_gr_down = true;
                None
            }
            Key::KeyP => {
                if self.key_p_down {
                    return None;
                }
                self.key_p_down = true;
                (self.ctrl_down() && self.alt_down()).then_some(AssistantAction::CastFirstSpell)
            }
            Key::KeyO => {
                if self.key_o_down {
                    return None;
                }
                self.key_o_down = true;
                (self.ctrl_down() && self.alt_down()).then_some(AssistantAction::CastSecondSpell)
            }
            Key::KeyJ => {
                if self.key_j_down {
                    return None;
                }
                self.key_j_down = true;
                (self.ctrl_down() && self.alt_down()).then_some(AssistantAction::Follow)
            }
            _ => None,
        }
    }

    fn handle_key_release(&mut self, key: Key) {
        match key {
            Key::ControlLeft => self.ctrl_left_down = false,
            Key::ControlRight => self.ctrl_right_down = false,
            Key::Alt => self.alt_left_down = false,
            Key::AltGr => self.alt_gr_down = false,
            Key::KeyP => self.key_p_down = false,
            Key::KeyO => self.key_o_down = false,
            Key::KeyJ => self.key_j_down = false,
            _ => {}
        }
    }

    fn ctrl_down(&self) -> bool {
        self.ctrl_left_down || self.ctrl_right_down
    }

    fn alt_down(&self) -> bool {
        self.alt_left_down || self.alt_gr_down
    }
}

pub fn spawn_listener(egui_ctx: egui::Context, event_tx: mpsc::Sender<HotkeyEvent>) {
    let thread_ctx = egui_ctx.clone();
    let thread_tx = event_tx.clone();
    let spawn_result = thread::Builder::new()
        .name("ai-probe-hotkeys".to_owned())
        .spawn(move || {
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
                    HotkeyEvent::ListenerFailed(format!("{error:?}")),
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
}

fn emit_event(egui_ctx: &egui::Context, event_tx: &mpsc::Sender<HotkeyEvent>, event: HotkeyEvent) {
    let _ = event_tx.send(event);
    egui_ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_alt_action_key_triggers_action_once_until_release() {
        let mut state = HotkeyState::default();
        assert_eq!(state.handle_key_press(Key::ControlLeft), None);
        assert_eq!(state.handle_key_press(Key::Alt), None);
        assert_eq!(
            state.handle_key_press(Key::KeyO),
            Some(AssistantAction::CastSecondSpell)
        );
        assert_eq!(state.handle_key_press(Key::KeyO), None);

        state.handle_key_release(Key::KeyO);
        assert_eq!(
            state.handle_key_press(Key::KeyO),
            Some(AssistantAction::CastSecondSpell)
        );
    }

    #[test]
    fn action_key_requires_ctrl_and_alt() {
        let mut state = HotkeyState::default();
        assert_eq!(state.handle_key_press(Key::ControlRight), None);
        assert_eq!(state.handle_key_press(Key::KeyP), None);

        state.handle_key_release(Key::KeyP);
        assert_eq!(state.handle_key_press(Key::AltGr), None);
        assert_eq!(
            state.handle_key_press(Key::KeyP),
            Some(AssistantAction::CastFirstSpell)
        );
    }

    #[test]
    fn releasing_one_modifier_side_keeps_other_side_active() {
        let mut state = HotkeyState::default();
        assert_eq!(state.handle_key_press(Key::ControlLeft), None);
        assert_eq!(state.handle_key_press(Key::ControlRight), None);
        assert_eq!(state.handle_key_press(Key::Alt), None);
        assert_eq!(state.handle_key_press(Key::AltGr), None);

        state.handle_key_release(Key::ControlLeft);
        state.handle_key_release(Key::Alt);
        assert_eq!(
            state.handle_key_press(Key::KeyJ),
            Some(AssistantAction::Follow)
        );
    }
}
