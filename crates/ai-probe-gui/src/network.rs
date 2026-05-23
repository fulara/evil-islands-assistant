use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use eframe::egui;

use crate::protocol::{
    ClientHpStatus, KeyName, SendStringCommand, parse_client_hp_status_line,
    parse_client_key_snapshot_line,
};

pub const SERVER_ADDR: &str = "0.0.0.0:8400";

#[derive(Clone, Debug)]
pub struct NetworkState {
    pub listen_addr: String,
}

#[derive(Debug)]
pub enum NetworkEvent {
    ServerStarted {
        listen_addr: String,
    },
    ServerStartFailed {
        listen_addr: String,
        error: String,
    },
    ClientConnected {
        client_id: u64,
        peer_addr: String,
    },
    ClientDisconnected {
        client_id: u64,
        reason: String,
    },
    ClientLine {
        client_id: u64,
        line: String,
    },
    ClientKeySnapshot {
        client_id: u64,
        trigger: KeyName,
        keys: Vec<KeyName>,
        repeat: bool,
    },
    HpStatus {
        client_id: u64,
        status: ClientHpStatus,
    },
    CommandSent {
        client_id: u64,
        line: String,
    },
    CommandRejected {
        client_id: Option<u64>,
        reason: String,
    },
}

#[derive(Debug)]
pub enum UiCommand {
    SendString { client_id: u64, text: String },
}

type ClientSenders = Arc<Mutex<HashMap<u64, mpsc::Sender<WriterCommand>>>>;

#[derive(Debug)]
enum WriterCommand {
    SendString(String),
}

fn emit_disconnect(
    egui_ctx: &egui::Context,
    event_tx: &mpsc::Sender<NetworkEvent>,
    client_senders: &ClientSenders,
    disconnect_sent: &Arc<AtomicBool>,
    client_id: u64,
    reason: String,
) {
    remove_client_sender(client_senders, client_id);
    if !disconnect_sent.swap(true, Ordering::Relaxed) {
        send_event(
            egui_ctx,
            event_tx,
            NetworkEvent::ClientDisconnected { client_id, reason },
        );
    }
}

pub fn spawn_server(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<NetworkEvent>,
    ui_command_rx: mpsc::Receiver<UiCommand>,
) -> NetworkState {
    spawn_server_at(SERVER_ADDR, egui_ctx, event_tx, ui_command_rx)
}

fn spawn_server_at(
    listen_addr: &str,
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<NetworkEvent>,
    ui_command_rx: mpsc::Receiver<UiCommand>,
) -> NetworkState {
    let client_senders: ClientSenders = Arc::new(Mutex::new(HashMap::new()));

    spawn_command_router(
        egui_ctx.clone(),
        event_tx.clone(),
        ui_command_rx,
        client_senders.clone(),
    );

    let listener = match TcpListener::bind(listen_addr) {
        Ok(listener) => listener,
        Err(error) => {
            send_event(
                &egui_ctx,
                &event_tx,
                NetworkEvent::ServerStartFailed {
                    listen_addr: listen_addr.to_owned(),
                    error: error.to_string(),
                },
            );
            return NetworkState {
                listen_addr: listen_addr.to_owned(),
            };
        }
    };

    let bound_addr = listener
        .local_addr()
        .map(|addr| addr.to_string())
        .unwrap_or_else(|_| listen_addr.to_owned());
    send_event(
        &egui_ctx,
        &event_tx,
        NetworkEvent::ServerStarted {
            listen_addr: bound_addr.clone(),
        },
    );

    thread::spawn(move || {
        let next_client_id = AtomicU64::new(1);
        for incoming in listener.incoming() {
            match incoming {
                Ok(stream) => {
                    let client_id = next_client_id.fetch_add(1, Ordering::Relaxed);
                    spawn_client(
                        egui_ctx.clone(),
                        event_tx.clone(),
                        client_senders.clone(),
                        client_id,
                        stream,
                    );
                }
                Err(error) => {
                    send_event(
                        &egui_ctx,
                        &event_tx,
                        NetworkEvent::CommandRejected {
                            client_id: None,
                            reason: format!("accept failed: {error}"),
                        },
                    );
                }
            }
        }
    });

    NetworkState {
        listen_addr: bound_addr,
    }
}

