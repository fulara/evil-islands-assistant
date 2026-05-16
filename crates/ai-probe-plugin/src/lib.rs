use std::ffi::{CStr, c_char, c_int};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(windows)]
use std::ffi::{CString, c_void};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

const PLUGIN_NAME: &[u8] = b"AI Opponent Probe\0";
const PLUGIN_VERSION: &[u8] = b"0.6.0\0";

#[cfg(windows)]
const MAX_PATH: usize = 260;


#[cfg(windows)]
static RESAMPLE_THREAD_STARTED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
const CODE_PROBES: &[(&str, usize, usize)] = &[
    ("example_start_zone_patch", 0x004A5D17, 16),
    ("example_pk_patch", 0x00554144, 16),
    ("addon_hook_win_main", 0x006EC301, 16),
    ("addon_allow_scripts_in_main_menu", 0x0057C69F, 16),
    ("lua_get_perk_price_0", 0x00527FF0, 16),
    ("lua_get_perk_price_1", 0x00528050, 16),
    ("lua_get_modified_damage_0", 0x00523D30, 16),
    ("lua_get_modified_damage_1", 0x005285D0, 16),
    ("lua_recalc_unit_stats_0", 0x00523E80, 16),
    ("lua_recalc_unit_stats_1", 0x00523F50, 16),
    ("lua_recalc_unit_stats_2", 0x00523E00, 16),
    ("lua_regenerate_hp_mp", 0x00523740, 16),
    ("lua_calc_running_mana_cost", 0x00548315, 16),
    ("lua_calc_attack_params_0", 0x00555BA8, 16),
    ("lua_calc_attack_params_1", 0x00538B74, 16),
    ("lua_calc_attack_params_2", 0x00554139, 16),
];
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
struct ModuleInfo {
    base_of_dll: *mut c_void,
    size_of_image: u32,
    entry_point: *mut c_void,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(system_time: *mut WinSystemTime);
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetModuleHandleA(module_name: *const c_char) -> *mut c_void;
    fn GetModuleFileNameA(module: *mut c_void, filename: *mut c_char, size: u32) -> u32;
    fn GetCurrentDirectoryA(buffer_length: u32, buffer: *mut c_char) -> u32;
    fn Sleep(milliseconds: u32);
    fn CreateThread(
        thread_attributes: *const c_void,
        stack_size: usize,
        start_address: unsafe extern "system" fn(*mut c_void) -> u32,
        parameter: *mut c_void,
        creation_flags: u32,
        thread_id: *mut u32,
    ) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "psapi")]
unsafe extern "system" {
    fn GetModuleInformation(
        process: *mut c_void,
        module: *mut c_void,
        module_info: *mut ModuleInfo,
        cb: u32,
    ) -> i32;
}

#[cfg(windows)]
#[repr(C)]
struct ProbeThreadContext {
    mod_path: Option<CString>,
}

fn mod_path_from_ptr(mod_path: *const c_char) -> Option<PathBuf> {
    if mod_path.is_null() {
        return None;
    }

    let path = unsafe { CStr::from_ptr(mod_path) };
    if path.to_bytes().is_empty() {
        return None;
    }

    Some(PathBuf::from(path.to_string_lossy().as_ref()))
}

fn log_path(mod_path: *const c_char) -> PathBuf {
    let mut path = mod_path_from_ptr(mod_path).unwrap_or_else(|| PathBuf::from("."));
    path.push("ai_probe.log");
    path
}

fn c_string_ptr_for_log(value: *const c_char) -> String {
    if value.is_null() {
        return "<null>".to_owned();
    }

    let value = unsafe { CStr::from_ptr(value) };
    if value.to_bytes().is_empty() {
        return "<empty>".to_owned();
    }

    value.to_string_lossy().into_owned()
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

        return format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            now.year, now.month, now.day, now.hour, now.minute, now.second, now.milliseconds
        );
    }

    #[cfg(not(windows))]
    {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);

        format!("unix_ms={timestamp_ms}")
    }
}

fn append_log_line(mod_path: *const c_char, line: &str) {
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(mod_path))
    {
        let _ = file.write_all(line.as_bytes());
        let _ = file.write_all(b"\r\n");
        let _ = file.flush();
    }
}

fn append_log(mod_path: *const c_char, event: &str) {
    let timestamp = human_timestamp();
    let path_text = c_string_ptr_for_log(mod_path);
    append_log_line(mod_path, &format!("{timestamp} {event} mod_path={path_text}"));
}

