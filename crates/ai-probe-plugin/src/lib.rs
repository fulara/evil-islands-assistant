use std::collections::BTreeMap;
#[cfg(windows)]
use std::collections::VecDeque;
#[cfg(windows)]
use std::ffi::c_void;
use std::ffi::{CStr, CString, c_char, c_int};
use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[cfg(windows)]
const PLUGIN_NAME_TEXT: &str = "AI Opponent Probe";
#[cfg(windows)]
const PLUGIN_VERSION_TEXT: &str = "0.26.0";
const PLUGIN_NAME: &[u8] = b"AI Opponent Probe\0";
const PLUGIN_VERSION: &[u8] = b"0.26.0\0";

const BRIDGE_LOG_FILE: &str = "bridge.log";
const AI_PROBE_LOG_FILE: &str = BRIDGE_LOG_FILE;
const CLIENT_LOG_FILE: &str = BRIDGE_LOG_FILE;
const CLIENT_GUI_LOG_FILE: &str = BRIDGE_LOG_FILE;
const STATE_DUMP_FILE: &str = "ai_probe_state.txt";
const BRIDGE_CONFIG_FILE: &str = "ai_probe.cfg";
const DEFAULT_GUI_SERVER_ADDR: &str = "127.0.0.1:8400";
#[cfg(windows)]
const SOCKET_POLL_INTERVAL: Duration = Duration::from_millis(250);
#[cfg(windows)]
const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);
#[cfg(windows)]
const BRIDGE_EXECUTE_MESSAGE: u32 = 0x8000 + 0x124;
#[cfg(not(windows))]
const BRIDGE_EXECUTE_MESSAGE: u32 = 0x8000 + 0x124;
#[cfg(windows)]
const WM_NULL: u32 = 0x0000;
#[cfg(windows)]
const WM_MOUSEMOVE: u32 = 0x0200;
#[cfg(windows)]
const WM_LBUTTONDOWN: u32 = 0x0201;
#[cfg(windows)]
const WM_LBUTTONUP: u32 = 0x0202;
#[cfg(windows)]
const MK_LBUTTON: Wparam = 0x0001;
#[cfg(windows)]
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
#[cfg(windows)]
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
#[cfg(windows)]
const KEYEVENTF_KEYUP: u32 = 0x0002;
#[cfg(windows)]
const MAPVK_VK_TO_VSC: u32 = 0;
#[cfg(windows)]
const INPUT_HOLD_MS: u64 = 25;
#[cfg(windows)]
const MOUSE_MOVE_SETTLE_MS: u64 = 25;
#[cfg(windows)]
const WH_GETMESSAGE: c_int = 3;
#[cfg(windows)]
const WH_KEYBOARD_LL: c_int = 13;
#[cfg(windows)]
const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
#[cfg(windows)]
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;
#[cfg(windows)]
const WM_KEYDOWN: Wparam = 0x0100;
#[cfg(windows)]
const WM_KEYUP: Wparam = 0x0101;
#[cfg(windows)]
const WM_SYSKEYDOWN: Wparam = 0x0104;
#[cfg(windows)]
const WM_SYSKEYUP: Wparam = 0x0105;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_J: u32 = 0x4A;
const VK_O: u32 = 0x4F;
const VK_P: u32 = 0x50;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;
const HOTKEY_STALE_TIMEOUT: Duration = Duration::from_secs(3);
#[cfg(windows)]
const MAIN_WINDOW_HANDLE_ADDRESS: usize = 0x0079_BC28;
#[cfg(windows)]
const CONSOLE_LINE_EXECUTOR_ADDRESS: usize = 0x005D_C620;
const REFERENCE_CLIENT_WIDTH: i32 = 1920;
const REFERENCE_CLIENT_HEIGHT: i32 = 1080;
const FOLLOW_ACTION_X: i32 = 46;
const FOLLOW_ACTION_Y: i32 = 884;
const FIRST_SPELL_HOTKEY: u8 = b'1';
const SECOND_SPELL_HOTKEY: u8 = b'2';
const FIRST_CHARACTER_PORTRAIT_X: i32 = 932;
const FIRST_CHARACTER_PORTRAIT_Y: i32 = 1000;
const SECOND_CHARACTER_PORTRAIT_X: i32 = 992;
const SECOND_CHARACTER_PORTRAIT_Y: i32 = FIRST_CHARACTER_PORTRAIT_Y;

#[cfg(windows)]
type Hwnd = *mut c_void;
#[cfg(windows)]
type Wparam = usize;
#[cfg(windows)]
type Lparam = isize;
#[cfg(windows)]
type Lresult = isize;
#[cfg(windows)]
type Hhook = *mut c_void;
#[cfg(windows)]
type ConsoleLineExecutor = unsafe extern "thiscall" fn(*const c_char);

#[cfg(windows)]
#[repr(C)]
struct WinSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[cfg(windows)]
#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
struct WinMsg {
    hwnd: Hwnd,
    message: u32,
    wparam: Wparam,
    lparam: Lparam,
    time: u32,
    point: WinPoint,
}

#[cfg(windows)]
#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
#[repr(C)]
struct KbdLlHookStruct {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
    fn GetLocalTime(system_time: *mut WinSystemTime);
    fn GetModuleHandleExA(flags: u32, module_name: *const c_char, module: *mut *mut c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn PostMessageA(window: Hwnd, message: u32, wparam: Wparam, lparam: Lparam) -> i32;
    fn ClientToScreen(window: Hwnd, point: *mut WinPoint) -> i32;
    fn GetClientRect(window: Hwnd, rect: *mut WinRect) -> i32;
    fn SetCursorPos(x: c_int, y: c_int) -> i32;
    fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra_info: usize);
    fn keybd_event(virtual_key: u8, scan_code: u8, flags: u32, extra_info: usize);
    fn MapVirtualKeyA(code: u32, map_type: u32) -> u32;
    fn SetForegroundWindow(window: Hwnd) -> i32;
    fn GetWindowThreadProcessId(window: Hwnd, process_id: *mut u32) -> u32;
    fn SetWindowsHookExA(
        hook_id: c_int,
        hook_proc: unsafe extern "system" fn(c_int, Wparam, Lparam) -> Lresult,
        instance: *mut c_void,
        thread_id: u32,
    ) -> Hhook;
    fn CallNextHookEx(hook: Hhook, code: c_int, wparam: Wparam, lparam: Lparam) -> Lresult;
    fn GetMessageA(message: *mut WinMsg, window: Hwnd, min_filter: u32, max_filter: u32) -> i32;
}

#[cfg(windows)]
static BRIDGE_WORKER_STARTED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static BRIDGE_STATE: OnceLock<BridgeState> = OnceLock::new();
static LOG_WRITE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
struct BridgeConfig {
    server_addr: String,
}

impl Default for BridgeConfig {
    fn default() -> Self {
        Self {
            server_addr: DEFAULT_GUI_SERVER_ADDR.to_owned(),
        }
    }
}

fn parse_bridge_config(content: &str) -> Result<BridgeConfig, String> {
    let mut host: Option<&str> = None;
    let mut port: Option<u16> = None;
    let mut server_addr: Option<&str> = None;

    for (line_index, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        let Some((raw_key, raw_value)) = line.split_once('=') else {
            return Err(format!(
                "{BRIDGE_CONFIG_FILE}:{} expected key=value",
                line_index + 1
            ));
        };
        let key = raw_key.trim();
        let value = raw_value.trim();
        if value.is_empty() {
            return Err(format!(
                "{BRIDGE_CONFIG_FILE}:{} value for {key:?} is empty",
                line_index + 1
            ));
        }
        if value.chars().any(char::is_whitespace) {
            return Err(format!(
                "{BRIDGE_CONFIG_FILE}:{} value for {key:?} must not contain whitespace",
                line_index + 1
            ));
        }

        if key.eq_ignore_ascii_case("server")
            || key.eq_ignore_ascii_case("server_addr")
            || key.eq_ignore_ascii_case("gui_server")
            || key.eq_ignore_ascii_case("address")
        {
            server_addr = Some(value);
        } else if key.eq_ignore_ascii_case("ip") || key.eq_ignore_ascii_case("host") {
            host = Some(value);
        } else if key.eq_ignore_ascii_case("port") {
            port = Some(value.parse::<u16>().map_err(|error| {
                format!(
                    "{BRIDGE_CONFIG_FILE}:{} port is not a valid TCP port: {error}",
                    line_index + 1
                )
            })?);
        } else {
            return Err(format!(
                "{BRIDGE_CONFIG_FILE}:{} unknown key {key:?}",
                line_index + 1
            ));
        }
    }

    if let Some(server_addr) = server_addr {
        return Ok(BridgeConfig {
            server_addr: server_addr.to_owned(),
        });
    }

    match (host, port) {
        (Some(host), Some(port)) => Ok(BridgeConfig {
            server_addr: format!("{host}:{port}"),
        }),
        (None, None) => Ok(BridgeConfig::default()),
        (Some(_), None) => Err(format!(
            "{BRIDGE_CONFIG_FILE}: port is required when ip/host is set"
        )),
        (None, Some(_)) => Err(format!(
            "{BRIDGE_CONFIG_FILE}: ip or host is required when port is set"
        )),
    }
}