fn spawn_command_router(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<NetworkEvent>,
    ui_command_rx: mpsc::Receiver<UiCommand>,
    client_senders: ClientSenders,
) {
    thread::spawn(move || {
        while let Ok(command) = ui_command_rx.recv() {
            match command {
                UiCommand::SendString { client_id, text } => {
                    let sender = match client_senders.lock() {
                        Ok(guard) => guard.get(&client_id).cloned(),
                        Err(_) => {
                            send_event(
                                &egui_ctx,
                                &event_tx,
                                NetworkEvent::CommandRejected {
                                    client_id: Some(client_id),
                                    reason: "client sender map poisoned".to_owned(),
                                },
                            );
                            continue;
                        }
                    };

                    let Some(sender) = sender else {
                        send_event(
                            &egui_ctx,
                            &event_tx,
                            NetworkEvent::CommandRejected {
                                client_id: Some(client_id),
                                reason: "client is not connected".to_owned(),
                            },
                        );
                        continue;
                    };

                    if sender.send(WriterCommand::SendString(text)).is_err() {
                        send_event(
                            &egui_ctx,
                            &event_tx,
                            NetworkEvent::CommandRejected {
                                client_id: Some(client_id),
                                reason: "client writer thread is unavailable".to_owned(),
                            },
                        );
                        continue;
                    }
                }
            }
        }
    });
}

fn spawn_client(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<NetworkEvent>,
    client_senders: ClientSenders,
    client_id: u64,
    stream: TcpStream,
) {
    let peer_addr = stream
        .peer_addr()
        .map(|addr| addr.to_string())
        .unwrap_or_else(|_| "<unknown>".to_owned());

    let writer_stream = match stream.try_clone() {
        Ok(writer_stream) => writer_stream,
        Err(error) => {
            send_event(
                &egui_ctx,
                &event_tx,
                NetworkEvent::CommandRejected {
                    client_id: Some(client_id),
                    reason: format!("stream clone failed: {error}"),
                },
            );
            return;
        }
    };

    let (writer_tx, writer_rx) = mpsc::channel();
    match client_senders.lock() {
        Ok(mut guard) => {
            guard.insert(client_id, writer_tx);
        }
        Err(_) => {
            send_event(
                &egui_ctx,
                &event_tx,
                NetworkEvent::CommandRejected {
                    client_id: Some(client_id),
                    reason: "client sender map poisoned".to_owned(),
                },
            );
            return;
        }
    }

    send_event(
        &egui_ctx,
        &event_tx,
        NetworkEvent::ClientConnected {
            client_id,
            peer_addr,
        },
    );

    let disconnect_sent = Arc::new(AtomicBool::new(false));

    let writer_ctx = egui_ctx.clone();
    let writer_events = event_tx.clone();
    let writer_senders = client_senders.clone();
    let writer_disconnect_sent = disconnect_sent.clone();
    thread::spawn(move || {
        run_writer(
            writer_ctx,
            writer_events,
            writer_senders,
            writer_disconnect_sent,
            client_id,
            writer_stream,
            writer_rx,
        );
    });

    thread::spawn(move || {
        run_reader(
            egui_ctx,
            event_tx,
            client_senders,
            disconnect_sent,
            client_id,
            stream,
        );
    });
}