#[cfg(windows)]
fn win_string_from_buffer(buffer: &[c_char], len: u32) -> String {
    if len == 0 {
        return "<unavailable>".to_owned();
    }

    let usable_len = usize::min(len as usize, buffer.len());
    let bytes = &buffer[..usable_len];
    let bytes = unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast::<u8>(), bytes.len()) };
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
fn current_directory() -> String {
    let mut buffer = [0 as c_char; MAX_PATH];
    let len = unsafe { GetCurrentDirectoryA(buffer.len() as u32, buffer.as_mut_ptr()) };
    win_string_from_buffer(&buffer, len)
}

#[cfg(windows)]
fn module_path(module: *mut c_void) -> String {
    let mut buffer = [0 as c_char; MAX_PATH];
    let len = unsafe { GetModuleFileNameA(module, buffer.as_mut_ptr(), buffer.len() as u32) };
    win_string_from_buffer(&buffer, len)
}

#[cfg(windows)]
fn module_info(module: *mut c_void) -> Option<ModuleInfo> {
    if module.is_null() {
        return None;
    }

    let mut info = ModuleInfo {
        base_of_dll: std::ptr::null_mut(),
        size_of_image: 0,
        entry_point: std::ptr::null_mut(),
    };

    let ok = unsafe {
        GetModuleInformation(
            GetCurrentProcess(),
            module,
            &mut info,
            std::mem::size_of::<ModuleInfo>() as u32,
        )
    };

    if ok == 0 { None } else { Some(info) }
}

#[cfg(windows)]
fn log_module(mod_path: *const c_char, label: &str, module_name: Option<&'static [u8]>) {
    let module = unsafe {
        match module_name {
            Some(name) => GetModuleHandleA(name.as_ptr().cast()),
            None => GetModuleHandleA(std::ptr::null()),
        }
    };

    if module.is_null() {
        append_log_line(mod_path, &format!("module {label}: <not loaded>"));
        return;
    }

    let path = module_path(module);
    if let Some(info) = module_info(module) {
        append_log_line(
            mod_path,
            &format!(
                "module {label}: handle={module:p} base={:p} size=0x{:X} entry={:p} path={path}",
                info.base_of_dll, info.size_of_image, info.entry_point
            ),
        );
    } else {
        append_log_line(
            mod_path,
            &format!("module {label}: handle={module:p} path={path} info=<unavailable>"),
        );
    }
}

#[cfg(windows)]
fn module_label_for_address(address: usize) -> String {
    let modules: &[(&str, Option<&'static [u8]>)] = &[
        ("game.exe", None),
        ("addon.dll", Some(b"addon.dll\0")),
        ("ai_probe_plugin.dll", Some(b"ai_probe_plugin.dll\0")),
    ];

    for (label, module_name) in modules.iter().copied() {
        let module = unsafe {
            match module_name {
                Some(name) => GetModuleHandleA(name.as_ptr().cast()),
                None => GetModuleHandleA(std::ptr::null()),
            }
        };

        let Some(info) = module_info(module) else {
            continue;
        };

        let base = info.base_of_dll as usize;
        let end = base.saturating_add(info.size_of_image as usize);
        if address >= base && address < end {
            return format!("{label}+0x{:X}", address - base);
        }
    }

    "<unknown-module>".to_owned()
}

#[cfg(windows)]
fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len().saturating_mul(3).saturating_sub(1));

    for (index, byte) in bytes.iter().copied().enumerate() {
        if index != 0 {
            out.push(' ');
        }
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }

    out
}

#[cfg(windows)]
fn rel32_target(address: usize, bytes: &[u8]) -> Option<(char, usize, String)> {
    let opcode = *bytes.first()?;
    if opcode != 0xE8 && opcode != 0xE9 {
        return None;
    }
    if bytes.len() < 5 {
        return None;
    }

    let displacement = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
    let target = address.wrapping_add(5).wrapping_add_signed(displacement as isize);
    let kind = if opcode == 0xE8 { 'C' } else { 'J' };
    Some((kind, target, module_label_for_address(target)))
}

#[cfg(windows)]
fn log_code_probe(mod_path: *const c_char, phase: &str, label: &str, address: usize, len: usize) {
    let Some(process_info) = module_info(unsafe { GetModuleHandleA(std::ptr::null()) }) else {
        append_log_line(
            mod_path,
            &format!("code_probe {phase} {label}: skipped module_info_unavailable"),
        );
        return;
    };

    let base = process_info.base_of_dll as usize;
    let end = base.saturating_add(process_info.size_of_image as usize);
    let Some(read_end) = address.checked_add(len) else {
        append_log_line(
            mod_path,
            &format!("code_probe {phase} {label}: skipped address_overflow addr=0x{address:08X} len={len}"),
        );
        return;
    };

    if address < base || read_end > end {
        append_log_line(
            mod_path,
            &format!(
                "code_probe {phase} {label}: skipped outside_module addr=0x{address:08X} len={len} module=0x{base:08X}..0x{end:08X}"
            ),
        );
        return;
    }

    let bytes = unsafe { std::slice::from_raw_parts(address as *const u8, len) };
    let mut line = format!(
        "code_probe {phase} {label}: addr=0x{address:08X} len={len} bytes={}",
        bytes_to_hex(bytes)
    );
    if let Some((kind, target, target_label)) = rel32_target(address, bytes) {
        line.push_str(&format!(
            " rel32={kind}MP target=0x{target:08X} target_label={target_label}"
        ));
    }
    append_log_line(mod_path, &line);
}

