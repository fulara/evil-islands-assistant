#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::BTreeSet;
use std::env;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const DEFAULT_SERVER_ADDR: &str = "127.0.0.1:8400";
const DEFAULT_CONFIG_FILE: &str = "ai-probe-agent.ini";
const DEFAULT_LOG_FILE: &str = "ai-probe-agent.log";
const DEFAULT_PROFILE_DIR: &str = "profiles";
const DEFAULT_HP_INTERVAL_MS: u64 = 500;
const DEFAULT_WINDOW_SCAN_INTERVAL_SECONDS: u64 = 10;
const LOADED_LAYOUT_LOG_REPEAT_COUNT: usize = 3;
const HP_MIN_CONFIDENCE: f32 = 0.75;
const PLAYER_MARKER_MIN_CLUSTER_PIXELS: usize = 4;
const PLAYER_MARKER_MAX_CLUSTER_PIXELS: usize = 48;
const PLAYER_MARKER_MAX_CLUSTER_WIDTH: usize = 12;
const PLAYER_MARKER_MAX_CLUSTER_HEIGHT: usize = 12;
const PLAYER_MARKER_MIN_CLUSTER_WIDTH: usize = 2;
const PLAYER_MARKER_MIN_CLUSTER_HEIGHT: usize = 2;
const PLAYER_MARKER_MIN_CLUSTER_DENSITY: f32 = 0.6;
const REFERENCE_CLIENT_WIDTH: i32 = 1920;
const REFERENCE_CLIENT_HEIGHT: i32 = 1080;
const FOLLOW_ACTION_X: i32 = 46;
const FOLLOW_ACTION_Y: i32 = 884;
const FIRST_CHARACTER_PORTRAIT_X: i32 = 932;
const FIRST_CHARACTER_PORTRAIT_Y: i32 = 1000;
const SECOND_CHARACTER_PORTRAIT_X: i32 = 992;
const SECOND_CHARACTER_PORTRAIT_Y: i32 = FIRST_CHARACTER_PORTRAIT_Y;
const FIRST_SPELL_HOTKEY: u8 = b'1';
const SECOND_SPELL_HOTKEY: u8 = b'2';

#[derive(Clone, Debug, PartialEq, Eq)]
struct Config {
    server_addr: String,
    window_title: Option<String>,
    window_scan_interval: Duration,
    hp_interval: Duration,
    log_file: PathBuf,
    profile_dir: PathBuf,
}

