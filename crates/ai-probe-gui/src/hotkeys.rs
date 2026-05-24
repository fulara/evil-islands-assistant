use std::sync::mpsc;

use eframe::egui;

#[derive(Debug)]
pub enum HotkeyEvent {}

pub fn spawn_listener(_egui_ctx: egui::Context, _event_tx: mpsc::Sender<HotkeyEvent>) {
    // Host-side global hotkeys are intentionally disabled. Support hotkeys are
    // captured inside the Windows/VM agent so the game never receives swallowed
    // leader-key input.
}