fn load_bridge_config(mod_dir: &Path) -> Result<BridgeConfig, String> {
    let path = mod_dir.join(BRIDGE_CONFIG_FILE);
    match std::fs::read_to_string(&path) {
        Ok(content) => parse_bridge_config(&content),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BridgeConfig::default()),
        Err(error) => Err(format!("read {} failed: {error}", path.display())),
    }
}

#[cfg(windows)]
struct BridgeState {
    mod_dir: PathBuf,
    config: BridgeConfig,
    window_handle: AtomicUsize,
    get_message_hook: AtomicUsize,
    get_message_hook_installed: AtomicBool,
    keyboard_hook: AtomicUsize,
    keyboard_hook_thread_started: AtomicBool,
    hotkey_state: Mutex<HotkeyState>,
    pending_console_jobs: Mutex<VecDeque<ConsoleJob>>,
    pending_gui_events: Mutex<VecDeque<String>>,
}

#[cfg(windows)]
impl BridgeState {
    fn new(mod_dir: PathBuf, config: BridgeConfig) -> Self {
        Self {
            mod_dir,
            config,
            window_handle: AtomicUsize::new(0),
            get_message_hook: AtomicUsize::new(0),
            get_message_hook_installed: AtomicBool::new(false),
            keyboard_hook: AtomicUsize::new(0),
            keyboard_hook_thread_started: AtomicBool::new(false),
            hotkey_state: Mutex::new(HotkeyState::default()),
            pending_console_jobs: Mutex::new(VecDeque::new()),
            pending_gui_events: Mutex::new(VecDeque::new()),
        }
    }
}

struct ConsoleJob {
    line: CString,
    read_state_after: bool,
}

impl ConsoleJob {
    fn new(line: &str) -> Result<Self, String> {
        Self::with_state_read(line, false)
    }