const VK_BACK: u32 = 0x08;
const VK_TAB: u32 = 0x09;
const VK_RETURN: u32 = 0x0D;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_0: u32 = b'0' as u32;
const VK_9: u32 = b'9' as u32;
const VK_A: u32 = b'A' as u32;
const VK_B: u32 = b'B' as u32;
const VK_C: u32 = b'C' as u32;
const VK_F: u32 = b'F' as u32;
const VK_J: u32 = b'J' as u32;
const VK_N: u32 = b'N' as u32;
const VK_O: u32 = b'O' as u32;
const VK_P: u32 = b'P' as u32;
const VK_1: u32 = b'1' as u32;
const VK_2: u32 = b'2' as u32;
const VK_3: u32 = b'3' as u32;
const VK_4: u32 = b'4' as u32;
const VK_Z: u32 = b'Z' as u32;
const VK_NUMPAD0: u32 = 0x60;
const VK_NUMPAD9: u32 = 0x69;
const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyEventPhase {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyboardInput {
    virtual_key: u32,
    scan_code: u32,
    phase: KeyEventPhase,
    extended: bool,
    injected: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum RouterKeyName {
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

impl RouterKeyName {
    fn from_action_key(virtual_key: u32) -> Option<Self> {
        match virtual_key {
            VK_F => Some(Self::F),
            VK_1 => Some(Self::One),
            VK_2 => Some(Self::Two),
            VK_3 => Some(Self::Three),
            VK_4 => Some(Self::Four),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum SerializedKeyPhase {
    Down,
    Up,
}

impl From<KeyEventPhase> for SerializedKeyPhase {
    fn from(phase: KeyEventPhase) -> Self {
        match phase {
            KeyEventPhase::Down => Self::Down,
            KeyEventPhase::Up => Self::Up,
        }
    }
}

impl From<SerializedKeyPhase> for KeyEventPhase {
    fn from(phase: SerializedKeyPhase) -> Self {
        match phase {
            SerializedKeyPhase::Down => Self::Down,
            SerializedKeyPhase::Up => Self::Up,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
struct AssistantKeyEvent {
    #[serde(rename = "type")]
    kind: &'static str,
    phase: SerializedKeyPhase,
    key: &'static str,
    virtual_key: u32,
    scan_code: Option<u32>,
    extended: bool,
    modifiers: Vec<RouterKeyName>,
    repeat: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum SerializedMouseEventKind {
    Move,
    Down,
    Up,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
struct AssistantMouseEvent {
    #[serde(rename = "type")]
    kind: &'static str,
    event: SerializedMouseEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    button: Option<MouseButton>,
    x: i32,
    y: i32,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
struct KeySnapshotEvent {
    #[serde(rename = "type")]
    kind: &'static str,
    trigger: RouterKeyName,
    trigger_vk: u32,
    keys: Vec<RouterKeyName>,
    repeat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyboardClientEvent {
    AssistantKey(AssistantKeyEvent),
    AssistantMouse(AssistantMouseEvent),
    KeySnapshot(KeySnapshotEvent),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KeyboardRouter {
    assistant_leader_down: bool,
    action_leader_down: bool,
    ctrl_down: bool,
    alt_down: bool,
    shift_down: bool,
    assistant_keys: BTreeSet<u32>,
    action_keys: BTreeSet<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KeyboardRouterOutcome {
    swallow: bool,
    events: Vec<KeyboardClientEvent>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MouseInputKind {
    Move,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MouseInput {
    kind: MouseInputKind,
    button: Option<MouseButton>,
    x: i32,
    y: i32,
    injected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MouseRouterOutcome {
    swallow: bool,
    event: Option<KeyboardClientEvent>,
}


impl KeyboardRouter {
    fn handle_input(&mut self, input: KeyboardInput) -> KeyboardRouterOutcome {
        if input.injected {
            return KeyboardRouterOutcome::default();
        }

        self.update_modifier(input.virtual_key, input.phase);

        if input.virtual_key == VK_N && !self.assistant_leader_down {
            return self.handle_action_leader(input.phase);
        }

        if self.action_leader_down {
            return self.handle_action_mode(input);
        }

        if input.virtual_key == VK_B {
            return self.handle_assistant_leader(input.phase);
        }

        if self.assistant_leader_down {
            return self.handle_assistant_mode(input);
        }

        KeyboardRouterOutcome::default()
    }

    fn handle_action_leader(&mut self, phase: KeyEventPhase) -> KeyboardRouterOutcome {
        match phase {
            KeyEventPhase::Down => {
                self.action_leader_down = true;
                KeyboardRouterOutcome {
                    swallow: true,
                    events: Vec::new(),
                }
            }
            KeyEventPhase::Up => {
                self.action_leader_down = false;
                self.action_keys.clear();
                KeyboardRouterOutcome {
                    swallow: true,
                    events: Vec::new(),
                }
            }
        }
    }

    fn handle_action_mode(&mut self, input: KeyboardInput) -> KeyboardRouterOutcome {
        let Some(trigger) = RouterKeyName::from_action_key(input.virtual_key) else {
            return KeyboardRouterOutcome {
                swallow: input.virtual_key == VK_B,
                events: Vec::new(),
            };
        };

        match input.phase {
            KeyEventPhase::Down => {
                let repeat = !self.action_keys.insert(input.virtual_key);
                let events = if repeat {
                    Vec::new()
                } else {
                    vec![KeyboardClientEvent::KeySnapshot(KeySnapshotEvent {
                        kind: "key_snapshot",
                        trigger,
                        trigger_vk: input.virtual_key,
                        keys: vec![RouterKeyName::N, trigger],
                        repeat: false,
                    })]
                };
                KeyboardRouterOutcome {
                    swallow: true,
                    events,
                }
            }
            KeyEventPhase::Up => {
                self.action_keys.remove(&input.virtual_key);
                KeyboardRouterOutcome {
                    swallow: true,
                    events: Vec::new(),
                }
            }
        }
    }

    fn handle_assistant_leader(&mut self, phase: KeyEventPhase) -> KeyboardRouterOutcome {
        match phase {
            KeyEventPhase::Down => {
                self.assistant_leader_down = true;
                KeyboardRouterOutcome {
                    swallow: true,
                    events: Vec::new(),
                }
            }
            KeyEventPhase::Up => {
                self.assistant_leader_down = false;
                let modifiers = self.modifiers();
                let keys: Vec<_> = self.assistant_keys.iter().copied().collect();
                let events = keys
                    .into_iter()
                    .map(|virtual_key| {
                        KeyboardClientEvent::AssistantKey(AssistantKeyEvent {
                            kind: "assistant_key_event",
                            phase: SerializedKeyPhase::Up,
                            key: key_label(virtual_key),
                            virtual_key,
                            scan_code: None,
                            extended: false,
                            modifiers: modifiers.clone(),
                            repeat: false,
                        })
                    })
                    .collect();
                self.assistant_keys.clear();
                KeyboardRouterOutcome {
                    swallow: true,
                    events,
                }
            }
        }
    }

    fn handle_assistant_mode(&mut self, input: KeyboardInput) -> KeyboardRouterOutcome {
        let repeat = match input.phase {
            KeyEventPhase::Down => !self.assistant_keys.insert(input.virtual_key),
            KeyEventPhase::Up => {
                self.assistant_keys.remove(&input.virtual_key);
                false
            }
        };

        KeyboardRouterOutcome {
            swallow: true,
            events: vec![KeyboardClientEvent::AssistantKey(AssistantKeyEvent {
                kind: "assistant_key_event",
                phase: input.phase.into(),
                key: key_label(input.virtual_key),
                virtual_key: input.virtual_key,
                scan_code: Some(input.scan_code),
                extended: input.extended,
                modifiers: self.modifiers(),
                repeat,
            })],
        }
    }

    fn update_modifier(&mut self, virtual_key: u32, phase: KeyEventPhase) {
        let down = phase == KeyEventPhase::Down;
        match virtual_key {
            VK_CONTROL | VK_LCONTROL | VK_RCONTROL => self.ctrl_down = down,
            VK_MENU | VK_LMENU | VK_RMENU => self.alt_down = down,
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => self.shift_down = down,
            _ => {}
        }
    }

    fn modifiers(&self) -> Vec<RouterKeyName> {
        let mut modifiers = Vec::with_capacity(3);
        if self.ctrl_down {
            modifiers.push(RouterKeyName::Ctrl);
        }
        if self.alt_down {
            modifiers.push(RouterKeyName::Alt);
        }
        if self.shift_down {
            modifiers.push(RouterKeyName::Shift);
        }
        modifiers
    }
    fn assistant_mode_active(&self) -> bool {
        self.assistant_leader_down
    }
}

fn route_mouse_input(input: MouseInput, assistant_mode_active: bool) -> MouseRouterOutcome {
    if input.injected || !assistant_mode_active {
        return MouseRouterOutcome::default();
    }

    let event = KeyboardClientEvent::AssistantMouse(AssistantMouseEvent {
        kind: "assistant_mouse_event",
        event: match input.kind {
            MouseInputKind::Move => SerializedMouseEventKind::Move,
            MouseInputKind::Down => SerializedMouseEventKind::Down,
            MouseInputKind::Up => SerializedMouseEventKind::Up,
        },
        button: input.button,
        x: input.x,
        y: input.y,
    });

    MouseRouterOutcome {
        swallow: input.kind != MouseInputKind::Move,
        event: Some(event),
    }
}

fn key_label(virtual_key: u32) -> &'static str {
    match virtual_key {
        VK_BACK => "Backspace",
        VK_TAB => "Tab",
        VK_RETURN => "Enter",
        VK_ESCAPE => "Escape",
        VK_SPACE => "Space",
        VK_LEFT => "Left",
        VK_UP => "Up",
        VK_RIGHT => "Right",
        VK_DOWN => "Down",
        VK_LCONTROL | VK_RCONTROL | VK_CONTROL => "Ctrl",
        VK_LMENU | VK_RMENU | VK_MENU => "Alt",
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => "Shift",
        VK_NUMPAD0 => "Num0",
        VK_NUMPAD9 => "Num9",
        _ if (VK_0..=VK_9).contains(&virtual_key) => digit_key_label(virtual_key),
        _ if (VK_A..=VK_Z).contains(&virtual_key) => letter_key_label(virtual_key),
        _ => "Unknown",
    }
}

fn digit_key_label(virtual_key: u32) -> &'static str {
    match virtual_key {
        0x30 => "0",
        0x31 => "1",
        0x32 => "2",
        0x33 => "3",
        0x34 => "4",
        0x35 => "5",
        0x36 => "6",
        0x37 => "7",
        0x38 => "8",
        0x39 => "9",
        _ => "Unknown",
    }
}

fn letter_key_label(virtual_key: u32) -> &'static str {
    match virtual_key {
        0x41 => "A",
        0x42 => "B",
        0x43 => "C",
        0x44 => "D",
        0x45 => "E",
        0x46 => "F",
        0x47 => "G",
        0x48 => "H",
        0x49 => "I",
        0x4A => "J",
        0x4B => "K",
        0x4C => "L",
        0x4D => "M",
        0x4E => "N",
        0x4F => "O",
        0x50 => "P",
        0x51 => "Q",
        0x52 => "R",
        0x53 => "S",
        0x54 => "T",
        0x55 => "U",
        0x56 => "V",
        0x57 => "W",
        0x58 => "X",
        0x59 => "Y",
        0x5A => "Z",
        _ => "Unknown",
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ConfigError {
    HelpRequested,
    MissingValue(&'static str),
    InvalidDuration {
        flag: &'static str,
        value: String,
    },
    UnexpectedArgument(String),
    ConfigRead {
        path: PathBuf,
        error: String,
    },
    InvalidConfigLine {
        path: PathBuf,
        line_number: usize,
        line: String,
    },
    UnsupportedConfigKey(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HelpRequested => write!(formatter, "help requested"),
            Self::MissingValue(flag) => write!(formatter, "{flag} requires a value"),
            Self::InvalidDuration { flag, value } => {
                write!(
                    formatter,
                    "{flag} value {value:?} must be a positive integer"
                )
            }
            Self::UnexpectedArgument(argument) => {
                write!(formatter, "unexpected argument {argument:?}")
            }
            Self::ConfigRead { path, error } => {
                write!(formatter, "read config {} failed: {error}", path.display())
            }
            Self::InvalidConfigLine {
                path,
                line_number,
                line,
            } => write!(
                formatter,
                "invalid config line {}:{}: {line:?}; expected key=value",
                path.display(),
                line_number
            ),
            Self::UnsupportedConfigKey(key) => write!(formatter, "unsupported config key {key:?}"),
        }
    }
}

fn default_config() -> Config {
    Config {
        server_addr: DEFAULT_SERVER_ADDR.to_owned(),
        window_title: None,
        window_scan_interval: Duration::from_secs(DEFAULT_WINDOW_SCAN_INTERVAL_SECONDS),
        hp_interval: Duration::from_millis(DEFAULT_HP_INTERVAL_MS),
        log_file: PathBuf::from(DEFAULT_LOG_FILE),
        profile_dir: PathBuf::from(DEFAULT_PROFILE_DIR),
    }
}
fn parse_config<I, S>(args: I) -> Result<Config, ConfigError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let arguments: Vec<String> = args
        .into_iter()
        .map(|argument| argument.as_ref().to_owned())
        .collect();
    let mut config = default_config();

    if let Some(config_path) = config_path_from_args(&arguments)? {
        apply_config_file(&mut config, &config_path)?;
    } else {
        let default_path = PathBuf::from(DEFAULT_CONFIG_FILE);
        if default_path.is_file() {
            apply_config_file(&mut config, &default_path)?;
        }
    }

    let mut args = arguments.iter();

    while let Some(argument) = args.next() {
        let argument = argument.as_str();
        match argument {
            "-h" | "--help" => return Err(ConfigError::HelpRequested),
            "--config" => {
                let _ = required_value(&mut args, "--config")?;
            }
            _ if argument.starts_with("--config=") => {}
            "--server" => {
                config.server_addr = required_value(&mut args, "--server")?;
            }
            _ if argument.starts_with("--server=") => {
                config.server_addr = argument["--server=".len()..].to_owned();
            }
            "--window-title" => {
                config.window_title = Some(required_value(&mut args, "--window-title")?);
            }
            _ if argument.starts_with("--window-title=") => {
                config.window_title = Some(argument["--window-title=".len()..].to_owned());
            }
            "--window-scan-interval-seconds" => {
                let value = required_value(&mut args, "--window-scan-interval-seconds")?;
                config.window_scan_interval = Duration::from_secs(parse_positive_u64(
                    "--window-scan-interval-seconds",
                    &value,
                )?);
            }
            _ if argument.starts_with("--window-scan-interval-seconds=") => {
                let value = &argument["--window-scan-interval-seconds=".len()..];
                config.window_scan_interval = Duration::from_secs(parse_positive_u64(
                    "--window-scan-interval-seconds",
                    value,
                )?);
            }
            "--hp-interval-ms" => {
                let value = required_value(&mut args, "--hp-interval-ms")?;
                config.hp_interval =
                    Duration::from_millis(parse_positive_u64("--hp-interval-ms", &value)?);
            }
            _ if argument.starts_with("--hp-interval-ms=") => {
                let value = &argument["--hp-interval-ms=".len()..];
                config.hp_interval =
                    Duration::from_millis(parse_positive_u64("--hp-interval-ms", value)?);
            }
            "--log-file" => {
                config.log_file = PathBuf::from(required_value(&mut args, "--log-file")?);
            }
            _ if argument.starts_with("--log-file=") => {
                config.log_file = PathBuf::from(&argument["--log-file=".len()..]);
            }
            "--profile-dir" => {
                config.profile_dir = PathBuf::from(required_value(&mut args, "--profile-dir")?);
            }
            _ if argument.starts_with("--profile-dir=") => {
                config.profile_dir = PathBuf::from(&argument["--profile-dir=".len()..]);
            }
            _ => return Err(ConfigError::UnexpectedArgument(argument.to_owned())),
        }
    }

    Ok(config)
}

fn config_path_from_args(arguments: &[String]) -> Result<Option<PathBuf>, ConfigError> {
    let mut index = 0;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        if argument == "--config" {
            let Some(value) = arguments.get(index + 1) else {
                return Err(ConfigError::MissingValue("--config"));
            };
            return Ok(Some(PathBuf::from(value)));
        }
        if let Some(value) = argument.strip_prefix("--config=") {
            return Ok(Some(PathBuf::from(value)));
        }
        index += 1;
    }
    Ok(None)
}

fn apply_config_file(config: &mut Config, path: &Path) -> Result<(), ConfigError> {
    let content = fs::read_to_string(path).map_err(|error| ConfigError::ConfigRead {
        path: path.to_path_buf(),
        error: error.to_string(),
    })?;

    for (line_index, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            return Err(ConfigError::InvalidConfigLine {
                path: path.to_path_buf(),
                line_number: line_index + 1,
                line: raw_line.to_owned(),
            });
        };
        apply_config_value(config, raw_key.trim(), raw_value.trim())?;
    }

    Ok(())
}

fn apply_config_value(config: &mut Config, key: &str, value: &str) -> Result<(), ConfigError> {
    match key {
        "server" | "server_addr" => config.server_addr = value.to_owned(),
        "window_title" | "window-title" => {
            config.window_title = (!value.is_empty()).then(|| value.to_owned());
        }
        "window_scan_interval_seconds" | "window-scan-interval-seconds" => {
            config.window_scan_interval =
                Duration::from_secs(parse_positive_u64("window_scan_interval_seconds", value)?);
        }
        "hp_interval_ms" | "hp-interval-ms" => {
            config.hp_interval =
                Duration::from_millis(parse_positive_u64("hp_interval_ms", value)?);
        }
        "log_file" | "log-file" => config.log_file = PathBuf::from(value),
        "profile_dir" | "profile-dir" => config.profile_dir = PathBuf::from(value),
        _ => return Err(ConfigError::UnsupportedConfigKey(key.to_owned())),
    }

    Ok(())
}

fn required_value<I, S>(args: &mut I, flag: &'static str) -> Result<String, ConfigError>
where
    I: Iterator<Item = S>,
    S: AsRef<str>,
{
    let Some(value) = args.next() else {
        return Err(ConfigError::MissingValue(flag));
    };
    let value = value.as_ref();
    if value.is_empty() {
        return Err(ConfigError::MissingValue(flag));
    }
    Ok(value.to_owned())
}

fn parse_positive_u64(flag: &'static str, value: &str) -> Result<u64, ConfigError> {
    match value.parse::<u64>() {
        Ok(parsed) if parsed > 0 => Ok(parsed),
        _ => Err(ConfigError::InvalidDuration {
            flag,
            value: value.to_owned(),
        }),
    }
}


struct Logger {
    file: Mutex<File>,
}

impl Logger {
    fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!("create log directory {} failed: {error}", parent.display())
            })?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|error| format!("open log file {} failed: {error}", path.display()))?;
        Ok(Self {
            file: Mutex::new(file),
        })
    }

    fn info(&self, message: &str) {
        println!("{message}");
        self.write_file_line("INFO", message);
    }

    fn error(&self, message: &str) {
        eprintln!("{message}");
        self.write_file_line("ERROR", message);
    }

    fn write_file_line(&self, level: &str, message: &str) {
        let Ok(mut file) = self.file.lock() else {
            return;
        };
        let _ = writeln!(file, "{} {level} {message}", timestamp());
        let _ = file.flush();
    }
}

fn timestamp() -> String {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => format!("{}.{:03}", duration.as_secs(), duration.subsec_millis()),
        Err(_) => "0.000".to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PortraitTarget {
    First,
    Second,
}

impl PortraitTarget {
    fn command_suffix(self) -> &'static str {
        match self {
            Self::First => "player",
            Self::Second => "player_2",
        }
    }

    fn reference_click(self) -> ReferenceClick {
        match self {
            Self::First => ReferenceClick::FirstCharacterPortrait,
            Self::Second => ReferenceClick::SecondCharacterPortrait,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HpBarRegion {
    target: PortraitTarget,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    sample: Option<HpBarSample>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HpBarSample {
    row: i32,
    red: u8,
    green: u8,
    blue: u8,
    tolerance: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RgbPixel {
    red: u8,
    green: u8,
    blue: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HpBarReading {
    hp_percent: f32,
    confidence: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum HpBarAnalysis {
    Known(HpBarReading),
    Unknown {
        reason: &'static str,
        confidence: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReferenceClick {
    FollowAction,
    FirstCharacterPortrait,
    SecondCharacterPortrait,
}

impl ReferenceClick {
    fn reference_point(self) -> (i32, i32) {
        match self {
            Self::FollowAction => (FOLLOW_ACTION_X, FOLLOW_ACTION_Y),
            Self::FirstCharacterPortrait => {
                (FIRST_CHARACTER_PORTRAIT_X, FIRST_CHARACTER_PORTRAIT_Y)
            }
            Self::SecondCharacterPortrait => {
                (SECOND_CHARACTER_PORTRAIT_X, SECOND_CHARACTER_PORTRAIT_Y)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyPressJob {
    virtual_key: u8,
    scan_code: u8,
}

impl KeyPressJob {
    const fn new(virtual_key: u8) -> Self {
        Self {
            virtual_key,
            scan_code: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionStep {
    KeyPress(KeyPressJob),
    Click(ReferenceClick),
    ClickCenter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameAction {
    CastFirstSpellOnPortrait(PortraitTarget),
    CastSecondSpellOnPortrait(PortraitTarget),
    CastSpellOnPortrait { target: PortraitTarget, hotkey: u8 },
    FollowPortrait(PortraitTarget),
    ClickCenter,
}

impl GameAction {
    fn command(self) -> &'static str {
        match self {
            Self::CastFirstSpellOnPortrait(PortraitTarget::First) => "cast_first_spell_on_player",
            Self::CastFirstSpellOnPortrait(PortraitTarget::Second) => {
                "cast_first_spell_on_player_2"
            }
            Self::CastSecondSpellOnPortrait(PortraitTarget::First) => "cast_second_spell_on_player",
            Self::CastSecondSpellOnPortrait(PortraitTarget::Second) => {
                "cast_second_spell_on_player_2"
            }
            Self::CastSpellOnPortrait {
                target: PortraitTarget::First,
                ..
            } => "cast_spell_on_player",
            Self::CastSpellOnPortrait {
                target: PortraitTarget::Second,
                ..
            } => "cast_spell_on_player_2",
            Self::FollowPortrait(PortraitTarget::First) => "follow_player",
            Self::FollowPortrait(PortraitTarget::Second) => "follow_player_2",
            Self::ClickCenter => "click_center",
        }
    }

    fn static_sequence(self) -> Option<&'static [ActionStep]> {
        match self {
            Self::CastFirstSpellOnPortrait(PortraitTarget::First) => {
                Some(CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE)
            }
            Self::CastFirstSpellOnPortrait(PortraitTarget::Second) => {
                Some(CAST_FIRST_SPELL_ON_SECOND_PORTRAIT_SEQUENCE)
            }
            Self::CastSecondSpellOnPortrait(PortraitTarget::First) => {
                Some(CAST_SECOND_SPELL_ON_FIRST_PORTRAIT_SEQUENCE)
            }
            Self::CastSecondSpellOnPortrait(PortraitTarget::Second) => {
                Some(CAST_SECOND_SPELL_ON_SECOND_PORTRAIT_SEQUENCE)
            }
            Self::CastSpellOnPortrait { .. } => None,
            Self::FollowPortrait(PortraitTarget::First) => Some(FOLLOW_FIRST_PORTRAIT_SEQUENCE),
            Self::FollowPortrait(PortraitTarget::Second) => Some(FOLLOW_SECOND_PORTRAIT_SEQUENCE),
            Self::ClickCenter => Some(CLICK_CENTER_SEQUENCE),
        }
    }
}

const CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(FIRST_SPELL_HOTKEY)),
    ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
];
const CAST_FIRST_SPELL_ON_SECOND_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(FIRST_SPELL_HOTKEY)),
    ActionStep::Click(ReferenceClick::SecondCharacterPortrait),
];
const CAST_SECOND_SPELL_ON_FIRST_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(SECOND_SPELL_HOTKEY)),
    ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
];
const CAST_SECOND_SPELL_ON_SECOND_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(SECOND_SPELL_HOTKEY)),
    ActionStep::Click(ReferenceClick::SecondCharacterPortrait),
];
const FOLLOW_FIRST_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::Click(ReferenceClick::FollowAction),
    ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
];
const FOLLOW_SECOND_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::Click(ReferenceClick::FollowAction),
    ActionStep::Click(ReferenceClick::SecondCharacterPortrait),
];
const CLICK_CENTER_SEQUENCE: &[ActionStep] = &[ActionStep::ClickCenter];

fn spell_action_sequence(target: PortraitTarget, hotkey: u8) -> [ActionStep; 2] {
    [
        ActionStep::KeyPress(KeyPressJob::new(hotkey)),
        ActionStep::Click(target.reference_click()),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GameLayout {
    name: String,
    width: i32,
    height: i32,
    hp_regions: [HpBarRegion; 2],
    mp_regions: [HpBarRegion; 2],
}

fn builtin_layouts() -> Vec<GameLayout> {
    vec![
        GameLayout {
            name: "evil-islands-1024x768".to_owned(),
            width: 1024,
            height: 768,
            hp_regions: [
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 494,
                    y: 752,
                    width: 15,
                    height: 4,
                    sample: Some(HpBarSample {
                        row: 3,
                        red: 0,
                        green: 131,
                        blue: 0,
                        tolerance: 24,
                    }),
                },
                HpBarRegion {
                    target: PortraitTarget::Second,
                    x: 519,
                    y: 752,
                    width: 15,
                    height: 4,
                    sample: Some(HpBarSample {
                        row: 3,
                        red: 0,
                        green: 131,
                        blue: 0,
                        tolerance: 24,
                    }),
                },
            ],
            mp_regions: [
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 470,
                    y: 758,
                    width: 17,
                    height: 4,
                    sample: None,
                },
                HpBarRegion {
                    target: PortraitTarget::Second,
                    x: 512,
                    y: 758,
                    width: 22,
                    height: 4,
                    sample: None,
                },
            ],
        },
        GameLayout {
            name: "evil-islands-1920x1080".to_owned(),
            width: 1920,
            height: 1080,
            hp_regions: [
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 853,
                    y: 1058,
                    width: 120,
                    height: 6,
                    sample: None,
                },
                HpBarRegion {
                    target: PortraitTarget::Second,
                    x: 988,
                    y: 1058,
                    width: 81,
                    height: 6,
                    sample: None,
                },
            ],
            mp_regions: [
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 853,
                    y: 1066,
                    width: 120,
                    height: 10,
                    sample: None,
                },
                HpBarRegion {
                    target: PortraitTarget::Second,
                    x: 988,
                    y: 1066,
                    width: 81,
                    height: 10,
                    sample: None,
                },
            ],
        },
    ]
}

fn layout_for_client_size(layouts: &[GameLayout], width: i32, height: i32) -> Option<&GameLayout> {
    layouts
        .iter()
        .find(|layout| layout.width == width && layout.height == height)
}

fn describe_layout(layout: &GameLayout) -> String {
    let describe_region = |region: &HpBarRegion| match region.sample {
        Some(sample) => format!(
            "{:?}:x={} y={} w={} h={} sample=row{} rgb({},{},{}) tol={}",
            region.target,
            region.x,
            region.y,
            region.width,
            region.height,
            sample.row,
            sample.red,
            sample.green,
            sample.blue,
            sample.tolerance
        ),
        None => format!(
            "{:?}:x={} y={} w={} h={} sample=auto",
            region.target, region.x, region.y, region.width, region.height
        ),
    };
    format!(
        "layout {} {}x{} hp=[{}; {}] mp=[{}; {}]",
        layout.name,
        layout.width,
        layout.height,
        describe_region(&layout.hp_regions[0]),
        describe_region(&layout.hp_regions[1]),
        describe_region(&layout.mp_regions[0]),
        describe_region(&layout.mp_regions[1])
    )
}

fn expected_layouts_text(layouts: &[GameLayout]) -> String {
    let mut text = String::new();
    for layout in layouts {
        if !text.is_empty() {
            text.push_str(" or ");
        }
        text.push_str(&format!("{}x{}", layout.width, layout.height));
    }
    text
}

#[derive(Debug, Deserialize)]
struct ProfileToml {
    screen: ProfileScreen,
    players: ProfilePlayers,
}

#[derive(Debug, Deserialize)]
struct ProfileScreen {
    width: i32,
    height: i32,
    layout: String,
}

#[derive(Debug, Deserialize)]
struct ProfilePlayers {
    player_1: ProfilePlayer,
    player_2: ProfilePlayer,
}

#[derive(Debug, Deserialize)]
struct ProfilePlayer {
    hp_bar: ProfileRect,
    secondary_bar: ProfileRect,
}

#[derive(Debug, Deserialize)]
struct ProfileRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    sample_row: Option<i32>,
    sample_red: Option<u8>,
    sample_green: Option<u8>,
    sample_blue: Option<u8>,
    sample_tolerance: Option<u8>,
}

fn layout_from_profile_toml(input: &str) -> Result<GameLayout, String> {
    let profile: ProfileToml =
        toml::from_str(input).map_err(|error| format!("parse profile TOML failed: {error}"))?;
    if profile.screen.layout.trim().is_empty() {
        return Err("profile screen.layout is empty".to_owned());
    }
    if profile.screen.width <= 0 || profile.screen.height <= 0 {
        return Err(format!(
            "profile {} has invalid screen size {}x{}",
            profile.screen.layout, profile.screen.width, profile.screen.height
        ));
    }

    let player_1_hp = hp_region_from_profile(PortraitTarget::First, profile.players.player_1.hp_bar)?;
    let player_2_hp =
        hp_region_from_profile(PortraitTarget::Second, profile.players.player_2.hp_bar)?;
    let player_1_mp =
        hp_region_from_profile(PortraitTarget::First, profile.players.player_1.secondary_bar)?;
    let player_2_mp =
        hp_region_from_profile(PortraitTarget::Second, profile.players.player_2.secondary_bar)?;
    Ok(GameLayout {
        name: profile.screen.layout,
        width: profile.screen.width,
        height: profile.screen.height,
        hp_regions: [player_1_hp, player_2_hp],
        mp_regions: [player_1_mp, player_2_mp],
    })
}

fn hp_region_from_profile(
    target: PortraitTarget,
    rect: ProfileRect,
) -> Result<HpBarRegion, String> {
    if rect.w <= 0 || rect.h <= 0 {
        return Err(format!(
            "profile {:?} HP bar has invalid size {}x{}",
            target, rect.w, rect.h
        ));
    }
    let sample = match (
        rect.sample_row,
        rect.sample_red,
        rect.sample_green,
        rect.sample_blue,
    ) {
        (Some(row), Some(red), Some(green), Some(blue)) => Some(HpBarSample {
            row,
            red,
            green,
            blue,
            tolerance: rect.sample_tolerance.unwrap_or(24),
        }),
        (None, None, None, None) => None,
        _ => {
            return Err(format!(
                "profile {:?} HP bar sample requires sample_row/sample_red/sample_green/sample_blue together",
                target
            ));
        }
    };
    Ok(HpBarRegion {
        target,
        x: rect.x,
        y: rect.y,
        width: rect.w,
        height: rect.h,
        sample,
    })
}

fn load_layouts_from_profile_dir(profile_dir: &Path) -> Result<Vec<GameLayout>, String> {
    let entries = match fs::read_dir(profile_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(builtin_layouts()),
        Err(error) => {
            return Err(format!(
                "read profile directory {} failed: {error}",
                profile_dir.display()
            ));
        }
    };

    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "read profile directory entry {} failed: {error}",
                profile_dir.display()
            )
        })?;
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) == Some("toml") {
            paths.push(path);
        }
    }
    paths.sort();

    let mut layouts = Vec::new();
    for path in paths {
        let input = fs::read_to_string(&path)
            .map_err(|error| format!("read profile {} failed: {error}", path.display()))?;
        let layout = layout_from_profile_toml(&input)
            .map_err(|error| format!("load profile {} failed: {error}", path.display()))?;
        layouts.push(layout);
    }

    if layouts.is_empty() {
        Ok(builtin_layouts())
    } else {
        Ok(layouts)
    }
}

fn is_hp_green_pixel(pixel: RgbPixel) -> bool {
    let green = pixel.green as u16;
    green >= 80
        && green.saturating_mul(4) >= (pixel.red as u16).saturating_mul(5)
        && green.saturating_mul(4) >= (pixel.blue as u16).saturating_mul(5)
}

fn is_mp_blue_pixel(pixel: RgbPixel) -> bool {
    let blue = pixel.blue as u16;
    blue >= 80
        && blue.saturating_mul(4) >= (pixel.red as u16).saturating_mul(5)
        && blue.saturating_mul(4) >= (pixel.green as u16).saturating_mul(5)
}

fn pixel_matches_sample(pixel: RgbPixel, sample: HpBarSample) -> bool {
    pixel.red.abs_diff(sample.red) <= sample.tolerance
        && pixel.green.abs_diff(sample.green) <= sample.tolerance
        && pixel.blue.abs_diff(sample.blue) <= sample.tolerance
}

fn analyze_hp_bar_by_sample_row(
    width: usize,
    height: usize,
    pixels: &[RgbPixel],
    sample: HpBarSample,
) -> HpBarAnalysis {
    if sample.row < 0 || sample.row as usize >= height {
        return HpBarAnalysis::Unknown {
            reason: "invalid_sample_row",
            confidence: 0.0,
        };
    }

    let row = sample.row as usize;
    let mut leading_fill_columns = 0usize;
    for x in 0..width {
        let pixel = pixels[row * width + x];
        if pixel_matches_sample(pixel, sample) {
            leading_fill_columns += 1;
        } else {
            break;
        }
    }

    if leading_fill_columns == 0 {
        return HpBarAnalysis::Unknown {
            reason: "sample_row_fill_not_found",
            confidence: 0.0,
        };
    }

    HpBarAnalysis::Known(HpBarReading {
        hp_percent: (leading_fill_columns as f32 * 100.0) / width as f32,
        confidence: 1.0,
    })
}

fn analyze_colored_bar_pixels(
    region: HpBarRegion,
    pixels: &[RgbPixel],
    is_filled_pixel: fn(RgbPixel) -> bool,
    no_fill_reason: &'static str,
    low_confidence_reason: &'static str,
) -> HpBarAnalysis {
    let width = region.width as usize;
    let height = region.height as usize;
    if width == 0 || height == 0 || pixels.len() != width.saturating_mul(height) {
        return HpBarAnalysis::Unknown {
            reason: "invalid_sample_dimensions",
            confidence: 0.0,
        };
    }

    if let Some(sample) = region.sample {
        return analyze_hp_bar_by_sample_row(width, height, pixels, sample);
    }

    let mut filled_columns = 0usize;
    let mut leading_filled_columns = 0usize;
    let mut in_leading_fill = true;
    let mut filled_pixels_in_leading_fill = 0usize;

    for x in 0..width {
        let mut column_fill = 0usize;
        for y in 0..height {
            let pixel = pixels[y * width + x];
            if is_filled_pixel(pixel) {
                column_fill += 1;
            }
        }

        let filled = column_fill.saturating_mul(2) >= height;
        if filled {
            filled_columns += 1;
        }
        if in_leading_fill && filled {
            leading_filled_columns += 1;
            filled_pixels_in_leading_fill += column_fill;
        } else {
            in_leading_fill = false;
        }
    }

    if filled_columns == 0 {
        return HpBarAnalysis::Unknown {
            reason: no_fill_reason,
            confidence: 0.0,
        };
    }

    let fill_confidence = if leading_filled_columns == 0 {
        0.0
    } else {
        filled_pixels_in_leading_fill as f32 / (leading_filled_columns * height) as f32
    };
    if fill_confidence < HP_MIN_CONFIDENCE {
        return HpBarAnalysis::Unknown {
            reason: low_confidence_reason,
            confidence: fill_confidence,
        };
    }

    HpBarAnalysis::Known(HpBarReading {
        hp_percent: (leading_filled_columns as f32 * 100.0) / width as f32,
        confidence: fill_confidence,
    })
}

fn analyze_hp_bar_pixels(region: HpBarRegion, pixels: &[RgbPixel]) -> HpBarAnalysis {
    analyze_colored_bar_pixels(
        region,
        pixels,
        is_hp_green_pixel,
        "no_green_hp_fill",
        "low_green_fill_confidence",
    )
}

fn analyze_mp_bar_pixels(region: HpBarRegion, pixels: &[RgbPixel]) -> HpBarAnalysis {
    analyze_colored_bar_pixels(
        region,
        pixels,
        is_mp_blue_pixel,
        "no_blue_mp_fill",
        "low_blue_fill_confidence",
    )
}

fn is_player_marker_yellow_pixel(pixel: RgbPixel) -> bool {
    let red = pixel.red as u16;
    let green = pixel.green as u16;
    let blue = pixel.blue as u16;
    red >= 180
        && green >= 170
        && blue <= 140
        && red.abs_diff(green) <= 70
        && red >= blue.saturating_add(60)
        && green >= blue.saturating_add(60)
}

fn analyze_player_marker_pixels(
    width: usize,
    height: usize,
    pixels: &[RgbPixel],
) -> PlayerMarkerAnalysis {
    if width == 0 || height == 0 || pixels.len() != width.saturating_mul(height) {
        return PlayerMarkerAnalysis::Unknown {
            reason: "invalid_sample_dimensions",
        };
    }

    let center_x = width as f32 / 2.0;
    let center_y = height as f32 / 2.0;
    let max_dx = center_x.max(width as f32 - center_x).max(1.0);
    let max_dy = center_y.max(height as f32 - center_y).max(1.0);
    let max_radius = (max_dx * max_dx + max_dy * max_dy).sqrt().max(1.0);
    let mut visited = vec![false; pixels.len()];
    let mut queue = Vec::<usize>::new();
    let mut best: Option<(f32, PlayerMarkerReading)> = None;

    for start in 0..pixels.len() {
        if visited[start] || !is_player_marker_yellow_pixel(pixels[start]) {
            continue;
        }
        visited[start] = true;
        queue.clear();
        queue.push(start);

        let mut cluster_pixels = 0usize;
        let mut sum_x = 0f32;
        let mut sum_y = 0f32;
        let mut min_x = width;
        let mut max_x = 0usize;
        let mut min_y = height;
        let mut max_y = 0usize;

        while let Some(index) = queue.pop() {
            cluster_pixels += 1;
            let x = index % width;
            let y = index / width;
            sum_x += x as f32 + 0.5;
            sum_y += y as f32 + 0.5;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);

            let x_start = x.saturating_sub(1);
            let x_end = (x + 1).min(width - 1);
            let y_start = y.saturating_sub(1);
            let y_end = (y + 1).min(height - 1);
            for next_y in y_start..=y_end {
                for next_x in x_start..=x_end {
                    let next_index = next_y * width + next_x;
                    if visited[next_index] || !is_player_marker_yellow_pixel(pixels[next_index]) {
                        continue;
                    }
                    visited[next_index] = true;
                    queue.push(next_index);
                }
            }
        }

        let cluster_width = max_x.saturating_sub(min_x) + 1;
        let cluster_height = max_y.saturating_sub(min_y) + 1;
        let cluster_area = cluster_width.saturating_mul(cluster_height).max(1);
        let cluster_density = cluster_pixels as f32 / cluster_area as f32;
        if !(PLAYER_MARKER_MIN_CLUSTER_PIXELS..=PLAYER_MARKER_MAX_CLUSTER_PIXELS)
            .contains(&cluster_pixels)
            || cluster_width < PLAYER_MARKER_MIN_CLUSTER_WIDTH
            || cluster_height < PLAYER_MARKER_MIN_CLUSTER_HEIGHT
            || cluster_width > PLAYER_MARKER_MAX_CLUSTER_WIDTH
            || cluster_height > PLAYER_MARKER_MAX_CLUSTER_HEIGHT
            || cluster_density < PLAYER_MARKER_MIN_CLUSTER_DENSITY
        {
            continue;
        }

        let centroid_x = sum_x / cluster_pixels as f32;
        let centroid_y = sum_y / cluster_pixels as f32;
        let delta_x = centroid_x - center_x;
        let delta_y = centroid_y - center_y;
        let distance_sq = delta_x * delta_x + delta_y * delta_y;
        let reading = PlayerMarkerReading {
            normalized_radius: distance_sq.sqrt() / max_radius,
            offset_x: delta_x / max_dx,
            offset_y: delta_y / max_dy,
        };

        match best {
            Some((best_distance_sq, _)) if distance_sq >= best_distance_sq => {}
            _ => best = Some((distance_sq, reading)),
        }
    }

    match best {
        Some((_, reading)) => PlayerMarkerAnalysis::Known(reading),
        None => PlayerMarkerAnalysis::Unknown {
            reason: "marker_not_found",
        },
    }
}

fn parse_generic_spell_action(trimmed: &str) -> Option<Result<GameAction, String>> {
    let lower = trimmed.to_ascii_lowercase();
    let (prefix_len, target) = if lower.starts_with("cast_spell_on_player_2") {
        ("cast_spell_on_player_2".len(), PortraitTarget::Second)
    } else if lower.starts_with("cast_spell_on_player") {
        ("cast_spell_on_player".len(), PortraitTarget::First)
    } else {
        return None;
    };

    let args = trimmed[prefix_len..].trim();
    let Some(hotkey_raw) = args.strip_prefix("hotkey=") else {
        return Some(Err(
            "generic spell action usage: cast_spell_on_player[_2] hotkey=<1|2|3|4>".to_owned(),
        ));
    };
    let hotkey_raw = hotkey_raw.trim();
    if hotkey_raw.len() != 1 {
        return Some(Err(format!(
            "unsupported spell hotkey {hotkey_raw:?}; expected 1, 2, 3, or 4"
        )));
    }
    let hotkey = hotkey_raw.as_bytes()[0];
    if !(b'1'..=b'4').contains(&hotkey) {
        return Some(Err(format!(
            "unsupported spell hotkey {hotkey_raw:?}; expected 1, 2, 3, or 4"
        )));
    }
    Some(Ok(GameAction::CastSpellOnPortrait { target, hotkey }))
}

fn parse_game_action(trimmed: &str) -> Option<Result<GameAction, String>> {
    if let Some(generic) = parse_generic_spell_action(trimmed) {
        return Some(generic);
    }

    if trimmed.eq_ignore_ascii_case("cast_first_spell_on_player")
        || trimmed.eq_ignore_ascii_case("cast first spell on player")
        || trimmed.eq_ignore_ascii_case("use 4th spell slot on character")
        || trimmed.eq_ignore_ascii_case("use_4th_spell_slot_on_character")
        || trimmed.eq_ignore_ascii_case("use 4th spell on character")
        || trimmed.eq_ignore_ascii_case("use_4th_spell_on_character")
    {
        Some(Ok(GameAction::CastFirstSpellOnPortrait(
            PortraitTarget::First,
        )))
    } else if trimmed.eq_ignore_ascii_case("cast_first_spell_on_player_2")
        || trimmed.eq_ignore_ascii_case("cast first spell on player 2")
    {
        Some(Ok(GameAction::CastFirstSpellOnPortrait(
            PortraitTarget::Second,
        )))
    } else if trimmed.eq_ignore_ascii_case("cast_second_spell_on_player")
        || trimmed.eq_ignore_ascii_case("cast second spell on player")
    {
        Some(Ok(GameAction::CastSecondSpellOnPortrait(
            PortraitTarget::First,
        )))
    } else if trimmed.eq_ignore_ascii_case("cast_second_spell_on_player_2")
        || trimmed.eq_ignore_ascii_case("cast second spell on player 2")
    {
        Some(Ok(GameAction::CastSecondSpellOnPortrait(
            PortraitTarget::Second,
        )))
    } else if trimmed.eq_ignore_ascii_case("follow_player")
        || trimmed.eq_ignore_ascii_case("follow player")
    {
        Some(Ok(GameAction::FollowPortrait(PortraitTarget::First)))
    } else if trimmed.eq_ignore_ascii_case("follow_player_2")
        || trimmed.eq_ignore_ascii_case("follow player 2")
    {
        Some(Ok(GameAction::FollowPortrait(PortraitTarget::Second)))
    } else if trimmed.eq_ignore_ascii_case("click_center")
        || trimmed.eq_ignore_ascii_case("click center")
    {
        Some(Ok(GameAction::ClickCenter))
    } else {
        None
    }
}

#[derive(Debug, Deserialize)]
struct SendStringCommand {
    #[serde(rename = "type")]
    kind: String,
    text: String,
}

#[derive(Debug, Deserialize)]
struct GuiAssistantKeyCommand {
    #[serde(rename = "type")]
    kind: String,
    phase: SerializedKeyPhase,
    virtual_key: u32,
    scan_code: Option<u32>,
    #[serde(default)]
    extended: bool,
}
#[derive(Debug, Deserialize)]
struct GuiAssistantMouseCommand {
    #[serde(rename = "type")]
    kind: String,
    event: SerializedMouseEventKind,
    button: Option<MouseButton>,
    x: i32,
    y: i32,
}

#[derive(Debug, Serialize)]
struct HelloEvent<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    client: &'a str,
    version: &'a str,
    pid: u32,
}

#[derive(Debug, Serialize)]
struct LogEvent<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
}

#[derive(Debug, Serialize, PartialEq)]
struct HpStatusEvent {
    #[serde(rename = "type")]
    kind: &'static str,
    layout: String,
    players: [HpPlayerStatus; 2],
}

#[derive(Debug, Serialize, PartialEq)]
struct PlayerMarkerEvent {
    #[serde(rename = "type")]
    kind: &'static str,
    layout: String,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    normalized_radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_y: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TelemetryBarStatus {
    status: &'static str,
    percent: Option<f32>,
    confidence: Option<f32>,
    reason: Option<&'static str>,
}

impl TelemetryBarStatus {
    fn known(reading: HpBarReading) -> Self {
        Self {
            status: "known",
            percent: Some(reading.hp_percent),
            confidence: Some(reading.confidence),
            reason: None,
        }
    }

    fn unknown(status: &'static str, reason: &'static str) -> Self {
        Self {
            status,
            percent: None,
            confidence: None,
            reason: Some(reason),
        }
    }

    fn unknown_with_confidence(reason: &'static str, confidence: f32) -> Self {
        Self {
            status: "unknown",
            percent: None,
            confidence: Some(confidence),
            reason: Some(reason),
        }
    }

    fn from_analysis(analysis: HpBarAnalysis) -> Self {
        match analysis {
            HpBarAnalysis::Known(reading) => Self::known(reading),
            HpBarAnalysis::Unknown { reason, confidence } => {
                Self::unknown_with_confidence(reason, confidence)
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
struct HpPlayerStatus {
    target: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    hp_percent: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    confidence: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mp_status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mp_percent: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mp_confidence: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mp_reason: Option<&'static str>,
}

impl HpPlayerStatus {
    fn from_bars(target: PortraitTarget, hp: TelemetryBarStatus, mp: TelemetryBarStatus) -> Self {
        Self {
            target: target.command_suffix(),
            status: hp.status,
            hp_percent: hp.percent,
            confidence: hp.confidence,
            reason: hp.reason,
            mp_status: Some(mp.status),
            mp_percent: mp.percent,
            mp_confidence: mp.confidence,
            mp_reason: mp.reason,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PlayerMarkerReading {
    normalized_radius: f32,
    offset_x: f32,
    offset_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PlayerMarkerAnalysis {
    Known(PlayerMarkerReading),
    Unknown { reason: &'static str },
}

fn unsupported_hp_event(reason: &'static str) -> HpStatusEvent {
    let hp = TelemetryBarStatus::unknown("unsupported_resolution", reason);
    let mp = TelemetryBarStatus::unknown("unsupported_resolution", reason);
    HpStatusEvent {
        kind: "hp_status",
        layout: "unsupported".to_owned(),
        players: [
            HpPlayerStatus::from_bars(PortraitTarget::First, hp, mp),
            HpPlayerStatus::from_bars(PortraitTarget::Second, hp, mp),
        ],
    }
}

fn unsupported_player_marker_event(reason: &'static str) -> PlayerMarkerEvent {
    PlayerMarkerEvent {
        kind: "player_marker",
        layout: "unsupported".to_owned(),
        status: "unsupported_resolution",
        normalized_radius: None,
        offset_x: None,
        offset_y: None,
        reason: Some(reason),
    }
}

fn title_leaf(title: &str) -> &str {
    title
        .rsplit(|character| matches!(character, '\\' | '/' | ':'))
        .next()
        .unwrap_or(title)
}

fn title_leaf_contains_case_insensitive(title: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    title_leaf(title)
        .to_lowercase()
        .contains(&needle.to_lowercase())
}

fn fallback_title_matches(title: &str) -> bool {
    title_leaf_contains_case_insensitive(title, "evil islands")
}

fn client_size_requires_retry(width: i32, height: i32) -> bool {
    width <= 0 || height <= 0
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WindowInfo<T> {
    handle: T,
    title: String,
    visible: bool,
}

fn select_window<T: Copy>(
    windows: &[WindowInfo<T>],
    configured_title: Option<&str>,
) -> Option<WindowInfo<T>> {
    if let Some(configured_title) = configured_title {
        if let Some(window) = windows.iter().find(|window| {
            window.visible && title_leaf_contains_case_insensitive(&window.title, configured_title)
        }) {
            return Some(window.clone());
        }
    }

    windows
        .iter()
        .find(|window| window.visible && fallback_title_matches(&window.title))
        .cloned()
}

fn should_scan_window(now: Duration, last_scan: Option<Duration>, interval: Duration) -> bool {
    match last_scan {
        Some(last_scan) => now.saturating_sub(last_scan) >= interval,
        None => true,
    }
}

fn scale_reference_coordinate(coordinate: i32, current_size: i32, reference_size: i32) -> i32 {
    (((coordinate as i64 * current_size as i64) + (reference_size as i64 / 2))
        / reference_size as i64) as i32
}

fn scale_reference_point(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
    (
        scale_reference_coordinate(x, width, REFERENCE_CLIENT_WIDTH),
        scale_reference_coordinate(y, height, REFERENCE_CLIENT_HEIGHT),
    )
}

fn scaled_reference_point(target: ReferenceClick, width: i32, height: i32) -> (i32, i32) {
    let (reference_x, reference_y) = target.reference_point();
    scale_reference_point(reference_x, reference_y, width, height)
}

fn print_usage(program: &str) {
    eprintln!(
        "usage: {program} [--server <host:port>] [--window-title <substring>] [--window-scan-interval-seconds <seconds>] [--hp-interval-ms <ms>] [--log-file <path>] [--profile-dir <path>]"
    );
    eprintln!(
        "defaults: --server {DEFAULT_SERVER_ADDR} --window-scan-interval-seconds {DEFAULT_WINDOW_SCAN_INTERVAL_SECONDS} --hp-interval-ms {DEFAULT_HP_INTERVAL_MS} --log-file {DEFAULT_LOG_FILE} --profile-dir {DEFAULT_PROFILE_DIR}"
    );
}

fn main() {
    let mut args = env::args();
    let program = args.next().unwrap_or_else(|| "ai-probe-agent".to_owned());
    let config = match parse_config(args) {
        Ok(config) => config,
        Err(ConfigError::HelpRequested) => {
            print_usage(&program);
            return;
        }
        Err(error) => {
            eprintln!("error: {error}");
            print_usage(&program);
            std::process::exit(2);
        }
    };

    let logger = match Logger::open(&config.log_file) {
        Ok(logger) => Arc::new(logger),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };
    logger.info(&format!(
        "ai-probe-agent starting server={} window_title={} window_scan_interval={}s hp_interval={}ms log_file={} profile_dir={}",
        config.server_addr,
        config.window_title.as_deref().unwrap_or("<fallback evil+islands>"),
        config.window_scan_interval.as_secs(),
        config.hp_interval.as_millis(),
        config.log_file.display(),
        config.profile_dir.display()
    ));

    if let Err(error) = run(config, logger.clone()) {
        logger.error(&format!("error: {error}"));
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn run(config: Config, logger: Arc<Logger>) -> Result<(), String> {
    windows::run(config, logger)
}

#[cfg(not(windows))]
fn run(_config: Config, _logger: Arc<Logger>) -> Result<(), String> {
    Err("ai-probe-agent only runs on Windows".to_owned())
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;
    use std::io::{self, BufRead, BufReader, BufWriter};
    use std::mem::MaybeUninit;
    use std::net::TcpStream;
    use std::ptr;
    use std::sync::{OnceLock, mpsc};
    use std::thread;
    use std::time::Instant;

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED,
        LLKHF_INJECTED, LLKHF_UP, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
        WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
        WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };
    use windows_sys::core::BOOL;

    const SOCKET_POLL_INTERVAL: Duration = Duration::from_millis(250);
    const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);
    const INPUT_HOLD_MS: u64 = 25;
    const MOUSE_MOVE_SETTLE_MS: u64 = 25;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MAPVK_VK_TO_VSC: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;
    const SRCCOPY: u32 = 0x00CC_0020;

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hbitmap = *mut c_void;
    type Hgdiobj = *mut c_void;

    #[repr(C)]
    struct WinPoint {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct WinRgbQuad {
        blue: u8,
        green: u8,
        red: u8,
        reserved: u8,
    }

    #[repr(C)]
    struct WinBitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels_per_meter: i32,
        y_pels_per_meter: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[repr(C)]
    struct WinBitmapInfo {
        header: WinBitmapInfoHeader,
        colors: [WinRgbQuad; 1],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
        fn GetLastError() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            callback: unsafe extern "system" fn(Hwnd, LPARAM) -> BOOL,
            lparam: LPARAM,
        ) -> BOOL;
        fn IsWindow(window: Hwnd) -> BOOL;
        fn IsWindowVisible(window: Hwnd) -> BOOL;
        fn GetWindowTextLengthW(window: Hwnd) -> i32;
        fn GetWindowTextW(window: Hwnd, string: *mut u16, max_count: i32) -> i32;
        fn GetClientRect(window: Hwnd, rect: *mut WinRect) -> BOOL;
        fn ClientToScreen(window: Hwnd, point: *mut WinPoint) -> BOOL;
        fn SetForegroundWindow(window: Hwnd) -> BOOL;
        fn SetCursorPos(x: i32, y: i32) -> BOOL;
        fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra_info: usize);
        fn keybd_event(virtual_key: u8, scan_code: u8, flags: u32, extra_info: usize);
        fn MapVirtualKeyA(code: u32, map_type: u32) -> u32;
        fn GetDC(window: Hwnd) -> Hdc;
        fn ReleaseDC(window: Hwnd, dc: Hdc) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(dc: Hdc) -> Hdc;
        fn DeleteDC(dc: Hdc) -> BOOL;
        fn CreateDIBSection(
            dc: Hdc,
            bitmap_info: *mut WinBitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: *mut c_void,
            offset: u32,
        ) -> Hbitmap;
        fn SelectObject(dc: Hdc, object: Hgdiobj) -> Hgdiobj;
        fn DeleteObject(object: Hgdiobj) -> BOOL;
        fn BitBlt(
            dest_dc: Hdc,
            dest_x: i32,
            dest_y: i32,
            width: i32,
            height: i32,
            src_dc: Hdc,
            src_x: i32,
            src_y: i32,
            raster_op: u32,
        ) -> BOOL;
    }

    static LOGGER: OnceLock<Arc<Logger>> = OnceLock::new();
    static KEYBOARD_ROUTER: OnceLock<Mutex<KeyboardRouter>> = OnceLock::new();
    static KEYBOARD_EVENT_TX: OnceLock<mpsc::Sender<KeyboardClientEvent>> = OnceLock::new();

    pub fn run(config: Config, logger: Arc<Logger>) -> Result<(), String> {
        let _ = LOGGER.set(logger.clone());
        let (keyboard_event_tx, keyboard_event_rx) = mpsc::channel();
        let _ = KEYBOARD_ROUTER.set(Mutex::new(KeyboardRouter::default()));
        let _ = KEYBOARD_EVENT_TX.set(keyboard_event_tx);
        logger.info("ai-probe-agent ready; Ctrl+C exits");

        let worker_config = config.clone();
        let worker_logger = logger.clone();
        thread::spawn(move || run_agent_worker(worker_config, worker_logger, keyboard_event_rx));

        let keyboard_hook = HookGuard::install(WH_KEYBOARD_LL, Some(keyboard_proc))?;
        let mouse_hook = HookGuard::install(WH_MOUSE_LL, Some(mouse_proc))?;
        message_loop();
        drop(mouse_hook);
        drop(keyboard_hook);
        Ok(())
    }

    fn run_agent_worker(
        config: Config,
        logger: Arc<Logger>,
        keyboard_event_rx: mpsc::Receiver<KeyboardClientEvent>,
    ) {
        loop {
            match TcpStream::connect(&config.server_addr) {
                Ok(stream) => {
                    logger.info(&format!("connected to GUI at {}", config.server_addr));
                    if let Err(error) = run_connection(&config, &logger, stream, &keyboard_event_rx)
                    {
                        logger.error(&format!("GUI connection ended: {error}"));
                    }
                }
                Err(error) => {
                    logger.error(&format!(
                        "connect to GUI {} failed: {error}; retrying",
                        config.server_addr
                    ));
                }
            }
            thread::sleep(RECONNECT_INTERVAL);
        }
    }

    fn run_connection(
        config: &Config,
        logger: &Arc<Logger>,
        stream: TcpStream,
        keyboard_event_rx: &mpsc::Receiver<KeyboardClientEvent>,
    ) -> Result<(), String> {
        stream
            .set_read_timeout(Some(SOCKET_POLL_INTERVAL))
            .map_err(|error| format!("set read timeout failed: {error}"))?;
        stream
            .set_write_timeout(Some(SOCKET_POLL_INTERVAL))
            .map_err(|error| format!("set write timeout failed: {error}"))?;
        let writer_stream = stream
            .try_clone()
            .map_err(|error| format!("clone TCP stream failed: {error}"))?;
        let mut reader = BufReader::new(stream);
        let mut writer = BufWriter::new(writer_stream);
        let hello = HelloEvent {
            kind: "hello",
            client: "ai-probe-agent",
            version: env!("CARGO_PKG_VERSION"),
            pid: unsafe { GetCurrentProcessId() },
        };
        send_json_line(&mut writer, &hello)
            .map_err(|error| format!("send hello failed: {error}"))?;

        let layouts = load_layouts_from_profile_dir(&config.profile_dir)?;
        logger.info(&format!(
            "loaded {} layout profile(s) from {}; expected resolutions: {}",
            layouts.len(),
            config.profile_dir.display(),
            expected_layouts_text(&layouts)
        ));
        for attempt in 1..=LOADED_LAYOUT_LOG_REPEAT_COUNT {
            logger.info(&format!(
                "layout configuration snapshot {attempt}/{LOADED_LAYOUT_LOG_REPEAT_COUNT}"
            ));
            for layout in &layouts {
                logger.info(&describe_layout(layout));
            }
        }
        let mut windows = WindowTracker::new(config.window_scan_interval, layouts);
        let mut next_hp_at = Instant::now();
        loop {
            let now = Instant::now();
            if now >= next_hp_at {
                let event = windows.hp_status_event(config, logger);
                send_json_line(&mut writer, &event)
                    .map_err(|error| format!("send HP telemetry failed: {error}"))?;
                let player_marker = windows.player_marker_event(config, logger);
                send_json_line(&mut writer, &player_marker)
                    .map_err(|error| format!("send player marker telemetry failed: {error}"))?;
                next_hp_at = now + config.hp_interval;
            }

            while let Ok(event) = keyboard_event_rx.try_recv() {
                send_keyboard_client_event(&mut writer, logger, event)
                    .map_err(|error| format!("send keyboard event failed: {error}"))?;
            }

            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => return Err("GUI closed connection".to_owned()),
                Ok(_) => {
                    trim_line_endings(&mut line);
                    if line.is_empty() {
                        continue;
                    }
                    logger.info(&format!("received GUI line {line}"));
                    handle_gui_line(config, logger, &mut writer, &mut windows, &line)?;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(error) => return Err(format!("read GUI command failed: {error}")),
            }
        }
    }

    fn handle_gui_line(
        config: &Config,
        logger: &Arc<Logger>,
        writer: &mut BufWriter<TcpStream>,
        windows: &mut WindowTracker,
        line: &str,
    ) -> Result<(), String> {
        if let Ok(command) = serde_json::from_str::<SendStringCommand>(line)
            && command.kind == "send_string"
        {
            logger.info(&format!("received command {}", command.text));
            let result = if let Some(action) = parse_game_action(command.text.trim()) {
                action.and_then(|action| windows.run_game_action(config, logger, action))
            } else {
                Err(format!(
                    "unsupported external agent command {:?}; expected cast/follow action",
                    command.text
                ))
            };

            return match result {
                Ok(()) => send_log_event(writer, logger, &format!("executed {}", command.text)),
                Err(error) => {
                    logger.error(&format!("action failed: {error}"));
                    send_log_event(writer, logger, &format!("action failed: {error}"))
                }
            };
        }

        if let Ok(command) = serde_json::from_str::<GuiAssistantKeyCommand>(line)
            && command.kind == "assistant_key_event"
        {
            logger.info(&format!(
                "received assistant key event phase={:?} vk=0x{:02X} scan={:?}",
                command.phase, command.virtual_key, command.scan_code
            ));
            let result = windows.send_assistant_key_event(
                config,
                logger,
                command.virtual_key,
                command.scan_code,
                command.extended,
                command.phase.into(),
            );

            return match result {
                Ok(()) => send_log_event(writer, logger, "executed assistant_key_event"),
                Err(error) => {
                    logger.error(&format!("assistant key event failed: {error}"));
                    send_log_event(
                        writer,
                        logger,
                        &format!("assistant key event failed: {error}"),
                    )
                }
            };
        }

        if let Ok(command) = serde_json::from_str::<GuiAssistantMouseCommand>(line)
            && command.kind == "assistant_mouse_event"
        {
            logger.info(&format!(
                "received assistant mouse event event={:?} button={:?} x={} y={}",
                command.event, command.button, command.x, command.y
            ));
            let result = windows.send_assistant_mouse_event(
                config,
                logger,
                command.event,
                command.button,
                command.x,
                command.y,
            );

            return match result {
                Ok(()) => send_log_event(writer, logger, "executed assistant_mouse_event"),
                Err(error) => {
                    logger.error(&format!("assistant mouse event failed: {error}"));
                    send_log_event(
                        writer,
                        logger,
                        &format!("assistant mouse event failed: {error}"),
                    )
                }
            };
        }

        Ok(())
    }

    fn send_log_event(
        writer: &mut BufWriter<TcpStream>,
        logger: &Arc<Logger>,
        text: &str,
    ) -> Result<(), String> {
        let event = LogEvent { kind: "log", text };
        send_json_line(writer, &event).map_err(|error| {
            logger.error(&format!("send log event failed: {error}"));
            format!("send log event failed: {error}")
        })?;
        Ok(())
    }

    fn send_keyboard_client_event(
        writer: &mut BufWriter<TcpStream>,
        logger: &Arc<Logger>,
        event: KeyboardClientEvent,
    ) -> Result<(), String> {
        let line = match event {
            KeyboardClientEvent::AssistantKey(event) => send_json_line(writer, &event),
            KeyboardClientEvent::AssistantMouse(event) => send_json_line(writer, &event),
            KeyboardClientEvent::KeySnapshot(event) => send_json_line(writer, &event),
        }
        .map_err(|error| {
            logger.error(&format!("send keyboard event failed: {error}"));
            format!("send keyboard event failed: {error}")
        })?;
        logger.info(&format!("sent keyboard event {line}"));
        Ok(())
    }

    fn send_json_line<T: Serialize>(
        writer: &mut BufWriter<TcpStream>,
        value: &T,
    ) -> io::Result<String> {
        let line = serde_json::to_string(value).map_err(io::Error::other)?;
        writer.write_all(line.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        Ok(line)
    }

    fn trim_line_endings(line: &mut String) {
        while matches!(line.as_bytes().last(), Some(b'\n' | b'\r')) {
            line.pop();
        }
    }

    struct WindowTracker {
        hwnd: Option<Hwnd>,
        layout_index: Option<usize>,
        layouts: Vec<GameLayout>,
        last_scan: Option<Instant>,
        scan_interval: Duration,
        last_status: Option<String>,
    }

    impl WindowTracker {
        fn new(scan_interval: Duration, layouts: Vec<GameLayout>) -> Self {
            Self {
                hwnd: None,
                layout_index: None,
                layouts,
                last_scan: None,
                scan_interval,
                last_status: None,
            }
        }

        fn hp_status_event(&mut self, config: &Config, logger: &Arc<Logger>) -> HpStatusEvent {
            let Some((window, layout)) = self.current_supported_window(config, logger) else {
                return unsupported_hp_event("window_or_resolution_unavailable");
            };

            let players = std::array::from_fn(|index| {
                let hp_region = layout.hp_regions[index];
                let mp_region = layout.mp_regions[index];
                let hp = match capture_hp_bar_pixels(window, hp_region) {
                    Ok(pixels) => TelemetryBarStatus::from_analysis(analyze_hp_bar_pixels(hp_region, &pixels)),
                    Err(error) => {
                        logger.error(&format!("HP capture failed: {error}"));
                        TelemetryBarStatus::unknown("capture_error", "capture_failed")
                    }
                };
                let mp = match capture_hp_bar_pixels(window, mp_region) {
                    Ok(pixels) => TelemetryBarStatus::from_analysis(analyze_mp_bar_pixels(mp_region, &pixels)),
                    Err(error) => {
                        logger.error(&format!("MP capture failed: {error}"));
                        TelemetryBarStatus::unknown("capture_error", "capture_failed")
                    }
                };
                HpPlayerStatus::from_bars(hp_region.target, hp, mp)
            });
            HpStatusEvent {
                kind: "hp_status",
                layout: layout.name.clone(),
                players,
            }
        }

        fn player_marker_event(
            &mut self,
            config: &Config,
            logger: &Arc<Logger>,
        ) -> PlayerMarkerEvent {
            let Some((window, layout)) = self.current_supported_window(config, logger) else {
                return unsupported_player_marker_event("window_or_resolution_unavailable");
            };
            let pixels = match capture_client_pixels(window, layout.width, layout.height) {
                Ok(pixels) => pixels,
                Err(error) => {
                    logger.error(&format!("player marker capture failed: {error}"));
                    return PlayerMarkerEvent {
                        kind: "player_marker",
                        layout: layout.name,
                        status: "capture_error",
                        normalized_radius: None,
                        offset_x: None,
                        offset_y: None,
                        reason: Some("capture_failed"),
                    };
                }
            };

            match analyze_player_marker_pixels(
                layout.width as usize,
                layout.height as usize,
                &pixels,
            ) {
                PlayerMarkerAnalysis::Known(reading) => PlayerMarkerEvent {
                    kind: "player_marker",
                    layout: layout.name,
                    status: "known",
                    normalized_radius: Some(reading.normalized_radius.clamp(0.0, 1.0)),
                    offset_x: Some(reading.offset_x.clamp(-1.0, 1.0)),
                    offset_y: Some(reading.offset_y.clamp(-1.0, 1.0)),
                    reason: None,
                },
                PlayerMarkerAnalysis::Unknown { reason } => PlayerMarkerEvent {
                    kind: "player_marker",
                    layout: layout.name,
                    status: "unknown",
                    normalized_radius: None,
                    offset_x: None,
                    offset_y: None,
                    reason: Some(reason),
                },
            }
        }

        fn run_game_action(
            &mut self,
            config: &Config,
            logger: &Arc<Logger>,
            action: GameAction,
        ) -> Result<(), String> {
            let (window, layout) = self
                .current_supported_window(config, logger)
                .ok_or_else(|| "no supported Evil Islands window available".to_owned())?;
            let command = action.command();
            logger.info(&format!("executing {command} layout={}", layout.name));
            if let Some(sequence) = action.static_sequence() {
                return run_action_steps(
                    window,
                    logger,
                    command,
                    sequence,
                    layout.width,
                    layout.height,
                );
            }
            let GameAction::CastSpellOnPortrait { target, hotkey } = action else {
                unreachable!("only generic spell actions omit a static sequence");
            };
            let sequence = spell_action_sequence(target, hotkey);
            run_action_steps(
                window,
                logger,
                command,
                &sequence,
                layout.width,
                layout.height,
            )
        }

        fn send_assistant_key_event(
            &mut self,
            config: &Config,
            logger: &Arc<Logger>,
            virtual_key: u32,
            scan_code: Option<u32>,
            extended: bool,
            phase: KeyEventPhase,
        ) -> Result<(), String> {
            let (window, layout) = self
                .current_supported_window(config, logger)
                .ok_or_else(|| "no supported Evil Islands window available".to_owned())?;
            logger.info(&format!(
                "executing assistant_key_event layout={} phase={:?} vk=0x{virtual_key:02X}",
                layout.name, phase
            ));
            send_key_event(
                window,
                logger,
                "assistant_key_event",
                virtual_key,
                scan_code,
                extended,
                phase,
            )
        }
        fn send_assistant_mouse_event(
            &mut self,
            config: &Config,
            logger: &Arc<Logger>,
            event: SerializedMouseEventKind,
            button: Option<MouseButton>,
            x: i32,
            y: i32,
        ) -> Result<(), String> {
            let (window, layout) = self
                .current_supported_window(config, logger)
                .ok_or_else(|| "no supported Evil Islands window available".to_owned())?;
            logger.info(&format!(
                "executing assistant_mouse_event layout={} event={event:?} button={button:?} x={x} y={y}",
                layout.name
            ));
            match event {
                SerializedMouseEventKind::Move => {
                    move_cursor_to_screen(logger, "assistant_mouse_event", x, y)
                }
                SerializedMouseEventKind::Down | SerializedMouseEventKind::Up => {
                    let button = button
                        .ok_or_else(|| "assistant mouse button event missing button".to_owned())?;
                    send_mouse_button_event(
                        window,
                        logger,
                        "assistant_mouse_event",
                        event,
                        button,
                        x,
                        y,
                    )
                }
            }
        }

        fn current_supported_window(
            &mut self,
            config: &Config,
            logger: &Arc<Logger>,
        ) -> Option<(Hwnd, GameLayout)> {
            if let Some(window) = self.hwnd
                && unsafe { IsWindow(window) } != 0
            {
                match client_size(window) {
                    Ok((width, height)) => {
                        if client_size_requires_retry(width, height) {
                            self.layout_index = None;
                            self.log_status(
                                logger,
                                format!(
                                    "game window client size width={width} height={height}; retrying until window is restored"
                                ),
                            );
                            return None;
                        }
                        if let Some(index) = self.layout_index_for_client_size(width, height) {
                            self.layout_index = Some(index);
                            return Some((window, self.layouts[index].clone()));
                        }
                        let expected = expected_layouts_text(&self.layouts);
                        self.log_status(
                            logger,
                            format!(
                                "UNSUPPORTED GAME RESOLUTION width={width} height={height} expected={expected}"
                            ),
                        );
                        self.layout_index = None;
                        return None;
                    }
                    Err(error) => {
                        self.log_status(logger, format!("lost selected game window: {error}"));
                        self.hwnd = None;
                        self.layout_index = None;
                    }
                }
            }

            let now = Instant::now();
            if let Some(last_scan) = self.last_scan
                && now.duration_since(last_scan) < self.scan_interval
            {
                return None;
            }
            self.last_scan = Some(now);

            match discover_window(config.window_title.as_deref()) {
                Some(window) => {
                    self.log_status(
                        logger,
                        format!("found Evil Islands window title={:?}", window.title),
                    );
                    self.hwnd = Some(window.handle);
                    match client_size(window.handle) {
                        Ok((width, height)) => {
                            if client_size_requires_retry(width, height) {
                                self.log_status(
                                    logger,
                                    format!(
                                        "found window but client size width={width} height={height}; retrying until window is restored"
                                    ),
                                );
                                self.layout_index = None;
                                None
                            } else if let Some(index) =
                                self.layout_index_for_client_size(width, height)
                            {
                                let layout = self.layouts[index].clone();
                                self.log_status(
                                    logger,
                                    format!(
                                        "selected supported layout {} width={width} height={height}",
                                        layout.name
                                    ),
                                );
                                self.layout_index = Some(index);
                                Some((window.handle, layout))
                            } else {
                                let expected = expected_layouts_text(&self.layouts);
                                self.log_status(
                                    logger,
                                    format!(
                                        "UNSUPPORTED GAME RESOLUTION width={width} height={height} expected={expected}"
                                    ),
                                );
                                self.layout_index = None;
                                None
                            }
                        }
                        Err(error) => {
                            self.log_status(
                                logger,
                                format!("found window but client size is unavailable: {error}"),
                            );
                            self.layout_index = None;
                            None
                        }
                    }
                }
                None => {
                    self.log_status(logger, "Evil Islands window not found".to_owned());
                    self.hwnd = None;
                    self.layout_index = None;
                    None
                }
            }
        }

        fn layout_index_for_client_size(&self, width: i32, height: i32) -> Option<usize> {
            self.layouts
                .iter()
                .position(|layout| layout.width == width && layout.height == height)
        }

        fn log_status(&mut self, logger: &Arc<Logger>, message: String) {
            if self.last_status.as_deref() == Some(message.as_str()) {
                return;
            }
            if message.starts_with("UNSUPPORTED") {
                logger.error(&message);
            } else {
                logger.info(&message);
            }
            self.last_status = Some(message);
        }
    }

    fn discover_window(configured_title: Option<&str>) -> Option<WindowInfo<Hwnd>> {
        let mut windows = Vec::<WindowInfo<Hwnd>>::new();
        unsafe {
            EnumWindows(
                enum_windows_proc,
                (&mut windows as *mut Vec<WindowInfo<Hwnd>>) as LPARAM,
            );
        }
        select_window(&windows, configured_title)
    }

    unsafe extern "system" fn enum_windows_proc(window: Hwnd, lparam: LPARAM) -> BOOL {
        let windows = unsafe { &mut *(lparam as *mut Vec<WindowInfo<Hwnd>>) };
        let visible = unsafe { IsWindowVisible(window) } != 0;
        let title = window_title(window);
        if !title.is_empty() {
            windows.push(WindowInfo {
                handle: window,
                title,
                visible,
            });
        }
        1
    }

    fn window_title(window: Hwnd) -> String {
        let len = unsafe { GetWindowTextLengthW(window) };
        if len <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; len as usize + 1];
        let copied = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..copied as usize])
    }

    fn client_size(window: Hwnd) -> Result<(i32, i32), String> {
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(window, &mut rect) } == 0 {
            return Err(format!("GetClientRect failed with error {}", last_error()));
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return Err(format!("invalid client rect width={width} height={height}"));
        }
        Ok((width, height))
    }

    fn capture_hp_bar_pixels(window: Hwnd, region: HpBarRegion) -> Result<Vec<RgbPixel>, String> {
        capture_region_pixels(window, region.x, region.y, region.width, region.height)
    }

    fn capture_client_pixels(
        window: Hwnd,
        width: i32,
        height: i32,
    ) -> Result<Vec<RgbPixel>, String> {
        capture_region_pixels(window, 0, 0, width, height)
    }

    fn capture_region_pixels(
        window: Hwnd,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<Vec<RgbPixel>, String> {
        if width <= 0 || height <= 0 {
            return Err("invalid capture region".to_owned());
        }
        let src_dc = unsafe { GetDC(window) };
        if src_dc.is_null() {
            return Err(format!("GetDC failed with error {}", last_error()));
        }
        let mem_dc = unsafe { CreateCompatibleDC(src_dc) };
        if mem_dc.is_null() {
            unsafe {
                ReleaseDC(window, src_dc);
            }
            return Err(format!(
                "CreateCompatibleDC failed with error {}",
                last_error()
            ));
        }

        let mut bitmap_info = WinBitmapInfo {
            header: WinBitmapInfoHeader {
                size: std::mem::size_of::<WinBitmapInfoHeader>() as u32,
                width,
                height: -height,
                planes: 1,
                bit_count: 32,
                compression: BI_RGB,
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [WinRgbQuad {
                blue: 0,
                green: 0,
                red: 0,
                reserved: 0,
            }],
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let bitmap = unsafe {
            CreateDIBSection(
                mem_dc,
                &mut bitmap_info,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            )
        };
        if bitmap.is_null() || bits.is_null() {
            unsafe {
                DeleteDC(mem_dc);
                ReleaseDC(window, src_dc);
            }
            return Err(format!(
                "CreateDIBSection failed with error {}",
                last_error()
            ));
        }
        let old_object = unsafe { SelectObject(mem_dc, bitmap as Hgdiobj) };
        if old_object.is_null() {
            unsafe {
                DeleteObject(bitmap as Hgdiobj);
                DeleteDC(mem_dc);
                ReleaseDC(window, src_dc);
            }
            return Err(format!("SelectObject failed with error {}", last_error()));
        }

        let copied = unsafe { BitBlt(mem_dc, 0, 0, width, height, src_dc, x, y, SRCCOPY) };
        let result = if copied == 0 {
            Err(format!("BitBlt failed with error {}", last_error()))
        } else {
            let pixel_count = (width as usize).saturating_mul(height as usize);
            let bytes = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), pixel_count * 4) };
            let mut pixels = Vec::with_capacity(pixel_count);
            for bgra in bytes.chunks_exact(4) {
                pixels.push(RgbPixel {
                    red: bgra[2],
                    green: bgra[1],
                    blue: bgra[0],
                });
            }
            Ok(pixels)
        };

        unsafe {
            SelectObject(mem_dc, old_object);
            DeleteObject(bitmap as Hgdiobj);
            DeleteDC(mem_dc);
            ReleaseDC(window, src_dc);
        }
        result
    }

    fn run_action_steps(
        window: Hwnd,
        logger: &Arc<Logger>,
        command: &str,
        steps: &[ActionStep],
        width: i32,
        height: i32,
    ) -> Result<(), String> {
        for step in steps {
            match *step {
                ActionStep::KeyPress(job) => send_key_press(window, logger, command, job)?,
                ActionStep::Click(target) => {
                    send_reference_click(window, logger, command, target, width, height)?
                }
                ActionStep::ClickCenter => {
                    send_client_click(window, logger, command, "center", width / 2, height / 2)?
                }
            }
        }
        Ok(())
    }

    fn send_key_press(
        window: Hwnd,
        logger: &Arc<Logger>,
        command: &str,
        job: KeyPressJob,
    ) -> Result<(), String> {
        let focused = unsafe { SetForegroundWindow(window) };
        if focused == 0 {
            logger.error(&format!(
                "SetForegroundWindow before key_press returned 0 error={}",
                last_error()
            ));
        }
        let scan_code =
            (unsafe { MapVirtualKeyA(job.virtual_key as u32, MAPVK_VK_TO_VSC) } & 0xFF) as u8;
        logger.info(&format!(
            "send {command} key_press virtual_key=0x{:02X} scan_code=0x{scan_code:02X}",
            job.virtual_key
        ));
        unsafe {
            keybd_event(job.virtual_key, scan_code, 0, 0);
        }
        thread::sleep(Duration::from_millis(INPUT_HOLD_MS));
        unsafe {
            keybd_event(job.virtual_key, scan_code, KEYEVENTF_KEYUP, 0);
        }
        Ok(())
    }

    fn send_key_event(
        window: Hwnd,
        logger: &Arc<Logger>,
        command: &str,
        virtual_key: u32,
        scan_code: Option<u32>,
        extended: bool,
        phase: KeyEventPhase,
    ) -> Result<(), String> {
        let virtual_key = u8::try_from(virtual_key)
            .map_err(|_| format!("virtual key 0x{virtual_key:X} is out of range"))?;
        let scan_code = match scan_code {
            Some(scan_code) => u8::try_from(scan_code)
                .map_err(|_| format!("scan code 0x{scan_code:X} is out of range"))?,
            None => (unsafe { MapVirtualKeyA(virtual_key as u32, MAPVK_VK_TO_VSC) } & 0xFF) as u8,
        };
        let focused = unsafe { SetForegroundWindow(window) };
        if focused == 0 {
            logger.error(&format!(
                "SetForegroundWindow before key_event returned 0 error={}",
                last_error()
            ));
        }
        let mut flags = match phase {
            KeyEventPhase::Down => 0,
            KeyEventPhase::Up => KEYEVENTF_KEYUP,
        };
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        logger.info(&format!(
            "send {command} key_event phase={phase:?} virtual_key=0x{virtual_key:02X} scan_code=0x{scan_code:02X} extended={extended}"
        ));
        unsafe {
            keybd_event(virtual_key, scan_code, flags, 0);
        }
        Ok(())
    }

    fn send_reference_click(
        window: Hwnd,
        logger: &Arc<Logger>,
        command: &str,
        target: ReferenceClick,
        width: i32,
        height: i32,
    ) -> Result<(), String> {
        let (x, y) = scaled_reference_point(target, width, height);
        send_client_click(window, logger, command, &format!("{target:?}"), x, y)
    }

    fn send_client_click(
        window: Hwnd,
        logger: &Arc<Logger>,
        command: &str,
        target_label: &str,
        x: i32,
        y: i32,
    ) -> Result<(), String> {
        let mut point = WinPoint { x, y };
        if unsafe { ClientToScreen(window, &mut point) } == 0 {
            return Err(format!("ClientToScreen failed with error {}", last_error()));
        }
        let focused = unsafe { SetForegroundWindow(window) };
        if focused == 0 {
            logger.error(&format!(
                "SetForegroundWindow before mouse click returned 0 error={}",
                last_error()
            ));
        }
        logger.info(&format!(
            "send {command} click target={target_label} client_x={x} client_y={y} screen_x={} screen_y={}",
            point.x, point.y
        ));
        if unsafe { SetCursorPos(point.x, point.y) } == 0 {
            return Err(format!("SetCursorPos failed with error {}", last_error()));
        }
        thread::sleep(Duration::from_millis(MOUSE_MOVE_SETTLE_MS));
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        }
        thread::sleep(Duration::from_millis(INPUT_HOLD_MS));
        unsafe {
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        }
        Ok(())
    }
    fn move_cursor_to_screen(
        logger: &Arc<Logger>,
        command: &str,
        x: i32,
        y: i32,
    ) -> Result<(), String> {
        logger.info(&format!("send {command} move screen_x={x} screen_y={y}"));
        if unsafe { SetCursorPos(x, y) } == 0 {
            return Err(format!("SetCursorPos failed with error {}", last_error()));
        }
        Ok(())
    }

    fn send_mouse_button_event(
        window: Hwnd,
        logger: &Arc<Logger>,
        command: &str,
        event: SerializedMouseEventKind,
        button: MouseButton,
        x: i32,
        y: i32,
    ) -> Result<(), String> {
        let focused = unsafe { SetForegroundWindow(window) };
        if focused == 0 {
            logger.error(&format!(
                "SetForegroundWindow before mouse event returned 0 error={}",
                last_error()
            ));
        }
        move_cursor_to_screen(logger, command, x, y)?;
        let flags = mouse_button_flags(button, event)
            .ok_or_else(|| format!("unsupported mouse event {event:?} for button {button:?}"))?;
        logger.info(&format!(
            "send {command} button event={event:?} button={button:?} screen_x={x} screen_y={y}"
        ));
        unsafe {
            mouse_event(flags, 0, 0, 0, 0);
        }
        Ok(())
    }

    fn mouse_button_flags(button: MouseButton, event: SerializedMouseEventKind) -> Option<u32> {
        match (button, event) {
            (MouseButton::Left, SerializedMouseEventKind::Down) => Some(MOUSEEVENTF_LEFTDOWN),
            (MouseButton::Left, SerializedMouseEventKind::Up) => Some(MOUSEEVENTF_LEFTUP),
            (MouseButton::Right, SerializedMouseEventKind::Down) => Some(MOUSEEVENTF_RIGHTDOWN),
            (MouseButton::Right, SerializedMouseEventKind::Up) => Some(MOUSEEVENTF_RIGHTUP),
            (MouseButton::Middle, SerializedMouseEventKind::Down) => Some(MOUSEEVENTF_MIDDLEDOWN),
            (MouseButton::Middle, SerializedMouseEventKind::Up) => Some(MOUSEEVENTF_MIDDLEUP),
            (_, SerializedMouseEventKind::Move) => None,
        }
    }

    fn last_error() -> u32 {
        unsafe { GetLastError() }
    }

    struct HookGuard {
        hook: HHOOK,
    }

    impl HookGuard {
        fn install(
            hook_id: i32,
            hook_proc: Option<unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT>,
        ) -> Result<Self, String> {
            let hook = unsafe { SetWindowsHookExW(hook_id, hook_proc, ptr::null_mut(), 0) };
            if hook.is_null() {
                return Err(format!("SetWindowsHookExW hook_id={hook_id} failed"));
            }
            Ok(Self { hook })
        }
    }

    impl Drop for HookGuard {
        fn drop(&mut self) {
            if !self.hook.is_null() {
                unsafe {
                    UnhookWindowsHookEx(self.hook);
                }
            }
        }
    }

    fn message_loop() {
        let mut message = MaybeUninit::<MSG>::zeroed();
        loop {
            let result = unsafe { GetMessageW(message.as_mut_ptr(), ptr::null_mut(), 0, 0) };
            if result <= 0 {
                return;
            }
            let message = unsafe { message.assume_init_mut() };
            unsafe {
                TranslateMessage(message);
                DispatchMessageW(message);
            }
        }
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code < 0 || lparam == 0 {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }

        let keyboard = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let injected = keyboard.flags & LLKHF_INJECTED != 0;

        let phase = match wparam as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(KeyEventPhase::Down),
            WM_KEYUP | WM_SYSKEYUP => Some(KeyEventPhase::Up),
            _ if keyboard.flags & LLKHF_UP != 0 => Some(KeyEventPhase::Up),
            _ => None,
        };

        if let Some(phase) = phase
            && route_keyboard_input(KeyboardInput {
                virtual_key: keyboard.vkCode,
                scan_code: keyboard.scanCode,
                phase,
                extended: keyboard.flags & LLKHF_EXTENDED != 0,
                injected,
            })
        {
            return 1;
        }

        unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
    }

    fn route_keyboard_input(input: KeyboardInput) -> bool {
        let Some(router) = KEYBOARD_ROUTER.get() else {
            return false;
        };
        let outcome = match router.lock() {
            Ok(mut router) => router.handle_input(input),
            Err(_) => {
                if let Some(logger) = LOGGER.get() {
                    logger.error("keyboard router lock poisoned");
                }
                return false;
            }
        };

        for event in outcome.events {
            send_client_event(event);
        }

        outcome.swallow
    }

    fn send_client_event(event: KeyboardClientEvent) {
        let Some(sender) = KEYBOARD_EVENT_TX.get() else {
            return;
        };
        if sender.send(event).is_err()
            && let Some(logger) = LOGGER.get()
        {
            logger.error("keyboard event queue unavailable");
        }
    }

    fn assistant_mode_active() -> bool {
        let Some(router) = KEYBOARD_ROUTER.get() else {
            return false;
        };
        match router.lock() {
            Ok(router) => router.assistant_mode_active(),
            Err(_) => {
                if let Some(logger) = LOGGER.get() {
                    logger.error("keyboard router lock poisoned");
                }
                false
            }
        }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code < 0 || lparam == 0 {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }


        let mouse = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let kind = match wparam as u32 {
            WM_MOUSEMOVE => Some((MouseInputKind::Move, None)),
            WM_LBUTTONDOWN => Some((MouseInputKind::Down, Some(MouseButton::Left))),
            WM_LBUTTONUP => Some((MouseInputKind::Up, Some(MouseButton::Left))),
            WM_RBUTTONDOWN => Some((MouseInputKind::Down, Some(MouseButton::Right))),
            WM_RBUTTONUP => Some((MouseInputKind::Up, Some(MouseButton::Right))),
            WM_MBUTTONDOWN => Some((MouseInputKind::Down, Some(MouseButton::Middle))),
            WM_MBUTTONUP => Some((MouseInputKind::Up, Some(MouseButton::Middle))),
            _ => None,
        };
        let Some((kind, button)) = kind else {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        };

        let outcome = route_mouse_input(
            MouseInput {
                kind,
                button,
                x: mouse.pt.x,
                y: mouse.pt.y,
                injected: mouse.flags & LLMHF_INJECTED != 0,
            },
            assistant_mode_active(),
        );
        if let Some(event) = outcome.event {
            send_client_event(event);
        }
        if outcome.swallow {
            return 1;
        }

        unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn key_down(virtual_key: u32) -> KeyboardInput {
        KeyboardInput {
            virtual_key,
            scan_code: 0,
            phase: KeyEventPhase::Down,
            extended: false,
            injected: false,
        }
    }

    fn key_up(virtual_key: u32) -> KeyboardInput {
        KeyboardInput {
            virtual_key,
            scan_code: 0,
            phase: KeyEventPhase::Up,
            extended: false,
            injected: false,
        }
    }

    fn injected_key_down(virtual_key: u32) -> KeyboardInput {
        KeyboardInput {
            virtual_key,
            scan_code: 0,
            phase: KeyEventPhase::Down,
            extended: false,
            injected: true,
        }
    }
    fn mouse_input(
        kind: MouseInputKind,
        button: Option<MouseButton>,
        x: i32,
        y: i32,
        injected: bool,
    ) -> MouseInput {
        MouseInput {
            kind,
            button,
            x,
            y,
            injected,
        }
    }


    #[test]
    fn assistant_leader_b_is_swallowed_without_literal_event() {
        let mut router = KeyboardRouter::default();

        let down = router.handle_input(key_down(VK_B));
        let up = router.handle_input(key_up(VK_B));

        assert!(down.swallow);
        assert!(up.swallow);
        assert!(down.events.is_empty());
        assert!(up.events.is_empty());
    }

    #[test]
    fn assistant_mode_swallows_and_emits_key_down_and_up() {
        let mut router = KeyboardRouter::default();

        assert!(router.handle_input(key_down(VK_B)).swallow);
        let one_down = router.handle_input(key_down(b'1' as u32));
        let one_up = router.handle_input(key_up(b'1' as u32));

        assert!(one_down.swallow);
        assert!(one_up.swallow);
        assert_eq!(
            one_down.events,
            vec![KeyboardClientEvent::AssistantKey(AssistantKeyEvent {
                kind: "assistant_key_event",
                phase: SerializedKeyPhase::Down,
                key: "1",
                virtual_key: b'1' as u32,
                scan_code: Some(0),
                extended: false,
                modifiers: Vec::new(),
                repeat: false,
            })]
        );
        assert_eq!(
            one_up.events,
            vec![KeyboardClientEvent::AssistantKey(AssistantKeyEvent {
                kind: "assistant_key_event",
                phase: SerializedKeyPhase::Up,
                key: "1",
                virtual_key: b'1' as u32,
                scan_code: Some(0),
                extended: false,
                modifiers: Vec::new(),
                repeat: false,
            })]
        );
    }

    #[test]
    fn assistant_mode_releases_held_keys_when_b_is_released() {
        let mut router = KeyboardRouter::default();

        assert!(router.handle_input(key_down(VK_B)).swallow);
        assert!(router.handle_input(key_down(b'1' as u32)).swallow);
        let release_b = router.handle_input(key_up(VK_B));

        assert!(release_b.swallow);
        assert_eq!(
            release_b.events,
            vec![KeyboardClientEvent::AssistantKey(AssistantKeyEvent {
                kind: "assistant_key_event",
                phase: SerializedKeyPhase::Up,
                key: "1",
                virtual_key: b'1' as u32,
                scan_code: None,
                extended: false,
                modifiers: Vec::new(),
                repeat: false,
            })]
        );
    }

    #[test]
    fn assistant_mode_captures_n_as_assistant_key() {
        let mut router = KeyboardRouter::default();

        assert!(router.handle_input(key_down(VK_B)).swallow);
        let n_down = router.handle_input(key_down(VK_N));

        assert!(n_down.swallow);
        assert_eq!(
            n_down.events,
            vec![KeyboardClientEvent::AssistantKey(AssistantKeyEvent {
                kind: "assistant_key_event",
                phase: SerializedKeyPhase::Down,
                key: "N",
                virtual_key: VK_N,
                scan_code: Some(0),
                extended: false,
                modifiers: Vec::new(),
                repeat: false,
            })]
        );
        assert!(!router.action_leader_down);
    }

    #[test]
    fn n_action_chord_maps_to_gui_key_snapshot_once_until_release() {
        let mut router = KeyboardRouter::default();

        assert!(router.handle_input(key_down(VK_N)).swallow);
        let first = router.handle_input(key_down(VK_2));
        let repeat = router.handle_input(key_down(VK_2));
        let release = router.handle_input(key_up(VK_2));

        assert!(first.swallow);
        assert!(repeat.swallow);
        assert!(release.swallow);
        assert_eq!(
            first.events,
            vec![KeyboardClientEvent::KeySnapshot(KeySnapshotEvent {
                kind: "key_snapshot",
                trigger: RouterKeyName::Two,
                trigger_vk: VK_2,
                keys: vec![RouterKeyName::N, RouterKeyName::Two],
                repeat: false,
            })]
        );
        assert!(repeat.events.is_empty());

        let rearmed = router.handle_input(key_down(VK_2));
        assert_eq!(
            rearmed.events,
            vec![KeyboardClientEvent::KeySnapshot(KeySnapshotEvent {
                kind: "key_snapshot",
                trigger: RouterKeyName::Two,
                trigger_vk: VK_2,
                keys: vec![RouterKeyName::N, RouterKeyName::Two],
                repeat: false,
            })]
        );
    }

    #[test]
    fn n_f_chord_maps_follow() {
        let mut router = KeyboardRouter::default();

        assert!(router.handle_input(key_down(VK_N)).swallow);
        let event = router.handle_input(key_down(VK_F));

        assert!(event.swallow);
        assert_eq!(
            event.events,
            vec![KeyboardClientEvent::KeySnapshot(KeySnapshotEvent {
                kind: "key_snapshot",
                trigger: RouterKeyName::F,
                trigger_vk: VK_F,
                keys: vec![RouterKeyName::N, RouterKeyName::F],
                repeat: false,
            })]
        );
        assert!(!router.assistant_leader_down);
    }

    #[test]
    fn n_b_is_swallowed_without_starting_assistant_mode() {
        let mut router = KeyboardRouter::default();

        assert!(router.handle_input(key_down(VK_N)).swallow);
        let event = router.handle_input(key_down(VK_B));

        assert!(event.swallow);
        assert!(event.events.is_empty());
        assert!(!router.assistant_leader_down);
    }

    #[test]
    fn unrelated_and_injected_input_passes_through() {
        let mut router = KeyboardRouter::default();

        assert!(!router.handle_input(key_down(VK_P)).swallow);
        assert!(!router.handle_input(injected_key_down(VK_B)).swallow);
        assert!(!router.assistant_leader_down);
    }
    #[test]
    fn assistant_mode_mouse_move_is_forwarded_without_local_swallow() {
        let mut router = KeyboardRouter::default();
        assert!(router.handle_input(key_down(VK_B)).swallow);

        let outcome = route_mouse_input(
            mouse_input(MouseInputKind::Move, None, 640, 360, false),
            router.assistant_mode_active(),
        );

        assert!(!outcome.swallow);
        assert_eq!(
            outcome.event,
            Some(KeyboardClientEvent::AssistantMouse(AssistantMouseEvent {
                kind: "assistant_mouse_event",
                event: SerializedMouseEventKind::Move,
                button: None,
                x: 640,
                y: 360,
            }))
        );
    }

    #[test]
    fn assistant_mode_mouse_click_is_swallowed_and_forwarded_once() {
        let mut router = KeyboardRouter::default();
        assert!(router.handle_input(key_down(VK_B)).swallow);

        let down = route_mouse_input(
            mouse_input(MouseInputKind::Down, Some(MouseButton::Left), 640, 360, false),
            router.assistant_mode_active(),
        );
        let up = route_mouse_input(
            mouse_input(MouseInputKind::Up, Some(MouseButton::Left), 640, 360, false),
            router.assistant_mode_active(),
        );

        assert!(down.swallow);
        assert!(up.swallow);
        assert_eq!(
            down.event,
            Some(KeyboardClientEvent::AssistantMouse(AssistantMouseEvent {
                kind: "assistant_mouse_event",
                event: SerializedMouseEventKind::Down,
                button: Some(MouseButton::Left),
                x: 640,
                y: 360,
            }))
        );
        assert_eq!(
            up.event,
            Some(KeyboardClientEvent::AssistantMouse(AssistantMouseEvent {
                kind: "assistant_mouse_event",
                event: SerializedMouseEventKind::Up,
                button: Some(MouseButton::Left),
                x: 640,
                y: 360,
            }))
        );
    }

    #[test]
    fn injected_mouse_input_does_not_recurse() {
        let mut router = KeyboardRouter::default();
        assert!(router.handle_input(key_down(VK_B)).swallow);

        let outcome = route_mouse_input(
            mouse_input(MouseInputKind::Down, Some(MouseButton::Left), 640, 360, true),
            router.assistant_mode_active(),
        );

        assert!(!outcome.swallow);
        assert_eq!(outcome.event, None);
    }

    #[test]
    fn parses_defaults() {
        assert_eq!(
            parse_config(std::iter::empty::<&str>()),
            Ok(Config {
                server_addr: DEFAULT_SERVER_ADDR.to_owned(),
                window_title: None,
                window_scan_interval: Duration::from_secs(DEFAULT_WINDOW_SCAN_INTERVAL_SECONDS),
                hp_interval: Duration::from_millis(DEFAULT_HP_INTERVAL_MS),
                log_file: PathBuf::from(DEFAULT_LOG_FILE),
                profile_dir: PathBuf::from(DEFAULT_PROFILE_DIR),
            })
        );
    }

    #[test]
    fn parses_explicit_cli_options() {
        assert_eq!(
            parse_config([
                "--server",
                "192.168.64.1:8400",
                "--window-title",
                "Evil Islands",
                "--window-scan-interval-seconds=3",
                "--hp-interval-ms",
                "250",
                "--log-file",
                "logs/agent.txt",
                "--profile-dir",
                "custom-profiles",
            ]),
            Ok(Config {
                server_addr: "192.168.64.1:8400".to_owned(),
                window_title: Some("Evil Islands".to_owned()),
                window_scan_interval: Duration::from_secs(3),
                hp_interval: Duration::from_millis(250),
                log_file: PathBuf::from("logs/agent.txt"),
                profile_dir: PathBuf::from("custom-profiles"),
            })
        );
    }


    #[test]
    fn rejects_zero_intervals() {
        assert_eq!(
            parse_config(["--hp-interval-ms=0"]),
            Err(ConfigError::InvalidDuration {
                flag: "--hp-interval-ms",
                value: "0".to_owned(),
            })
        );
    }

    #[test]
    fn parses_generic_spell_commands() {
        assert_eq!(
            parse_game_action("cast_spell_on_player hotkey=3"),
            Some(Ok(GameAction::CastSpellOnPortrait {
                target: PortraitTarget::First,
                hotkey: b'3',
            }))
        );
        assert_eq!(
            parse_game_action("cast_spell_on_player_2 hotkey=4"),
            Some(Ok(GameAction::CastSpellOnPortrait {
                target: PortraitTarget::Second,
                hotkey: b'4',
            }))
        );
    }

    #[test]
    fn rejects_invalid_spell_hotkey() {
        assert!(matches!(
            parse_game_action("cast_spell_on_player hotkey=5"),
            Some(Err(_))
        ));
    }

    #[test]
    fn maps_named_spell_commands_to_actions() {
        assert_eq!(
            parse_game_action("cast_first_spell_on_player"),
            Some(Ok(GameAction::CastFirstSpellOnPortrait(
                PortraitTarget::First
            )))
        );
        assert_eq!(
            parse_game_action("cast_second_spell_on_player_2"),
            Some(Ok(GameAction::CastSecondSpellOnPortrait(
                PortraitTarget::Second
            )))
        );
    }

    #[test]
    fn click_center_command_maps_to_center_action() {
        assert_eq!(
            parse_game_action("click_center"),
            Some(Ok(GameAction::ClickCenter))
        );
        assert_eq!(
            GameAction::ClickCenter.static_sequence(),
            Some(CLICK_CENTER_SEQUENCE)
        );
    }

    #[test]
    fn action_sequences_do_not_sleep_between_steps() {
        assert_eq!(
            CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE,
            &[
                ActionStep::KeyPress(KeyPressJob::new(FIRST_SPELL_HOTKEY)),
                ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
            ]
        );
        assert_eq!(
            FOLLOW_FIRST_PORTRAIT_SEQUENCE,
            &[
                ActionStep::Click(ReferenceClick::FollowAction),
                ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
            ]
        );
    }

    #[test]
    fn hp_green_classification_and_fill_estimation_work() {
        let green = RgbPixel {
            red: 20,
            green: 160,
            blue: 20,
        };
        let background = RgbPixel {
            red: 10,
            green: 10,
            blue: 10,
        };
        let mut pixels = vec![background; 8 * 2];
        for y in 0..2 {
            for x in 0..6 {
                pixels[y * 8 + x] = green;
            }
        }

        assert_eq!(
            analyze_hp_bar_pixels(
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 0,
                    y: 0,
                    width: 8,
                    height: 2,
                    sample: None,
                },
                &pixels
            ),
            HpBarAnalysis::Known(HpBarReading {
                hp_percent: 75.0,
                confidence: 1.0,
            })
        );
    }

    #[test]
    fn mp_blue_classification_and_fill_estimation_work() {
        let blue = RgbPixel {
            red: 20,
            green: 40,
            blue: 180,
        };
        let background = RgbPixel {
            red: 10,
            green: 10,
            blue: 10,
        };
        let mut pixels = vec![background; 8 * 2];
        for y in 0..2 {
            for x in 0..5 {
                pixels[y * 8 + x] = blue;
            }
        }

        assert_eq!(
            analyze_mp_bar_pixels(
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 0,
                    y: 0,
                    width: 8,
                    height: 2,
                    sample: None,
                },
                &pixels
            ),
            HpBarAnalysis::Known(HpBarReading {
                hp_percent: 62.5,
                confidence: 1.0,
            })
        );
    }

    #[test]
    fn low_confidence_samples_return_unknown() {
        let noise = RgbPixel {
            red: 200,
            green: 10,
            blue: 200,
        };
        assert_eq!(
            analyze_hp_bar_pixels(
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 0,
                    y: 0,
                    width: 4,
                    height: 1,
                    sample: None,
                },
                &[noise; 4]
            ),
            HpBarAnalysis::Unknown {
                reason: "no_green_hp_fill",
                confidence: 0.0,
            }
        );
    }

    #[test]
    fn detects_player_marker_as_normalized_radius() {
        let dark = RgbPixel {
            red: 10,
            green: 10,
            blue: 10,
        };
        let yellow = RgbPixel {
            red: 240,
            green: 220,
            blue: 40,
        };
        let width = 20usize;
        let height = 20usize;
        let mut pixels = vec![dark; width * height];
        for y in 8..10 {
            for x in 11..13 {
                pixels[y * width + x] = yellow;
            }
        }

        let analysis = analyze_player_marker_pixels(width, height, &pixels);
        let PlayerMarkerAnalysis::Known(reading) = analysis else {
            panic!("expected known marker, got {analysis:?}");
        };
        assert!(reading.normalized_radius > 0.0);
        assert!(reading.normalized_radius < 1.0);
        assert!(reading.offset_x > 0.0);
        assert!(reading.offset_y < 0.0);
    }

    #[test]
    fn ignores_large_yellow_clusters_when_detecting_marker() {
        let dark = RgbPixel {
            red: 10,
            green: 10,
            blue: 10,
        };
        let yellow = RgbPixel {
            red: 240,
            green: 220,
            blue: 40,
        };
        let width = 32usize;
        let height = 32usize;
        let mut pixels = vec![dark; width * height];
        for y in 10..22 {
            for x in 10..22 {
                pixels[y * width + x] = yellow;
            }
        }

        assert_eq!(
            analyze_player_marker_pixels(width, height, &pixels),
            PlayerMarkerAnalysis::Unknown {
                reason: "marker_not_found",
            }
        );
    }

    #[test]
    fn ignores_tiny_or_sparse_yellow_clusters_when_detecting_marker() {
        let dark = RgbPixel {
            red: 10,
            green: 10,
            blue: 10,
        };
        let yellow = RgbPixel {
            red: 240,
            green: 220,
            blue: 40,
        };
        let width = 20usize;
        let height = 20usize;

        let mut two_pixels = vec![dark; width * height];
        two_pixels[10 * width + 10] = yellow;
        two_pixels[10 * width + 11] = yellow;
        assert_eq!(
            analyze_player_marker_pixels(width, height, &two_pixels),
            PlayerMarkerAnalysis::Unknown {
                reason: "marker_not_found",
            }
        );

        let mut sparse = vec![dark; width * height];
        sparse[9 * width + 9] = yellow;
        sparse[9 * width + 11] = yellow;
        sparse[11 * width + 9] = yellow;
        sparse[11 * width + 11] = yellow;
        assert_eq!(
            analyze_player_marker_pixels(width, height, &sparse),
            PlayerMarkerAnalysis::Unknown {
                reason: "marker_not_found",
            }
        );
    }

    #[test]
    fn supports_expected_layouts() {
        let layouts = builtin_layouts();
        assert_eq!(
            layout_for_client_size(&layouts, 1024, 768).map(|layout| layout.name.as_str()),
            Some("evil-islands-1024x768")
        );
        assert_eq!(
            layout_for_client_size(&layouts, 1920, 1080).map(|layout| layout.name.as_str()),
            Some("evil-islands-1920x1080")
        );
        assert_eq!(layout_for_client_size(&layouts, 1280, 720), None);
    }

    #[test]
    fn loads_layout_from_profile_toml() {
        let layout =
            layout_from_profile_toml(include_str!("../../../profiles/evil-islands-1024x768.toml"))
                .expect("load 1024 profile");

        assert_eq!(layout.name, "evil-islands-1024x768");
        assert_eq!(layout.width, 1024);
        assert_eq!(layout.height, 768);
        assert_eq!(
            layout.hp_regions,
            [
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 494,
                    y: 752,
                    width: 15,
                    height: 4,
                    sample: Some(HpBarSample {
                        row: 3,
                        red: 0,
                        green: 131,
                        blue: 0,
                        tolerance: 24,
                    }),
                },
                HpBarRegion {
                    target: PortraitTarget::Second,
                    x: 519,
                    y: 752,
                    width: 15,
                    height: 4,
                    sample: Some(HpBarSample {
                        row: 3,
                        red: 0,
                        green: 131,
                        blue: 0,
                        tolerance: 24,
                    }),
                },
            ]
        );
        assert_eq!(
            layout.mp_regions,
            [
                HpBarRegion {
                    target: PortraitTarget::First,
                    x: 470,
                    y: 758,
                    width: 17,
                    height: 4,
                    sample: None,
                },
                HpBarRegion {
                    target: PortraitTarget::Second,
                    x: 512,
                    y: 758,
                    width: 22,
                    height: 4,
                    sample: None,
                },
            ]
        );
    }

    #[test]
    fn loads_layouts_from_profile_dir() {
        let layouts = load_layouts_from_profile_dir(Path::new("profiles")).expect("load profiles");

        assert!(layout_for_client_size(&layouts, 1024, 768).is_some());
        assert!(layout_for_client_size(&layouts, 1920, 1080).is_some());
    }

    #[test]
    fn window_title_matching_prefers_configured_title() {
        let windows = [
            WindowInfo {
                handle: 1u32,
                title: "Evil Islands".to_owned(),
                visible: true,
            },
            WindowInfo {
                handle: 2u32,
                title: "Custom Game Window".to_owned(),
                visible: true,
            },
        ];
        assert_eq!(
            select_window(&windows, Some("custom")).map(|w| w.handle),
            Some(2)
        );
    }

    #[test]
    fn window_title_matching_falls_back_to_evil_islands() {
        let windows = [
            WindowInfo {
                handle: 1u32,
                title: "Evil Islands".to_owned(),
                visible: true,
            },
            WindowInfo {
                handle: 2u32,
                title: "Evil Hidden Islands".to_owned(),
                visible: false,
            },
        ];
        assert_eq!(
            select_window(&windows, Some("missing")).map(|w| w.handle),
            Some(1)
        );
    }

    #[test]
    fn window_title_matching_ignores_path_components() {
        let windows = [
            WindowInfo {
                handle: 1u32,
                title: r"Z:\Documents\evil-islands-agent\ai-probe-agent.exe".to_owned(),
                visible: true,
            },
            WindowInfo {
                handle: 2u32,
                title: "Evil Islands".to_owned(),
                visible: true,
            },
        ];
        assert_eq!(select_window(&windows, None).map(|w| w.handle), Some(2));
        assert_eq!(
            select_window(&windows, Some("agent")).map(|w| w.handle),
            Some(1)
        );
        assert_eq!(
            select_window(&windows[..1], Some("documents")).map(|w| w.handle),
            None
        );
    }

    #[test]
    fn window_title_matching_rejects_explorer_folder_titles() {
        let windows = [
            WindowInfo {
                handle: 1u32,
                title: "evil-islands-agent - File Explorer".to_owned(),
                visible: true,
            },
            WindowInfo {
                handle: 2u32,
                title: "Evil Islands".to_owned(),
                visible: true,
            },
        ];

        assert_eq!(select_window(&windows, None).map(|w| w.handle), Some(2));
        assert_eq!(select_window(&windows[..1], None).map(|w| w.handle), None);
    }

    #[test]
    fn zero_sized_client_requires_retry() {
        assert!(client_size_requires_retry(0, 0));
        assert!(client_size_requires_retry(0, 1080));
        assert!(client_size_requires_retry(1920, 0));
        assert!(!client_size_requires_retry(1920, 1080));
    }
    #[test]
    fn window_scan_interval_throttles_rediscovery() {
        let interval = Duration::from_secs(10);
        assert!(should_scan_window(Duration::from_secs(0), None, interval));
        assert!(!should_scan_window(
            Duration::from_secs(9),
            Some(Duration::from_secs(0)),
            interval
        ));
        assert!(should_scan_window(
            Duration::from_secs(10),
            Some(Duration::from_secs(0)),
            interval
        ));
    }

    #[test]
    fn logger_writes_to_file() {
        let mut path = env::temp_dir();
        path.push(format!("ai-probe-agent-test-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let logger = Logger::open(&path).expect("open logger");
        logger.info("hello file sink");
        logger.error("error file sink");

        let mut content = String::new();
        File::open(&path)
            .expect("open written log")
            .read_to_string(&mut content)
            .expect("read log");
        let _ = std::fs::remove_file(&path);
        assert!(content.contains("INFO hello file sink"));
        assert!(content.contains("ERROR error file sink"));
    }

}