fn run_writer(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<NetworkEvent>,
    client_senders: ClientSenders,
    disconnect_sent: Arc<AtomicBool>,
    client_id: u64,
    stream: TcpStream,
    writer_rx: mpsc::Receiver<WriterCommand>,
) {
    let mut writer = BufWriter::new(stream);

    while let Ok(command) = writer_rx.recv() {
        match command {
            WriterCommand::SendString(text) => {
                let line = match serde_json::to_string(&SendStringCommand::send_string(&text)) {
                    Ok(line) => line,
                    Err(error) => {
                        send_event(
                            &egui_ctx,
                            &event_tx,
                            NetworkEvent::CommandRejected {
                                client_id: Some(client_id),
                                reason: format!("serialize failed: {error}"),
                            },
                        );
                        continue;
                    }
                };

                if let Err(error) = writer
                    .write_all(line.as_bytes())
                    .and_then(|_| writer.write_all(b"\n"))
                    .and_then(|_| writer.flush())
                {
                    emit_disconnect(
                        &egui_ctx,
                        &event_tx,
                        &client_senders,
                        &disconnect_sent,
                        client_id,
                        format!("write failed: {error}"),
                    );
                    return;
                }
                send_event(
                    &egui_ctx,
                    &event_tx,
                    NetworkEvent::CommandSent { client_id, line },
                );
            }
        }
    }

    remove_client_sender(&client_senders, client_id);
}
fn run_reader(
    egui_ctx: egui::Context,
    event_tx: mpsc::Sender<NetworkEvent>,
    client_senders: ClientSenders,
    disconnect_sent: Arc<AtomicBool>,
    client_id: u64,
    stream: TcpStream,
) {
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        match line {
            Ok(line) => {
                let key_snapshot = parse_client_key_snapshot_line(&line);
                let hp_status = parse_client_hp_status_line(&line);
                send_event(
                    &egui_ctx,
                    &event_tx,
                    NetworkEvent::ClientLine { client_id, line },
                );
                if let Some(snapshot) = key_snapshot {
                    send_event(
                        &egui_ctx,
                        &event_tx,
                        NetworkEvent::ClientKeySnapshot {
                            client_id,
                            trigger: snapshot.trigger,
                            keys: snapshot.keys,
                            repeat: snapshot.repeat,
                        },
                    );
                }
                if let Some(status) = hp_status {
                    send_event(
                        &egui_ctx,
                        &event_tx,
                        NetworkEvent::HpStatus { client_id, status },
                    );
                }
            }
            Err(error) => {
                emit_disconnect(
                    &egui_ctx,
                    &event_tx,
                    &client_senders,
                    &disconnect_sent,
                    client_id,
                    format!("read failed: {error}"),
                );
                return;
            }
        }
    }

    emit_disconnect(
        &egui_ctx,
        &event_tx,
        &client_senders,
        &disconnect_sent,
        client_id,
        "client closed the connection".to_owned(),
    );
}

fn remove_client_sender(client_senders: &ClientSenders, client_id: u64) {
    if let Ok(mut guard) = client_senders.lock() {
        guard.remove(&client_id);
    }
}