    fn with_state_read(line: &str, read_state_after: bool) -> Result<Self, String> {
        let line = CString::new(line.as_bytes())
            .map_err(|_| "console line contains an interior NUL byte".to_owned())?;
        Ok(Self {
            line,
            read_state_after,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum KeyName {
    Ctrl,
    Alt,
    P,
    O,
    J,
}

impl KeyName {
    fn from_virtual_key(virtual_key: u32) -> Option<Self> {
        match virtual_key {
            VK_CONTROL | VK_LCONTROL | VK_RCONTROL => Some(Self::Ctrl),
            VK_MENU | VK_LMENU | VK_RMENU => Some(Self::Alt),
            VK_P => Some(Self::P),
            VK_O => Some(Self::O),
            VK_J => Some(Self::J),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PressedKey {
    name: KeyName,
    pressed_at: Instant,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct KeySnapshot {
    #[serde(rename = "type")]
    kind: &'static str,
    trigger: KeyName,
    trigger_vk: u32,
    keys: Vec<KeyName>,
    repeat: bool,
}

impl KeySnapshot {
    fn new(trigger: KeyName, trigger_vk: u32, keys: Vec<KeyName>, repeat: bool) -> Self {
        Self {
            kind: "key_snapshot",
            trigger,
            trigger_vk,
            keys,
            repeat,
        }
    }
}

#[derive(Debug, Default)]
struct HotkeyState {
    pressed: BTreeMap<KeyName, PressedKey>,
    source_keys: BTreeMap<u32, KeyName>,
}

impl HotkeyState {
    fn handle_key_down(&mut self, virtual_key: u32, now: Instant) -> Option<KeySnapshot> {
        let name = KeyName::from_virtual_key(virtual_key)?;
        self.purge_stale(now);
        let repeat = self.pressed.contains_key(&name);
        self.source_keys.entry(virtual_key).or_insert(name);
        if !repeat {
            self.pressed.insert(
                name,
                PressedKey {
                    name,
                    pressed_at: now,
                },
            );
        }
        let keys = self.pressed.values().map(|key| key.name).collect();
        Some(KeySnapshot::new(name, virtual_key, keys, repeat))
    }

    fn handle_key_up(&mut self, virtual_key: u32) {
        if let Some(name) = self.source_keys.remove(&virtual_key)
            && !self
                .source_keys
                .values()
                .any(|&held_name| held_name == name)
        {
            self.pressed.remove(&name);
        }
    }

    fn purge_stale(&mut self, now: Instant) {
        self.pressed
            .retain(|_, key| now.duration_since(key.pressed_at) <= HOTKEY_STALE_TIMEOUT);
        self.source_keys
            .retain(|_, name| self.pressed.contains_key(name));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MouseClickMode {
    WindowMessage,
    SystemInput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MouseClickJob {
    mode: MouseClickMode,
    x: i32,
    y: i32,
}

impl MouseClickJob {
    fn input(x: i32, y: i32) -> Self {
        Self {
            mode: MouseClickMode::SystemInput,
            x,
            y,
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

    #[cfg(windows)]
    fn with_mapped_scan_code(self) -> Self {
        let mapped = unsafe { MapVirtualKeyA(self.virtual_key as u32, MAPVK_VK_TO_VSC) };
        Self {
            virtual_key: self.virtual_key,
            scan_code: (mapped & 0xFF) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PortraitTarget {
    First,
    Second,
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
enum ActionStep {
    KeyPress(KeyPressJob),
    Click(ReferenceClick),
    SleepMillis(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameAction {
    CastFirstSpellOnPortrait(PortraitTarget),
    CastSecondSpellOnPortrait(PortraitTarget),
    FollowPortrait(PortraitTarget),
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
            Self::FollowPortrait(PortraitTarget::First) => "follow_player",
            Self::FollowPortrait(PortraitTarget::Second) => "follow_player_2",
        }
    }

    fn sequence(self) -> &'static [ActionStep] {
        match self {
            Self::CastFirstSpellOnPortrait(PortraitTarget::First) => {
                CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE
            }
            Self::CastFirstSpellOnPortrait(PortraitTarget::Second) => {
                CAST_FIRST_SPELL_ON_SECOND_PORTRAIT_SEQUENCE
            }
            Self::CastSecondSpellOnPortrait(PortraitTarget::First) => {
                CAST_SECOND_SPELL_ON_FIRST_PORTRAIT_SEQUENCE
            }
            Self::CastSecondSpellOnPortrait(PortraitTarget::Second) => {
                CAST_SECOND_SPELL_ON_SECOND_PORTRAIT_SEQUENCE
            }
            Self::FollowPortrait(PortraitTarget::First) => FOLLOW_FIRST_PORTRAIT_SEQUENCE,
            Self::FollowPortrait(PortraitTarget::Second) => FOLLOW_SECOND_PORTRAIT_SEQUENCE,
        }
    }
}

const SPELL_TARGET_DELAY_MS: u64 = 1_000;
const CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(FIRST_SPELL_HOTKEY)),
    ActionStep::SleepMillis(SPELL_TARGET_DELAY_MS),
    ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
];
const CAST_FIRST_SPELL_ON_SECOND_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(FIRST_SPELL_HOTKEY)),
    ActionStep::SleepMillis(SPELL_TARGET_DELAY_MS),
    ActionStep::Click(ReferenceClick::SecondCharacterPortrait),
];
const CAST_SECOND_SPELL_ON_FIRST_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(SECOND_SPELL_HOTKEY)),
    ActionStep::SleepMillis(SPELL_TARGET_DELAY_MS),
    ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
];
const CAST_SECOND_SPELL_ON_SECOND_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::KeyPress(KeyPressJob::new(SECOND_SPELL_HOTKEY)),
    ActionStep::SleepMillis(SPELL_TARGET_DELAY_MS),
    ActionStep::Click(ReferenceClick::SecondCharacterPortrait),
];
const FOLLOW_FIRST_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::Click(ReferenceClick::FollowAction),
    ActionStep::SleepMillis(SPELL_TARGET_DELAY_MS),
    ActionStep::Click(ReferenceClick::FirstCharacterPortrait),
];
const FOLLOW_SECOND_PORTRAIT_SEQUENCE: &[ActionStep] = &[
    ActionStep::Click(ReferenceClick::FollowAction),
    ActionStep::SleepMillis(SPELL_TARGET_DELAY_MS),
    ActionStep::Click(ReferenceClick::SecondCharacterPortrait),
];

enum GameJobs {
    Console(Vec<ConsoleJob>),
    MouseClick(MouseClickJob),
    Action(GameAction),
}

#[derive(Debug, Deserialize)]
struct SendStringCommand {
    #[serde(rename = "type")]
    kind: String,
    text: String,
}

#[derive(Debug, Serialize)]
#[cfg(windows)]
struct HelloEvent<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    plugin: &'a str,
    version: &'a str,
    pid: u32,
    mod_path: &'a str,
}

#[derive(Debug, Serialize)]
struct LogEvent<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
}

#[cfg(windows)]
struct Connection {
    reader: BufReader<TcpStream>,
    writer: BufWriter<TcpStream>,
}

fn mod_dir_from_ptr(mod_path: *const c_char) -> PathBuf {
    if mod_path.is_null() {
        return PathBuf::from(".");
    }

    let mod_path = unsafe { CStr::from_ptr(mod_path) };
    if mod_path.to_bytes().is_empty() {
        return PathBuf::from(".");
    }

    PathBuf::from(mod_path.to_string_lossy().as_ref())
}

fn append_log_line(mod_dir: &Path, file_name: &str, line: &str) {
    let log_lock = LOG_WRITE_LOCK.get_or_init(|| Mutex::new(()));
    let Ok(_guard) = log_lock.lock() else {
        return;
    };

    let mut path = mod_dir.to_path_buf();
    path.push(file_name);

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
        let _ = file.write_all(b"\r\n");
        let _ = file.flush();
    }
}

fn append_timestamped_log(mod_dir: &Path, file_name: &str, event: &str) {
    append_log_line(
        mod_dir,
        file_name,
        &format!("{} {}", human_timestamp(), event),
    );
}

fn append_probe_log_ptr(mod_path: *const c_char, event: &str) {
    let mod_dir = mod_dir_from_ptr(mod_path);
    append_timestamped_log(&mod_dir, AI_PROBE_LOG_FILE, event);
}

#[cfg(windows)]
fn append_probe_log_state(state: &BridgeState, event: &str) {
    append_timestamped_log(&state.mod_dir, AI_PROBE_LOG_FILE, event);
}

fn human_timestamp() -> String {
    #[cfg(windows)]
    {
        let mut now = WinSystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };

        unsafe {
            GetLocalTime(&mut now);
        }

        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            now.year, now.month, now.day, now.hour, now.minute, now.second, now.milliseconds
        )
    }

    #[cfg(not(windows))]
    {
        format!("{:?}", std::time::SystemTime::now())
    }
}

fn trim_line_endings(line: &mut String) {
    while matches!(line.as_bytes().last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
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

#[cfg(windows)]
fn enqueue_gui_event_line(state: &BridgeState, line: String) {
    let Ok(mut queue) = state.pending_gui_events.lock() else {
        append_probe_log_state(state, "pending_gui_events lock poisoned");
        return;
    };
    if queue.len() >= 256 {
        queue.pop_front();
    }
    queue.push_back(line);
}

#[cfg(windows)]
fn enqueue_gui_log_event(state: &BridgeState, text: &str) {
    match serde_json::to_string(&LogEvent { kind: "log", text }) {
        Ok(line) => enqueue_gui_event_line(state, line),
        Err(error) => {
            append_probe_log_state(state, &format!("serialize GUI log event failed: {error}"))
        }
    }
}

#[cfg(windows)]
fn enqueue_gui_key_snapshot(state: &BridgeState, snapshot: KeySnapshot) {
    match serde_json::to_string(&snapshot) {
        Ok(line) => {
            append_probe_log_state(state, &format!("queued GUI key snapshot {line}"));
            enqueue_gui_event_line(state, line);
        }
        Err(error) => {
            append_probe_log_state(state, &format!("serialize key snapshot failed: {error}"))
        }
    }
}

#[cfg(windows)]
fn handle_keyboard_key_down(state: &BridgeState, virtual_key: u32) {
    let snapshot = {
        let Ok(mut hotkeys) = state.hotkey_state.lock() else {
            append_probe_log_state(state, "hotkey_state lock poisoned on key down");
            return;
        };
        hotkeys.handle_key_down(virtual_key, Instant::now())
    };
    if let Some(snapshot) = snapshot {
        enqueue_gui_key_snapshot(state, snapshot);
    }
}

#[cfg(windows)]
fn handle_keyboard_key_up(state: &BridgeState, virtual_key: u32) {
    let Ok(mut hotkeys) = state.hotkey_state.lock() else {
        append_probe_log_state(state, "hotkey_state lock poisoned on key up");
        return;
    };
    hotkeys.handle_key_up(virtual_key);
}

#[cfg(windows)]
fn flush_pending_gui_events(
    state: &BridgeState,
    connection: &mut Connection,
) -> Result<(), String> {
    let mut local_queue = VecDeque::new();
    {
        let mut queue = state
            .pending_gui_events
            .lock()
            .map_err(|_| "pending_gui_events lock poisoned".to_owned())?;
        std::mem::swap(&mut *queue, &mut local_queue);
    }

    while let Some(line) = local_queue.pop_front() {
        if let Err(error) = connection
            .writer
            .write_all(line.as_bytes())
            .and_then(|_| connection.writer.write_all(b"\n"))
            .and_then(|_| connection.writer.flush())
        {
            let mut queue = state
                .pending_gui_events
                .lock()
                .map_err(|_| "pending_gui_events lock poisoned after write failure".to_owned())?;
            queue.push_front(line);
            while let Some(remaining) = local_queue.pop_back() {
                queue.push_front(remaining);
            }
            return Err(format!("send queued GUI event failed: {error}"));
        }
        append_probe_log_state(state, &format!("sent queued GUI event {line}"));
    }

    Ok(())
}

#[cfg(windows)]
fn current_process_id() -> u32 {
    unsafe { GetCurrentProcessId() }
}

#[cfg(not(windows))]
fn current_process_id() -> u32 {
    std::process::id()
}

#[cfg(windows)]
fn init_bridge_state(mod_dir: PathBuf, config: BridgeConfig) -> &'static BridgeState {
    BRIDGE_STATE.get_or_init(|| BridgeState::new(mod_dir, config))
}

#[cfg(windows)]
fn main_window_handle() -> Hwnd {
    unsafe { *(MAIN_WINDOW_HANDLE_ADDRESS as *const Hwnd) }
}

#[cfg(windows)]
fn game_window_handle(state: &BridgeState, context: &str) -> Result<Hwnd, String> {
    let cached = state.window_handle.load(Ordering::SeqCst) as Hwnd;
    if !cached.is_null() {
        return Ok(cached);
    }

    let window = main_window_handle();
    if window.is_null() {
        return Err(format!(
            "main window handle is not available before {context}"
        ));
    }

    state.window_handle.store(window as usize, Ordering::SeqCst);
    append_probe_log_state(
        state,
        &format!(
            "cached game window handle from main pointer before {context} hwnd={:p}",
            window
        ),
    );
    Ok(window)
}

#[cfg(windows)]
fn install_get_message_hook(state: &BridgeState) -> Result<(), String> {
    if state.get_message_hook_installed.load(Ordering::SeqCst) {
        return Ok(());
    }

    let window = game_window_handle(state, "hook install")?;

    let thread_id = unsafe { GetWindowThreadProcessId(window, std::ptr::null_mut()) };
    if thread_id == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!(
            "GetWindowThreadProcessId failed with error {error}"
        ));
    }

    let hook = unsafe {
        SetWindowsHookExA(
            WH_GETMESSAGE,
            bridge_get_message_hook,
            std::ptr::null_mut(),
            thread_id,
        )
    };
    if hook.is_null() {
        let error = unsafe { GetLastError() };
        return Err(format!(
            "SetWindowsHookExA(WH_GETMESSAGE) failed with error {error}"
        ));
    }

    state
        .get_message_hook
        .store(hook as usize, Ordering::SeqCst);
    state
        .get_message_hook_installed
        .store(true, Ordering::SeqCst);
    append_probe_log_state(
        state,
        &format!(
            "bridge get-message hook installed hwnd={:p} thread_id={thread_id}",
            window
        ),
    );
    Ok(())
}

#[cfg(windows)]
fn install_message_bridges(state: &BridgeState) -> Result<(), String> {
    install_get_message_hook(state)
}

#[cfg(windows)]
fn log_bridge_message(
    state: &BridgeState,
    source: &str,
    message: u32,
    wparam: Wparam,
    lparam: Lparam,
) {
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_GUI_LOG_FILE,
        &format!(
            "source={source} message=0x{message:04X} wparam=0x{wparam:08X} ({wparam}) lparam=0x{:08X} ({lparam})",
            lparam as u32
        ),
    );
}

#[cfg(windows)]
fn log_console_execution(state: &BridgeState, event: &str) {
    append_timestamped_log(&state.mod_dir, CLIENT_GUI_LOG_FILE, event);
}

#[cfg(windows)]
fn execute_console_line_on_game_thread(state: &BridgeState, line: &CStr) {
    let printable = line.to_string_lossy();
    log_console_execution(state, &format!("execute console_line={printable:?}"));
    let executor: ConsoleLineExecutor =
        unsafe { std::mem::transmute(CONSOLE_LINE_EXECUTOR_ADDRESS) };
    unsafe {
        executor(line.as_ptr());
    }
    log_console_execution(state, &format!("executed console_line={printable:?}"));
}

#[cfg(windows)]
fn read_state_dump_on_game_thread(state: &BridgeState) {
    match std::fs::read_to_string(STATE_DUMP_FILE) {
        Ok(content) => {
            let compact = content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            let text = if compact.is_empty() {
                format!("state_dump file={STATE_DUMP_FILE:?} empty")
            } else {
                format!("state_dump file={STATE_DUMP_FILE:?} {compact}")
            };
            log_console_execution(state, &text);
            enqueue_gui_log_event(state, &text);
        }
        Err(error) => {
            let text = format!("state_dump read failed file={STATE_DUMP_FILE:?} error={error}");
            log_console_execution(state, &text);
            enqueue_gui_log_event(state, &text);
        }
    }
}

#[cfg(windows)]
fn drain_console_queue_on_game_thread(state: &BridgeState) {
    let mut local_queue = VecDeque::new();
    {
        let Ok(mut queue) = state.pending_console_jobs.try_lock() else {
            log_console_execution(state, "execute skipped pending_console_jobs lock busy");
            return;
        };
        std::mem::swap(&mut *queue, &mut local_queue);
    }

    while let Some(job) = local_queue.pop_front() {
        execute_console_line_on_game_thread(state, job.line.as_c_str());
        if job.read_state_after {
            read_state_dump_on_game_thread(state);
        }
    }
}

#[cfg(windows)]
fn mouse_lparam(x: i32, y: i32) -> Lparam {
    (((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF)) as Lparam
}

#[cfg(windows)]
fn post_mouse_message_from_worker(
    state: &BridgeState,
    message: u32,
    wparam: Wparam,
    lparam: Lparam,
) -> Result<(), String> {
    let window = game_window_handle(state, "mouse post")?;

    let posted = unsafe { PostMessageA(window, message, wparam, lparam) };
    if posted == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!(
            "PostMessageA mouse message=0x{message:04X} failed with error {error}"
        ));
    }

