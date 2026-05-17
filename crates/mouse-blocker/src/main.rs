use std::env;
use std::fmt;

const MOUSE_BLOCK_DURATION_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Config {
    blocker_key: KeyBinding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyBinding {
    name: &'static str,
    windows_virtual_key: u16,
}

impl KeyBinding {
    const fn new(name: &'static str, windows_virtual_key: u16) -> Self {
        Self {
            name,
            windows_virtual_key,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ConfigError {
    HelpRequested,
    MissingKey,
    MissingKeyValue,
    UnexpectedArgument(String),
    UnsupportedKey(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HelpRequested => write!(formatter, "help requested"),
            Self::MissingKey => write!(formatter, "missing required --key <letter>"),
            Self::MissingKeyValue => write!(formatter, "--key requires a value"),
            Self::UnexpectedArgument(argument) => {
                write!(formatter, "unexpected argument {argument:?}")
            }
            Self::UnsupportedKey(key) => write!(
                formatter,
                "unsupported blocker key {key:?}; expected a single ASCII letter or digit"
            ),
        }
    }
}

fn parse_config<I, S>(args: I) -> Result<Config, ConfigError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut args = args.into_iter();
    let mut blocker_key = None;

    while let Some(argument) = args.next() {
        let argument = argument.as_ref();
        match argument {
            "-h" | "--help" => return Err(ConfigError::HelpRequested),
            "--key" => {
                let Some(value) = args.next() else {
                    return Err(ConfigError::MissingKeyValue);
                };
                blocker_key = Some(parse_key_binding(value.as_ref())?);
            }
            _ if argument.starts_with("--key=") => {
                blocker_key = Some(parse_key_binding(&argument["--key=".len()..])?);
            }
            _ => return Err(ConfigError::UnexpectedArgument(argument.to_owned())),
        }
    }

    let Some(blocker_key) = blocker_key else {
        return Err(ConfigError::MissingKey);
    };

    Ok(Config { blocker_key })
}

fn parse_key_binding(value: &str) -> Result<KeyBinding, ConfigError> {
    let trimmed = value.trim();
    let mut chars = trimmed.chars();
    let Some(character) = chars.next() else {
        return Err(ConfigError::UnsupportedKey(trimmed.to_owned()));
    };
    if chars.next().is_some() || !character.is_ascii_alphanumeric() {
        return Err(ConfigError::UnsupportedKey(trimmed.to_owned()));
    }

    let upper = character.to_ascii_uppercase();
    let windows_virtual_key = upper as u16;
    let name = key_name(upper).ok_or_else(|| ConfigError::UnsupportedKey(trimmed.to_owned()))?;
    Ok(KeyBinding::new(name, windows_virtual_key))
}

fn key_name(character: char) -> Option<&'static str> {
    match character {
        'A' => Some("A"),
        'B' => Some("B"),
        'C' => Some("C"),
        'D' => Some("D"),
        'E' => Some("E"),
        'F' => Some("F"),
        'G' => Some("G"),
        'H' => Some("H"),
        'I' => Some("I"),
        'J' => Some("J"),
        'K' => Some("K"),
        'L' => Some("L"),
        'M' => Some("M"),
        'N' => Some("N"),
        'O' => Some("O"),
        'P' => Some("P"),
        'Q' => Some("Q"),
        'R' => Some("R"),
        'S' => Some("S"),
        'T' => Some("T"),
        'U' => Some("U"),
        'V' => Some("V"),
        'W' => Some("W"),
        'X' => Some("X"),
        'Y' => Some("Y"),
        'Z' => Some("Z"),
        '0' => Some("0"),
        '1' => Some("1"),
        '2' => Some("2"),
        '3' => Some("3"),
        '4' => Some("4"),
        '5' => Some("5"),
        '6' => Some("6"),
        '7' => Some("7"),
        '8' => Some("8"),
        '9' => Some("9"),
        _ => None,
    }
}

fn print_usage(program: &str) {
    eprintln!("usage: {program} --key <letter-or-digit>");
    eprintln!("example: {program} --key g");
    eprintln!(
        "press the blocker key to swallow mouse input for 5 seconds inside this Windows session"
    );
}

fn main() {
    let mut args = env::args();
    let program = args.next().unwrap_or_else(|| "mouse-blocker".to_owned());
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

    if let Err(error) = run(config) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn run(config: Config) -> Result<(), String> {
    windows::run(config)
}

#[cfg(not(windows))]
fn run(_config: Config) -> Result<(), String> {
    Err("mouse-blocker only runs on Windows".to_owned())
}

#[cfg(windows)]
mod windows {
    use super::{Config, KeyBinding, MOUSE_BLOCK_DURATION_MS};
    use std::mem::MaybeUninit;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
        LLKHF_UP, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    static BLOCKER_KEY: AtomicU16 = AtomicU16::new(0);
    static BLOCK_STARTED_TICK_MS: AtomicU64 = AtomicU64::new(0);
    static BLOCK_UNTIL_TICK_MS: AtomicU64 = AtomicU64::new(0);
    static BLOCKER_KEY_DOWN: AtomicBool = AtomicBool::new(false);

    pub fn run(config: Config) -> Result<(), String> {
        BLOCKER_KEY.store(config.blocker_key.windows_virtual_key, Ordering::Relaxed);
        println!(
            "mouse-blocker running; press {} to swallow mouse input for 5 seconds; Ctrl+C exits",
            config.blocker_key.name
        );

        let keyboard_hook = HookGuard::install(WH_KEYBOARD_LL, Some(keyboard_proc))?;
        let mouse_hook = HookGuard::install(WH_MOUSE_LL, Some(mouse_proc))?;
        message_loop();
        drop(mouse_hook);
        drop(keyboard_hook);
        Ok(())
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
        let blocker_key = BLOCKER_KEY.load(Ordering::Relaxed) as u32;
        if keyboard.vkCode == blocker_key && keyboard.flags & LLKHF_INJECTED == 0 {
            match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => arm_timeout(),
                WM_KEYUP | WM_SYSKEYUP => mark_key_released(),
                _ if keyboard.flags & LLKHF_UP != 0 => mark_key_released(),
                _ => {}
            }
        }

        unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam != 0 && mouse_block_is_active() {
            let _mouse = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            return 1;
        }

        unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
    }

    fn arm_timeout() {
        if BLOCKER_KEY_DOWN.swap(true, Ordering::Relaxed) {
            return;
        }
        let now = tick_count_ms();
        BLOCK_STARTED_TICK_MS.store(now, Ordering::Relaxed);
        BLOCK_UNTIL_TICK_MS.store(
            now.saturating_add(MOUSE_BLOCK_DURATION_MS),
            Ordering::Relaxed,
        );
    }

    fn mark_key_released() {
        BLOCKER_KEY_DOWN.store(false, Ordering::Relaxed);
    }

    fn mouse_block_is_active() -> bool {
        let block_until = BLOCK_UNTIL_TICK_MS.load(Ordering::Relaxed);
        if block_until == 0 {
            return false;
        }
        let now = tick_count_ms();
        if now < block_until {
            return true;
        }
        BLOCK_UNTIL_TICK_MS.store(0, Ordering::Relaxed);
        BLOCK_STARTED_TICK_MS.store(0, Ordering::Relaxed);
        false
    }

    fn tick_count_ms() -> u64 {
        unsafe { GetTickCount64() }
    }

    #[allow(dead_code)]
    fn block_started_tick_ms() -> u64 {
        BLOCK_STARTED_TICK_MS.load(Ordering::Relaxed)
    }

    #[allow(dead_code)]
    fn configured_key() -> KeyBinding {
        let virtual_key = BLOCKER_KEY.load(Ordering::Relaxed);
        KeyBinding::new("configured", virtual_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_from_separate_argument() {
        assert_eq!(
            parse_config(["--key", "g"]),
            Ok(Config {
                blocker_key: KeyBinding::new("G", b'G' as u16),
            })
        );
    }

    #[test]
    fn parses_key_from_equals_argument() {
        assert_eq!(
            parse_config(["--key=7"]),
            Ok(Config {
                blocker_key: KeyBinding::new("7", b'7' as u16),
            })
        );
    }

    #[test]
    fn rejects_missing_key() {
        assert_eq!(
            parse_config(std::iter::empty::<&str>()),
            Err(ConfigError::MissingKey)
        );
    }

    #[test]
    fn rejects_modifier_name() {
        assert_eq!(
            parse_config(["--key", "alt"]),
            Err(ConfigError::UnsupportedKey("alt".to_owned()))
        );
    }

    #[test]
    fn block_duration_is_five_seconds() {
        assert_eq!(MOUSE_BLOCK_DURATION_MS, 5_000);
    }
}
