mod app;
mod hotkeys;
mod network;
mod protocol;

use std::sync::mpsc;

use app::ProbeGuiApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();

    eframe::run_native(
        "AI Probe GUI",
        options,
        Box::new(|cc| {
            let (network_event_tx, network_event_rx) = mpsc::channel();
            let (ui_command_tx, ui_command_rx) = mpsc::channel();
            let (hotkey_event_tx, hotkey_event_rx) = mpsc::channel();

            let network_state =
                network::spawn_server(cc.egui_ctx.clone(), network_event_tx, ui_command_rx);

            hotkeys::spawn_listener(cc.egui_ctx.clone(), hotkey_event_tx);

            Ok(Box::new(ProbeGuiApp::new(
                network_state,
                network_event_rx,
                ui_command_tx,
                hotkey_event_rx,
            )))
        }),
    )
}