    Ok(())
}

#[cfg(windows)]
fn post_mouse_click_messages_from_worker(
    state: &BridgeState,
    job: MouseClickJob,
) -> Result<(), String> {
    let lparam = mouse_lparam(job.x, job.y);
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!("post mouse_click messages left x={} y={}", job.x, job.y),
    );
    post_mouse_message_from_worker(state, WM_MOUSEMOVE, 0, lparam)?;
    thread::sleep(Duration::from_millis(MOUSE_MOVE_SETTLE_MS));
    post_mouse_message_from_worker(state, WM_LBUTTONDOWN, MK_LBUTTON, lparam)?;
    thread::sleep(Duration::from_millis(INPUT_HOLD_MS));
    post_mouse_message_from_worker(state, WM_LBUTTONUP, 0, lparam)?;
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!("posted mouse_click messages left x={} y={}", job.x, job.y),
    );
    Ok(())
}

#[cfg(windows)]
fn send_mouse_click_input_from_worker(
    state: &BridgeState,
    job: MouseClickJob,
) -> Result<(), String> {
    let window = game_window_handle(state, "mouse input")?;

    let mut point = WinPoint { x: job.x, y: job.y };
    let mapped = unsafe { ClientToScreen(window, &mut point) };
    if mapped == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!("ClientToScreen failed with error {error}"));
    }

    let focused = unsafe { SetForegroundWindow(window) };
    if focused == 0 {
        let error = unsafe { GetLastError() };
        append_timestamped_log(
            &state.mod_dir,
            CLIENT_LOG_FILE,
            &format!("SetForegroundWindow before mouse_click input returned 0 error={error}"),
        );
    }
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "send mouse_click input left client_x={} client_y={} screen_x={} screen_y={}",
            job.x, job.y, point.x, point.y
        ),
    );

    let moved = unsafe { SetCursorPos(point.x, point.y) };
    if moved == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!("SetCursorPos failed with error {error}"));
    }

    thread::sleep(Duration::from_millis(MOUSE_MOVE_SETTLE_MS));

    unsafe {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    }
    thread::sleep(Duration::from_millis(INPUT_HOLD_MS));
    unsafe {
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }

    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "sent mouse_click input left client_x={} client_y={} screen_x={} screen_y={}",
            job.x, job.y, point.x, point.y
        ),
    );
    Ok(())
}

#[cfg(windows)]
fn send_key_press_from_worker(state: &BridgeState, job: KeyPressJob) -> Result<(), String> {
    let window = game_window_handle(state, "key press")?;
    let focused = unsafe { SetForegroundWindow(window) };
    if focused == 0 {
        let error = unsafe { GetLastError() };
        append_timestamped_log(
            &state.mod_dir,
            CLIENT_LOG_FILE,
            &format!("SetForegroundWindow before key_press returned 0 error={error}"),
        );
    }

    let job = job.with_mapped_scan_code();
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "send key_press virtual_key=0x{:02X} scan_code=0x{:02X}",
            job.virtual_key, job.scan_code
        ),
    );
    unsafe {
        keybd_event(job.virtual_key, job.scan_code, 0, 0);
    }
    thread::sleep(Duration::from_millis(INPUT_HOLD_MS));
    unsafe {
        keybd_event(job.virtual_key, job.scan_code, KEYEVENTF_KEYUP, 0);
    }
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "sent key_press virtual_key=0x{:02X} scan_code=0x{:02X}",
            job.virtual_key, job.scan_code
        ),
    );
    Ok(())
}

#[cfg(windows)]
fn send_mouse_click_from_worker(state: &BridgeState, job: MouseClickJob) -> Result<(), String> {
    match job.mode {
        MouseClickMode::WindowMessage => post_mouse_click_messages_from_worker(state, job),
        MouseClickMode::SystemInput => send_mouse_click_input_from_worker(state, job),
    }
}

#[cfg(windows)]
fn drain_game_queues_on_game_thread(state: &BridgeState) {
    drain_console_queue_on_game_thread(state);
}

#[cfg(windows)]
fn post_execute_message(state: &BridgeState, queued_len: usize) -> Result<(), String> {
    install_message_bridges(state)?;
    let window = game_window_handle(state, "execute post")?;

    let posted = unsafe { PostMessageA(window, BRIDGE_EXECUTE_MESSAGE, queued_len, 0) };
    if posted == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!("PostMessageA execute failed with error {error}"));
    }

    Ok(())
}