fn send_event(
    egui_ctx: &egui::Context,
    event_tx: &mpsc::Sender<NetworkEvent>,
    event: NetworkEvent,
) {
    let _ = event_tx.send(event);
    egui_ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::time::Duration;

    fn recv_event(rx: &mpsc::Receiver<NetworkEvent>) -> NetworkEvent {
        rx.recv_timeout(Duration::from_secs(2))
            .expect("network event within timeout")
    }

    #[test]
    fn server_receives_lines_and_sends_commands() {
        let (event_tx, event_rx) = mpsc::channel();
        let (ui_command_tx, ui_command_rx) = mpsc::channel();
        let state = spawn_server_at(
            "127.0.0.1:0",
            egui::Context::default(),
            event_tx,
            ui_command_rx,
        );

        match recv_event(&event_rx) {
            NetworkEvent::ServerStarted { listen_addr } => {
                assert_eq!(listen_addr, state.listen_addr)
            }
            other => panic!("expected ServerStarted, got {other:?}"),
        }

        let mut client_stream = TcpStream::connect(state.listen_addr).expect("connect test client");
        let mut client_reader =
            BufReader::new(client_stream.try_clone().expect("clone test client stream"));
        client_stream
            .write_all(b"{\"type\":\"hello\",\"text\":\"from-test\"}\n")
            .expect("write client line");
        client_stream.flush().expect("flush client line");

        let client_id = match recv_event(&event_rx) {
            NetworkEvent::ClientConnected { client_id, .. } => client_id,
            other => panic!("expected ClientConnected, got {other:?}"),
        };
        match recv_event(&event_rx) {
            NetworkEvent::ClientLine {
                client_id: seen_client_id,
                line,
            } => {
                assert_eq!(seen_client_id, client_id);
                assert_eq!(line, r#"{"type":"hello","text":"from-test"}"#);
            }
            other => panic!("expected ClientLine, got {other:?}"),
        }

        ui_command_tx
            .send(UiCommand::SendString {
                client_id,
                text: "bridge".to_owned(),
            })
            .expect("send UI command");

        let mut outbound = String::new();
        client_reader
            .read_line(&mut outbound)
            .expect("read outbound command");
        assert_eq!(outbound, "{\"type\":\"send_string\",\"text\":\"bridge\"}\n");

        match recv_event(&event_rx) {
            NetworkEvent::CommandSent {
                client_id: seen_client_id,
                line,
            } => {
                assert_eq!(seen_client_id, client_id);
                assert_eq!(line, r#"{"type":"send_string","text":"bridge"}"#);
            }
            other => panic!("expected CommandSent, got {other:?}"),
        }
    }

    #[test]
    fn server_emits_typed_key_snapshot_after_raw_line() {
        let (event_tx, event_rx) = mpsc::channel();
        let (_ui_command_tx, ui_command_rx) = mpsc::channel();
        let state = spawn_server_at(
            "127.0.0.1:0",
            egui::Context::default(),
            event_tx,
            ui_command_rx,
        );

        match recv_event(&event_rx) {
            NetworkEvent::ServerStarted { .. } => {}
            other => panic!("expected ServerStarted, got {other:?}"),
        }

        let mut client_stream = TcpStream::connect(state.listen_addr).expect("connect test client");
        client_stream
            .write_all(
                b"{\"type\":\"key_snapshot\",\"trigger\":\"O\",\"trigger_vk\":79,\"keys\":[\"CTRL\",\"ALT\",\"O\"],\"repeat\":false}\n",
            )
            .expect("write key snapshot");
        client_stream.flush().expect("flush key snapshot");

        let client_id = match recv_event(&event_rx) {
            NetworkEvent::ClientConnected { client_id, .. } => client_id,
            other => panic!("expected ClientConnected, got {other:?}"),
        };
        match recv_event(&event_rx) {
            NetworkEvent::ClientLine {
                client_id: seen_client_id,
                line,
            } => {
                assert_eq!(seen_client_id, client_id);
                assert_eq!(
                    line,
                    r#"{"type":"key_snapshot","trigger":"O","trigger_vk":79,"keys":["CTRL","ALT","O"],"repeat":false}"#
                );
            }
            other => panic!("expected ClientLine, got {other:?}"),
        }
        match recv_event(&event_rx) {
            NetworkEvent::ClientKeySnapshot {
                client_id: seen_client_id,
                trigger,
                keys,
                repeat,
            } => {
                assert_eq!(seen_client_id, client_id);
                assert_eq!(trigger, KeyName::O);
                assert_eq!(keys, vec![KeyName::Ctrl, KeyName::Alt, KeyName::O]);
                assert!(!repeat);
            }
            other => panic!("expected ClientKeySnapshot, got {other:?}"),
        }
    }

    #[test]
    fn server_emits_typed_hp_status_after_raw_line() {
        let (event_tx, event_rx) = mpsc::channel();
        let (_ui_command_tx, ui_command_rx) = mpsc::channel();
        let state = spawn_server_at(
            "127.0.0.1:0",
            egui::Context::default(),
            event_tx,
            ui_command_rx,
        );

        match recv_event(&event_rx) {
            NetworkEvent::ServerStarted { .. } => {}
            other => panic!("expected ServerStarted, got {other:?}"),
        }

        let mut client_stream = TcpStream::connect(state.listen_addr).expect("connect test client");
        client_stream
            .write_all(
                b"{\"type\":\"hp_status\",\"layout\":\"evil-islands-1024x768\",\"players\":[{\"target\":\"player\",\"status\":\"known\",\"hp_percent\":75.0,\"confidence\":0.9}]}\n",
            )
            .expect("write HP status");
        client_stream.flush().expect("flush HP status");

        let client_id = match recv_event(&event_rx) {
            NetworkEvent::ClientConnected { client_id, .. } => client_id,
            other => panic!("expected ClientConnected, got {other:?}"),
        };
        match recv_event(&event_rx) {
            NetworkEvent::ClientLine {
                client_id: seen_client_id,
                line,
            } => {
                assert_eq!(seen_client_id, client_id);
                assert_eq!(
                    line,
                    r#"{"type":"hp_status","layout":"evil-islands-1024x768","players":[{"target":"player","status":"known","hp_percent":75.0,"confidence":0.9}]}"#
                );
            }
            other => panic!("expected ClientLine, got {other:?}"),
        }
        match recv_event(&event_rx) {
            NetworkEvent::HpStatus {
                client_id: seen_client_id,
                status,
            } => {
                assert_eq!(seen_client_id, client_id);
                assert_eq!(status.layout, "evil-islands-1024x768");
                assert_eq!(status.players[0].target, "player");
                assert_eq!(status.players[0].hp_percent, Some(75.0));
            }
            other => panic!("expected HpStatus, got {other:?}"),
        }
    }
}