#[cfg(windows)]
fn log_code_probes(mod_path: *const c_char, phase: &str) {
    append_log_line(mod_path, &format!("code_probes {phase} begin"));
    for (label, address, len) in CODE_PROBES.iter().copied() {
        log_code_probe(mod_path, phase, label, address, len);
    }
    append_log_line(mod_path, &format!("code_probes {phase} end"));
}

#[cfg(not(windows))]
fn log_code_probes(mod_path: *const c_char, phase: &str) {
    append_log_line(
        mod_path,
        &format!("code_probes {phase} unavailable on non-Windows target"),
    );
}

#[cfg(windows)]
unsafe extern "system" fn delayed_probe_thread(parameter: *mut c_void) -> u32 {
    let context = unsafe { Box::from_raw(parameter.cast::<ProbeThreadContext>()) };
    let mod_path = context
        .mod_path
        .as_ref()
        .map_or(std::ptr::null(), |value| value.as_ptr());

    unsafe {
        Sleep(5_000);
    }
    append_log_line(mod_path, "delayed_probe after_5s begin");
    log_process_diagnostics(mod_path);
    log_code_probes(mod_path, "after_5s");
    append_log_line(mod_path, "delayed_probe after_5s end");

    unsafe {
        Sleep(15_000);
    }
    append_log_line(mod_path, "delayed_probe after_20s begin");
    log_process_diagnostics(mod_path);
    log_code_probes(mod_path, "after_20s");
    append_log_line(mod_path, "delayed_probe after_20s end");

    unsafe {
        Sleep(20_000);
    }
    append_log_line(mod_path, "delayed_probe after_40s begin");
    log_process_diagnostics(mod_path);
    log_code_probes(mod_path, "after_40s");
    append_log_line(mod_path, "delayed_probe after_40s end");
    0
}

#[cfg(windows)]
fn start_delayed_probe_thread(mod_path: *const c_char) {
    if RESAMPLE_THREAD_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    let owned = if mod_path.is_null() {
        None
    } else {
        let bytes = unsafe { CStr::from_ptr(mod_path) }.to_bytes().to_vec();
        CString::new(bytes).ok()
    };

    let context = Box::new(ProbeThreadContext { mod_path: owned });
    let parameter = Box::into_raw(context).cast::<c_void>();
    let handle = unsafe {
        CreateThread(
            std::ptr::null(),
            0,
            delayed_probe_thread,
            parameter,
            0,
            std::ptr::null_mut(),
        )
    };

    if handle.is_null() {
        RESAMPLE_THREAD_STARTED.store(false, Ordering::SeqCst);
        append_log_line(mod_path, "failed to start delayed_probe thread");
        unsafe {
            drop(Box::from_raw(parameter.cast::<ProbeThreadContext>()));
        }
        return;
    }

    unsafe {
        CloseHandle(handle);
    }
}

#[cfg(not(windows))]
fn start_delayed_probe_thread(_mod_path: *const c_char) {}

#[cfg(windows)]
fn log_process_diagnostics(mod_path: *const c_char) {
    append_log_line(mod_path, "diagnostics begin");
    append_log_line(mod_path, &format!("pid={}", unsafe { GetCurrentProcessId() }));
    append_log_line(mod_path, &format!("current_directory={}", current_directory()));
    log_module(mod_path, "process", None);
    log_module(mod_path, "game.exe", Some(b"game.exe\0"));
    log_module(mod_path, "addon.dll", Some(b"addon.dll\0"));
    log_module(mod_path, "ai_probe_plugin.dll", Some(b"ai_probe_plugin.dll\0"));
    append_log_line(mod_path, "diagnostics end");
}

#[cfg(not(windows))]
fn log_process_diagnostics(mod_path: *const c_char) {
    append_log_line(mod_path, "diagnostics unavailable on non-Windows target");
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn EntryBeforePatch(mod_path: *const c_char) -> c_int {
    append_log(mod_path, "EntryBeforePatch");
    log_code_probes(mod_path, "before_addon_patches");
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn EntryAfterPatch(mod_path: *const c_char) -> c_int {
    append_log(mod_path, "EntryAfterPatch");
    log_process_diagnostics(mod_path);
    log_code_probes(mod_path, "after_addon_patches");
    start_delayed_probe_thread(mod_path);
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