fn state_read_jobs() -> Result<Vec<ConsoleJob>, String> {
    Ok(vec![
        ConsoleJob::new(r#"@GSSetVar(0,"aiprobe_x",GetX(GetLeader()))"#)?,
        ConsoleJob::new(r#"@GSSetVar(0,"aiprobe_y",GetY(GetLeader()))"#)?,
        ConsoleJob::new(r#"@GSSetVar(0,"aiprobe_z",GetZ(GetLeader()))"#)?,
        ConsoleJob::new(r#"@GSSetVar(0,"aiprobe_p0_x",GetX(GetUnitOfPlayer(0,0)))"#)?,
        ConsoleJob::new(r#"@GSSetVar(0,"aiprobe_p0_y",GetY(GetUnitOfPlayer(0,0)))"#)?,
        ConsoleJob::new(r#"@GSSetVar(0,"aiprobe_p0_z",GetZ(GetUnitOfPlayer(0,0)))"#)?,
        ConsoleJob::with_state_read(&format!("Listvar 0 {STATE_DUMP_FILE}"), true)?,
    ])
}

fn parse_mouse_coordinate(name: &str, value: &str) -> Result<i32, String> {
    let coordinate = value
        .parse::<i32>()
        .map_err(|error| format!("mouse_click {name} coordinate is not an integer: {error}"))?;
    if !(0..=32767).contains(&coordinate) {
        return Err(format!(
            "mouse_click {name} coordinate {coordinate} is outside 0..32767"
        ));
    }
    Ok(coordinate)
}

fn parse_mouse_click_job(trimmed: &str) -> Option<Result<MouseClickJob, String>> {
    let mut parts = trimmed.split_whitespace();
    let command = parts.next()?;
    let mode = if command.eq_ignore_ascii_case("mouse_click") {
        MouseClickMode::WindowMessage
    } else if command.eq_ignore_ascii_case("mouse_click_input") {
        MouseClickMode::SystemInput
    } else {
        return None;
    };

    let Some(first) = parts.next() else {
        return Some(Err(
            "mouse_click usage: mouse_click[_input] [left] <client_x> <client_y>".to_owned(),
        ));
    };

    let (x_raw, y_raw) = if first.eq_ignore_ascii_case("left") {
        let Some(x_raw) = parts.next() else {
            return Some(Err(
                "mouse_click usage: mouse_click[_input] [left] <client_x> <client_y>".to_owned(),
            ));
        };
        let Some(y_raw) = parts.next() else {
            return Some(Err(
                "mouse_click usage: mouse_click[_input] [left] <client_x> <client_y>".to_owned(),
            ));
        };
        (x_raw, y_raw)
    } else {
        let Some(y_raw) = parts.next() else {
            return Some(Err(
                "mouse_click usage: mouse_click[_input] [left] <client_x> <client_y>".to_owned(),
            ));
        };
        (first, y_raw)
    };

    if parts.next().is_some() {
        return Some(Err(
            "mouse_click usage: mouse_click[_input] [left] <client_x> <client_y>".to_owned(),
        ));
    }

    Some(
        parse_mouse_coordinate("x", x_raw)
            .and_then(|x| parse_mouse_coordinate("y", y_raw).map(|y| MouseClickJob { mode, x, y })),
    )
}

fn parse_game_action(trimmed: &str) -> Option<GameAction> {
    if trimmed.eq_ignore_ascii_case("cast_first_spell_on_player")
        || trimmed.eq_ignore_ascii_case("cast first spell on player")
        || trimmed.eq_ignore_ascii_case("use 4th spell slot on character")
        || trimmed.eq_ignore_ascii_case("use_4th_spell_slot_on_character")
        || trimmed.eq_ignore_ascii_case("use 4th spell on character")
        || trimmed.eq_ignore_ascii_case("use_4th_spell_on_character")
    {
        Some(GameAction::CastFirstSpellOnPortrait(PortraitTarget::First))
    } else if trimmed.eq_ignore_ascii_case("cast_first_spell_on_player_2")
        || trimmed.eq_ignore_ascii_case("cast first spell on player 2")
    {
        Some(GameAction::CastFirstSpellOnPortrait(PortraitTarget::Second))
    } else if trimmed.eq_ignore_ascii_case("cast_second_spell_on_player")
        || trimmed.eq_ignore_ascii_case("cast second spell on player")
    {
        Some(GameAction::CastSecondSpellOnPortrait(PortraitTarget::First))
    } else if trimmed.eq_ignore_ascii_case("cast_second_spell_on_player_2")
        || trimmed.eq_ignore_ascii_case("cast second spell on player 2")
    {
        Some(GameAction::CastSecondSpellOnPortrait(
            PortraitTarget::Second,
        ))
    } else if trimmed.eq_ignore_ascii_case("follow_player")
        || trimmed.eq_ignore_ascii_case("follow player")
    {
        Some(GameAction::FollowPortrait(PortraitTarget::First))
    } else if trimmed.eq_ignore_ascii_case("follow_player_2")
        || trimmed.eq_ignore_ascii_case("follow player 2")
    {
        Some(GameAction::FollowPortrait(PortraitTarget::Second))
    } else {
        None
    }
}

fn game_jobs_for_text(text: &str) -> Result<GameJobs, String> {
    let trimmed = text.trim();
    if let Some(mouse_click) = parse_mouse_click_job(trimmed) {
        return mouse_click.map(GameJobs::MouseClick);
    }

    if let Some(action) = parse_game_action(trimmed) {
        return Ok(GameJobs::Action(action));
    }

    if trimmed.eq_ignore_ascii_case("read_state") || trimmed.eq_ignore_ascii_case("state") {
        state_read_jobs().map(GameJobs::Console)
    } else {
        Ok(GameJobs::Console(vec![ConsoleJob::new(text)?]))
    }
}

#[cfg(windows)]
fn enqueue_console_jobs(state: &BridgeState, jobs: Vec<ConsoleJob>) -> Result<usize, String> {
    if jobs.is_empty() {
        return Err("no console jobs to enqueue".to_owned());
    }
    let queued_len = {
        let mut queue = state
            .pending_console_jobs
            .lock()
            .map_err(|_| "pending_console_jobs lock poisoned".to_owned())?;
        queue.extend(jobs);
        queue.len()
    };
    post_execute_message(state, queued_len)?;
    Ok(queued_len)
}

#[cfg(windows)]
fn game_client_size(state: &BridgeState) -> Result<(i32, i32), String> {
    let window = game_window_handle(state, "client-size read")?;

    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let read = unsafe { GetClientRect(window, &mut rect) };
    if read == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!("GetClientRect failed with error {error}"));
    }

    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err(format!("invalid client rect width={width} height={height}"));
    }
    Ok((width, height))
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

#[cfg(windows)]
fn scaled_reference_click(target: ReferenceClick, width: i32, height: i32) -> MouseClickJob {
    let (scaled_x, scaled_y) = scaled_reference_point(target, width, height);
    MouseClickJob::input(scaled_x, scaled_y)
}

#[cfg(windows)]
fn run_action_click_step(
    state: &BridgeState,
    command: &'static str,
    target: ReferenceClick,
    width: i32,
    height: i32,
    delayed: bool,
) -> Result<(), String> {
    let click = scaled_reference_click(target, width, height);
    send_mouse_click_from_worker(state, click).map_err(|error| {
        format!(
            "send {command} click failed target={target:?}: {error}; x={} y={}",
            click.x, click.y
        )
    })?;
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "sent {command} click delayed={delayed} target={target:?} x={} y={}",
            click.x, click.y
        ),
    );
    Ok(())
}

#[cfg(windows)]
fn run_action_key_step(
    state: &BridgeState,
    command: &'static str,
    job: KeyPressJob,
    delayed: bool,
) -> Result<(), String> {
    send_key_press_from_worker(state, job).map_err(|error| {
        format!(
            "send {command} key_press failed virtual_key=0x{:02X}: {error}",
            job.virtual_key
        )
    })?;
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "sent {command} key_press delayed={delayed} virtual_key=0x{:02X}",
            job.virtual_key
        ),
    );
    Ok(())
}

#[cfg(windows)]
fn run_action_steps(
    state: &'static BridgeState,
    command: &'static str,
    steps: &'static [ActionStep],
    width: i32,
    height: i32,
    delayed: bool,
) -> Result<(), String> {
    let mut remaining_steps = steps;
    let mut delayed_step = delayed;
    while let Some((step, rest)) = remaining_steps.split_first() {
        match *step {
            ActionStep::KeyPress(job) => run_action_key_step(state, command, job, delayed_step)?,
            ActionStep::Click(target) => {
                run_action_click_step(state, command, target, width, height, delayed_step)?
            }
            ActionStep::SleepMillis(delay_ms) => {
                thread::sleep(Duration::from_millis(delay_ms));
                delayed_step = true;
            }
        }
        remaining_steps = rest;
    }
    Ok(())
}

#[cfg(windows)]
fn run_action_sequence(
    state: &'static BridgeState,
    command: &'static str,
    steps: &'static [ActionStep],
) -> Result<(), String> {
    let (client_width, client_height) = game_client_size(state)?;
    append_timestamped_log(
        &state.mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "run {command} sequence on worker client_width={client_width} client_height={client_height} step_count={}",
            steps.len()
        ),
    );

    run_action_steps(state, command, steps, client_width, client_height, false)
}

#[cfg(windows)]
fn run_game_action(state: &'static BridgeState, action: GameAction) -> Result<(), String> {
    run_action_sequence(state, action.command(), action.sequence())
}

#[cfg(windows)]
unsafe extern "system" fn bridge_get_message_hook(
    code: c_int,
    wparam: Wparam,
    lparam: Lparam,
) -> Lresult {
    if code >= 0 && lparam != 0 {
        let msg = unsafe { &mut *(lparam as *mut WinMsg) };
        if msg.message == BRIDGE_EXECUTE_MESSAGE {
            if let Some(state) = BRIDGE_STATE.get() {
                state
                    .window_handle
                    .store(msg.hwnd as usize, Ordering::SeqCst);
                let hook_remove = wparam != 0;
                log_bridge_message(
                    state,
                    if hook_remove {
                        "WH_GETMESSAGE_REMOVE"
                    } else {
                        "WH_GETMESSAGE_PEEK"
                    },
                    msg.message,
                    msg.wparam,
                    msg.lparam,
                );
                if msg.message == BRIDGE_EXECUTE_MESSAGE && hook_remove {
                    drain_game_queues_on_game_thread(state);
                    msg.message = WM_NULL;
                    msg.wparam = 0;
                    msg.lparam = 0;
                }
            }
        }
    }

    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(windows)]
unsafe extern "system" fn bridge_keyboard_hook(
    code: c_int,
    wparam: Wparam,
    lparam: Lparam,
) -> Lresult {
    if code >= 0 && lparam != 0 {
        let event = unsafe { &*(lparam as *const KbdLlHookStruct) };
        if let Some(state) = BRIDGE_STATE.get() {
            match wparam {
                WM_KEYDOWN | WM_SYSKEYDOWN => handle_keyboard_key_down(state, event.vk_code),
                WM_KEYUP | WM_SYSKEYUP => handle_keyboard_key_up(state, event.vk_code),
                _ => {}
            }
        }
    }

    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(windows)]
fn open_connection(state: &BridgeState) -> Result<Connection, String> {
    let server_addr = state.config.server_addr.as_str();
    let stream = TcpStream::connect(server_addr)
        .map_err(|error| format!("connect {server_addr} failed: {error}"))?;
    stream
        .set_nodelay(true)
        .map_err(|error| format!("set_nodelay failed: {error}"))?;

    let reader_stream = stream
        .try_clone()
        .map_err(|error| format!("try_clone failed: {error}"))?;
    reader_stream
        .set_read_timeout(Some(SOCKET_POLL_INTERVAL))
        .map_err(|error| format!("set_read_timeout failed: {error}"))?;

    let mut connection = Connection {
        reader: BufReader::new(reader_stream),
        writer: BufWriter::new(stream),
    };
    let mod_path = state.mod_dir.to_string_lossy();
    let hello = HelloEvent {
        kind: "hello",
        plugin: PLUGIN_NAME_TEXT,
        version: PLUGIN_VERSION_TEXT,
        pid: current_process_id(),
        mod_path: mod_path.as_ref(),
    };
    let line = send_json_line(&mut connection.writer, &hello)
        .map_err(|error| format!("send hello failed: {error}"))?;
    append_probe_log_state(
        state,
        &format!("connected to GUI server {server_addr} hello={line}"),
    );
    Ok(connection)
}

fn process_send_string_line(
    mod_dir: &Path,
    writer: &mut BufWriter<TcpStream>,
    line: &str,
) -> Result<(String, String), String> {
    append_timestamped_log(mod_dir, CLIENT_LOG_FILE, line);

    let command: SendStringCommand = serde_json::from_str(line)
        .map_err(|error| format!("parse command failed: {error}; raw={line}"))?;
    if command.kind != "send_string" {
        return Err(format!(
            "unsupported command type={} raw={line}",
            command.kind
        ));
    }

    let ack_text = format!("accepted command: {}", command.text);
    let ack = LogEvent {
        kind: "log",
        text: &ack_text,
    };
    let sent = send_json_line(writer, &ack).map_err(|error| format!("send ack failed: {error}"))?;
    Ok((sent, command.text))
}

#[cfg(windows)]
fn handle_server_line(
    state: &'static BridgeState,
    connection: &mut Connection,
    line: &str,
) -> Result<(), String> {
    let (sent, command_text) =
        process_send_string_line(&state.mod_dir, &mut connection.writer, line)?;
    append_probe_log_state(state, &format!("sent ack {sent}"));
    match game_jobs_for_text(&command_text)? {
        GameJobs::Console(jobs) => {
            let job_count = jobs.len();
            match enqueue_console_jobs(state, jobs) {
                Ok(queued_len) => {
                    append_timestamped_log(
                        &state.mod_dir,
                        CLIENT_LOG_FILE,
                        &format!(
                            "queued console jobs job_count={job_count} queued_len={queued_len} line={command_text:?}"
                        ),
                    );
                    Ok(())
                }
                Err(error) => Err(format!(
                    "queue console jobs failed: {error}; line={command_text:?}"
                )),
            }
        }
        GameJobs::MouseClick(job) => {
            let x = job.x;
            let y = job.y;
            match send_mouse_click_from_worker(state, job) {
                Ok(()) => {
                    append_timestamped_log(
                        &state.mod_dir,
                        CLIENT_LOG_FILE,
                        &format!("sent mouse_click from worker x={x} y={y}"),
                    );
                    Ok(())
                }
                Err(error) => Err(format!(
                    "send mouse_click from worker failed: {error}; x={x} y={y}"
                )),
            }
        }
        GameJobs::Action(action) => run_game_action(state, action),
    }
}

#[cfg(windows)]
fn bridge_worker_loop(state: &'static BridgeState) {
    append_probe_log_state(
        state,
        &format!(
            "bridge worker starting server={} pid={}",
            state.config.server_addr,
            current_process_id()
        ),
    );

    let mut connection: Option<Connection> = None;
    let mut next_connect_attempt = Instant::now();
    let mut last_connect_error: Option<String> = None;

    loop {
        if connection.is_none() && Instant::now() >= next_connect_attempt {
            match open_connection(state) {
                Ok(new_connection) => {
                    last_connect_error = None;
                    connection = Some(new_connection);
                }
                Err(error) => {
                    if last_connect_error.as_deref() != Some(error.as_str()) {
                        append_probe_log_state(state, &error);
                        last_connect_error = Some(error);
                    }
                    next_connect_attempt = Instant::now() + RECONNECT_INTERVAL;
                }
            }
        }

        let Some(active_connection) = connection.as_mut() else {
            thread::sleep(SOCKET_POLL_INTERVAL);
            continue;
        };
        if let Err(error) = flush_pending_gui_events(state, active_connection) {
            append_probe_log_state(state, &error);
            connection = None;
            next_connect_attempt = Instant::now() + RECONNECT_INTERVAL;
            continue;
        }

        let mut line = String::new();
        match active_connection.reader.read_line(&mut line) {
            Ok(0) => {
                append_probe_log_state(state, "GUI connection closed");
                connection = None;
                next_connect_attempt = Instant::now() + RECONNECT_INTERVAL;
            }
            Ok(_) => {
                trim_line_endings(&mut line);
                if line.is_empty() {
                    continue;
                }
                if let Err(error) = handle_server_line(state, active_connection, &line) {
                    append_probe_log_state(state, &error);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) => {
                append_probe_log_state(state, &format!("GUI read failed: {error}"));
                connection = None;
                next_connect_attempt = Instant::now() + RECONNECT_INTERVAL;
            }
        }
    }
}

#[cfg(windows)]
fn keyboard_hook_module_handle() -> Result<*mut c_void, String> {
    let mut module = std::ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let result = unsafe {
        GetModuleHandleExA(
            flags,
            bridge_keyboard_hook as *const () as *const c_char,
            &mut module,
        )
    };
    if result == 0 || module.is_null() {
        let error = unsafe { GetLastError() };
        return Err(format!(
            "GetModuleHandleExA(bridge_keyboard_hook) failed with error {error}"
        ));
    }
    Ok(module)
}

#[cfg(windows)]
fn keyboard_hook_loop(state: &'static BridgeState) {
    let module = match keyboard_hook_module_handle() {
        Ok(module) => module,
        Err(error) => {
            append_probe_log_state(state, &error);
            state
                .keyboard_hook_thread_started
                .store(false, Ordering::SeqCst);
            return;
        }
    };
    let hook = unsafe { SetWindowsHookExA(WH_KEYBOARD_LL, bridge_keyboard_hook, module, 0) };
    if hook.is_null() {
        let error = unsafe { GetLastError() };
        append_probe_log_state(
            state,
            &format!("SetWindowsHookExA(WH_KEYBOARD_LL) failed with error {error}"),
        );
        state
            .keyboard_hook_thread_started
            .store(false, Ordering::SeqCst);
        return;
    }

    state.keyboard_hook.store(hook as usize, Ordering::SeqCst);
    append_probe_log_state(
        state,
        &format!("keyboard low-level hook installed hook={hook:p}"),
    );

    let mut message = unsafe { std::mem::zeroed::<WinMsg>() };
    loop {
        let result = unsafe { GetMessageA(&mut message, std::ptr::null_mut(), 0, 0) };
        if result > 0 {
            continue;
        }
        if result == 0 {
            append_probe_log_state(state, "keyboard hook message loop ended");
        } else {
            let error = unsafe { GetLastError() };
            append_probe_log_state(
                state,
                &format!("keyboard hook GetMessageA failed error={error}"),
            );
        }
        state.keyboard_hook.store(0, Ordering::SeqCst);
        state
            .keyboard_hook_thread_started
            .store(false, Ordering::SeqCst);
        break;
    }
}

#[cfg(windows)]
fn start_keyboard_hook_thread(state: &'static BridgeState) {
    if state
        .keyboard_hook_thread_started
        .swap(true, Ordering::SeqCst)
    {
        return;
    }

    if let Err(error) = thread::Builder::new()
        .name("ai-probe-keyboard-hook".to_owned())
        .spawn(move || keyboard_hook_loop(state))
    {
        state
            .keyboard_hook_thread_started
            .store(false, Ordering::SeqCst);
        append_probe_log_state(
            state,
            &format!("spawn keyboard hook thread failed: {error}"),
        );
    }
}

#[cfg(windows)]
fn start_bridge_worker(mod_dir: PathBuf, config: BridgeConfig) {
    let state = init_bridge_state(mod_dir, config);
    start_keyboard_hook_thread(state);
    if BRIDGE_WORKER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    thread::spawn(move || bridge_worker_loop(state));
}

#[cfg(not(windows))]
fn start_bridge_worker(_mod_dir: PathBuf, _config: BridgeConfig) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::net::TcpListener;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(label: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        path.push(format!(
            "ai_probe_plugin_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }

    #[test]
    fn bridge_config_defaults_to_local_gui_server() {
        let config = parse_bridge_config("").expect("parse empty config");
        assert_eq!(config.server_addr, DEFAULT_GUI_SERVER_ADDR);
    }

    #[test]
    fn bridge_config_accepts_ip_and_port() {
        let config = parse_bridge_config(
            r#"
            # GUI server on the host machine
            ip = 192.168.122.1
            port = 8400
            "#,
        )
        .expect("parse ip and port config");
        assert_eq!(config.server_addr, "192.168.122.1:8400");
    }

    #[test]
    fn bridge_config_accepts_server_addr_alias() {
        let config =
            parse_bridge_config("server = 10.0.2.2:8400").expect("parse direct server address");
        assert_eq!(config.server_addr, "10.0.2.2:8400");
    }

    #[test]
    fn bridge_config_requires_ip_and_port_together() {
        let error = parse_bridge_config("ip=192.168.122.1").expect_err("missing port should fail");
        assert!(error.contains("port is required"), "{error}");
    }

    #[test]
    fn hotkey_state_normalizes_relevant_keys() {
        assert_eq!(KeyName::from_virtual_key(VK_CONTROL), Some(KeyName::Ctrl));
        assert_eq!(KeyName::from_virtual_key(VK_LCONTROL), Some(KeyName::Ctrl));
        assert_eq!(KeyName::from_virtual_key(VK_RCONTROL), Some(KeyName::Ctrl));
        assert_eq!(KeyName::from_virtual_key(VK_MENU), Some(KeyName::Alt));
        assert_eq!(KeyName::from_virtual_key(VK_LMENU), Some(KeyName::Alt));
        assert_eq!(KeyName::from_virtual_key(VK_RMENU), Some(KeyName::Alt));
        assert_eq!(KeyName::from_virtual_key(VK_P), Some(KeyName::P));
        assert_eq!(KeyName::from_virtual_key(VK_O), Some(KeyName::O));
        assert_eq!(KeyName::from_virtual_key(VK_J), Some(KeyName::J));
        assert_eq!(KeyName::from_virtual_key(b'L' as u32), None);
    }

    #[test]
    fn hotkey_state_emits_key_snapshot_on_key_down() {
        let mut state = HotkeyState::default();
        let now = Instant::now();
        state
            .handle_key_down(VK_CONTROL, now)
            .expect("ctrl snapshot");
        state
            .handle_key_down(VK_MENU, now + Duration::from_millis(10))
            .expect("alt snapshot");

        let snapshot = state
            .handle_key_down(VK_O, now + Duration::from_millis(20))
            .expect("o snapshot");

        assert_eq!(snapshot.trigger, KeyName::O);
        assert_eq!(snapshot.trigger_vk, VK_O);
        assert_eq!(snapshot.keys, vec![KeyName::Ctrl, KeyName::Alt, KeyName::O]);
        assert!(!snapshot.repeat);
        assert_eq!(
            serde_json::to_string(&snapshot).expect("serialize snapshot"),
            r#"{"type":"key_snapshot","trigger":"O","trigger_vk":79,"keys":["CTRL","ALT","O"],"repeat":false}"#
        );
    }

    #[test]
    fn hotkey_state_reports_repeats_without_refreshing_press_time() {
        let mut state = HotkeyState::default();
        let now = Instant::now();
        state.handle_key_down(VK_O, now).expect("first o snapshot");

        let snapshot = state
            .handle_key_down(VK_O, now + Duration::from_millis(10))
            .expect("repeat o snapshot");

        assert!(snapshot.repeat);
        assert_eq!(snapshot.keys, vec![KeyName::O]);
        assert_eq!(
            state.pressed.get(&KeyName::O).map(|key| key.pressed_at),
            Some(now)
        );
    }

    #[test]
    fn hotkey_state_removes_key_on_key_up_without_snapshot() {
        let mut state = HotkeyState::default();
        let now = Instant::now();
        state
            .handle_key_down(VK_CONTROL, now)
            .expect("ctrl snapshot");
        state.handle_key_up(VK_CONTROL);

        let snapshot = state
            .handle_key_down(VK_O, now + Duration::from_millis(10))
            .expect("o snapshot");

        assert_eq!(snapshot.keys, vec![KeyName::O]);
    }

    #[test]
    fn hotkey_state_keeps_normalized_modifier_until_all_sources_release() {
        let mut state = HotkeyState::default();
        let now = Instant::now();
        state
            .handle_key_down(VK_LCONTROL, now)
            .expect("left ctrl snapshot");
        let repeat = state
            .handle_key_down(VK_RCONTROL, now + Duration::from_millis(1))
            .expect("right ctrl snapshot");
        assert!(repeat.repeat);

        state.handle_key_up(VK_LCONTROL);
        let snapshot = state
            .handle_key_down(VK_O, now + Duration::from_millis(2))
            .expect("o snapshot");
        assert_eq!(snapshot.keys, vec![KeyName::Ctrl, KeyName::O]);

        state.handle_key_up(VK_RCONTROL);
        let snapshot = state
            .handle_key_down(VK_J, now + Duration::from_millis(3))
            .expect("j snapshot");
        assert_eq!(snapshot.keys, vec![KeyName::O, KeyName::J]);
    }

    #[test]
    fn hotkey_state_purges_stale_keys_lazily_on_next_key_down() {
        let mut state = HotkeyState::default();
        let now = Instant::now();
        state
            .handle_key_down(VK_CONTROL, now)
            .expect("ctrl snapshot");
        state.handle_key_down(VK_MENU, now).expect("alt snapshot");

        let snapshot = state
            .handle_key_down(VK_J, now + HOTKEY_STALE_TIMEOUT + Duration::from_millis(1))
            .expect("j snapshot");

        assert_eq!(snapshot.keys, vec![KeyName::J]);
        assert_eq!(state.pressed.len(), 1);
        assert!(state.source_keys.values().all(|&name| name == KeyName::J));
    }

    #[test]
    fn process_send_string_line_acknowledges_and_logs() {
        let mod_dir = temp_test_dir("ack");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
        let addr = listener.local_addr().expect("listener addr");
        let client_stream = TcpStream::connect(addr).expect("connect client");
        let (server_stream, _) = listener.accept().expect("accept client");

        let mut writer = BufWriter::new(server_stream);
        let mut client_reader =
            BufReader::new(client_stream.try_clone().expect("clone client stream"));
        let line = r#"{"type":"send_string","text":"hello"}"#;

        let (ack, console_line) =
            process_send_string_line(&mod_dir, &mut writer, line).expect("process send_string");
        assert_eq!(console_line, "hello");
        assert_eq!(ack, r#"{"type":"log","text":"accepted command: hello"}"#);

        let mut received = String::new();
        client_reader
            .read_line(&mut received)
            .expect("read ack line");
        trim_line_endings(&mut received);
        assert_eq!(received, ack);

        let client_log =
            fs::read_to_string(mod_dir.join(CLIENT_LOG_FILE)).expect("read client.log");
        assert!(client_log.contains(line));

        let _ = fs::remove_dir_all(mod_dir);
    }

    #[test]
    fn reference_points_scale_to_800_by_600_client() {
        assert_eq!(
            scaled_reference_point(ReferenceClick::FollowAction, 800, 600),
            (19, 491)
        );
        assert_eq!(
            scaled_reference_point(ReferenceClick::FirstCharacterPortrait, 800, 600),
            (388, 556)
        );
        assert_eq!(
            scaled_reference_point(ReferenceClick::SecondCharacterPortrait, 800, 600),
            (413, 556)
        );
    }

    #[test]
    fn read_state_text_expands_to_probe_jobs() {
        let jobs = match game_jobs_for_text("read_state").expect("build read_state jobs") {
            GameJobs::Console(jobs) => jobs,
            GameJobs::MouseClick(_) | GameJobs::Action(_) => {
                panic!("read_state must expand to console jobs")
            }
        };
        assert_eq!(jobs.len(), 7);
        assert_eq!(
            jobs.first()
                .expect("first job")
                .line
                .as_c_str()
                .to_str()
                .expect("utf8"),
            r#"@GSSetVar(0,"aiprobe_x",GetX(GetLeader()))"#
        );
        let last = jobs.last().expect("last job");
        assert!(last.read_state_after);
        assert_eq!(
            last.line.as_c_str().to_str().expect("utf8"),
            "Listvar 0 ai_probe_state.txt"
        );
    }

    #[test]
    fn mouse_click_text_expands_to_mouse_job() {
        let job =
            match game_jobs_for_text("mouse_click left 320 240").expect("build mouse click job") {
                GameJobs::MouseClick(job) => job,
                GameJobs::Console(_) | GameJobs::Action(_) => {
                    panic!("mouse_click must expand to a mouse job")
                }
            };
        assert_eq!(job.mode, MouseClickMode::WindowMessage);
        assert_eq!(job.x, 320);
        assert_eq!(job.y, 240);
    }

    #[test]
    fn mouse_click_input_text_expands_to_system_input_job() {
        let job = match game_jobs_for_text("mouse_click_input 320 240")
            .expect("build mouse click input job")
        {
            GameJobs::MouseClick(job) => job,
            GameJobs::Console(_) | GameJobs::Action(_) => {
                panic!("mouse_click_input must expand to a mouse job")
            }
        };
        assert_eq!(job, MouseClickJob::input(320, 240));
    }

    #[test]
    fn named_action_text_expands_to_action_jobs() {
        for (text, expected_action) in [
            (
                "cast_first_spell_on_player",
                GameAction::CastFirstSpellOnPortrait(PortraitTarget::First),
            ),
            (
                "cast_first_spell_on_player_2",
                GameAction::CastFirstSpellOnPortrait(PortraitTarget::Second),
            ),
            (
                "cast_second_spell_on_player",
                GameAction::CastSecondSpellOnPortrait(PortraitTarget::First),
            ),
            (
                "cast_second_spell_on_player_2",
                GameAction::CastSecondSpellOnPortrait(PortraitTarget::Second),
            ),
            (
                "follow_player",
                GameAction::FollowPortrait(PortraitTarget::First),
            ),
            (
                "follow_player_2",
                GameAction::FollowPortrait(PortraitTarget::Second),
            ),
        ] {
            match game_jobs_for_text(text).expect("build named action job") {
                GameJobs::Action(action) => assert_eq!(action, expected_action),
                GameJobs::Console(_) | GameJobs::MouseClick(_) => {
                    panic!("{text} must expand to an action job")
                }
            }
        }
    }

    #[test]
    fn actions_are_key_delay_portrait_sequences() {
        for (action, expected_sequence) in [
            (
                GameAction::CastFirstSpellOnPortrait(PortraitTarget::First),
                CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE,
            ),
            (
                GameAction::CastFirstSpellOnPortrait(PortraitTarget::Second),
                CAST_FIRST_SPELL_ON_SECOND_PORTRAIT_SEQUENCE,
            ),
            (
                GameAction::CastSecondSpellOnPortrait(PortraitTarget::First),
                CAST_SECOND_SPELL_ON_FIRST_PORTRAIT_SEQUENCE,
            ),
            (
                GameAction::CastSecondSpellOnPortrait(PortraitTarget::Second),
                CAST_SECOND_SPELL_ON_SECOND_PORTRAIT_SEQUENCE,
            ),
            (
                GameAction::FollowPortrait(PortraitTarget::First),
                FOLLOW_FIRST_PORTRAIT_SEQUENCE,
            ),
            (
                GameAction::FollowPortrait(PortraitTarget::Second),
                FOLLOW_SECOND_PORTRAIT_SEQUENCE,
            ),
        ] {
            assert_eq!(action.sequence(), expected_sequence);
        }
    }

    #[test]
    fn spell_actions_use_spell_number_hotkeys() {
        assert!(matches!(
            CAST_FIRST_SPELL_ON_FIRST_PORTRAIT_SEQUENCE.first(),
            Some(ActionStep::KeyPress(KeyPressJob {
                virtual_key: b'1',
                ..
            }))
        ));
        assert!(matches!(
            CAST_SECOND_SPELL_ON_FIRST_PORTRAIT_SEQUENCE.first(),
            Some(ActionStep::KeyPress(KeyPressJob {
                virtual_key: b'2',
                ..
            }))
        ));
    }

    #[test]
    fn legacy_fourth_spell_text_expands_to_first_portrait_first_spell_action_job() {
        match game_jobs_for_text("Use 4th spell slot on character")
            .expect("build use fourth spell slot job")
        {
            GameJobs::Action(GameAction::CastFirstSpellOnPortrait(PortraitTarget::First)) => {}
            GameJobs::Action(other) => panic!("legacy spell alias mapped to {other:?}"),
            GameJobs::Console(_) | GameJobs::MouseClick(_) => {
                panic!("legacy spell alias must expand to an action job")
            }
        }
    }

    #[test]
    fn mouse_click_rejects_out_of_range_coordinates() {
        let error = match game_jobs_for_text("mouse_click -1 240") {
            Err(error) => error,
            Ok(_) => panic!("negative coordinates must be rejected"),
        };
        assert!(error.contains("outside 0..32767"), "{error}");
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn EntryBeforePatch(mod_path: *const c_char) -> c_int {
    append_probe_log_ptr(mod_path, "EntryBeforePatch");
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn EntryAfterPatch(mod_path: *const c_char) -> c_int {
    let mod_dir = mod_dir_from_ptr(mod_path);
    let config = match load_bridge_config(&mod_dir) {
        Ok(config) => config,
        Err(error) => {
            append_timestamped_log(&mod_dir, AI_PROBE_LOG_FILE, &error);
            BridgeConfig::default()
        }
    };
    append_timestamped_log(&mod_dir, AI_PROBE_LOG_FILE, "EntryAfterPatch");
    append_timestamped_log(
        &mod_dir,
        AI_PROBE_LOG_FILE,
        &format!(
            "bridge config file={} server={} pid={}",
            BRIDGE_CONFIG_FILE,
            config.server_addr,
            current_process_id()
        ),
    );
    append_timestamped_log(
        &mod_dir,
        CLIENT_LOG_FILE,
        &format!(
            "bridge client worker configured server={}",
            config.server_addr
        ),
    );
    append_timestamped_log(
        &mod_dir,
        CLIENT_GUI_LOG_FILE,
        &format!(
            "bridge GUI-thread log initialized execute_message=0x{BRIDGE_EXECUTE_MESSAGE:04X}"
        ),
    );
    start_bridge_worker(mod_dir, config);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn AddonMustReloadConfig() -> bool {
    false
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn GetPluginVersion() -> *const c_char {
    PLUGIN_VERSION.as_ptr().cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn GetPluginName() -> *const c_char {
    PLUGIN_NAME.as_ptr().cast()
}
