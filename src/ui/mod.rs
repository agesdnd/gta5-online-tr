mod dialogs;
mod panel;
mod tray;

pub use dialogs::{
    open_api_settings, open_glossary_editor, open_history_window, open_notes_window,
    open_session_window, open_visual_settings,
};
pub use panel::{open_control_panel, open_heist_window, open_quick_chat};
pub use tray::TrayController;

use crate::audio::DubEngine;
use crate::config::{
    atomic_write_text, build_bug_report_zip, effective_hotkey_char, is_run_at_startup,
    restore_settings_zip, set_run_at_startup, target_lang_name, AppConfig, AppProfile, CaptureMode,
    DubMode, EngineMode, FontScale, HotkeyModifier, SubtitleTheme, TargetGame, UiLang,
    FONT_FAMILIES, HOTKEY_KEYS, TARGET_LANGS, ZONE_KEYS,
};
use crate::mod_switcher::{
    create_desktop_shortcuts, inspect_status, switch_to_online, switch_to_story, GameModeStatus,
};
use crate::overlay::{OverlayManager, ZONE_SPECS};
use crate::snip::{edit_all_zones_interactive, select_screen_region, show_snip_result_popup};
use crate::stream_out::StreamOutput;
use crate::tools::{
    calculate_heist, format_dollars, CooldownManager, HeistInput, SessionTracker,
    TranslationHistory, COOLDOWN_PRESETS,
};
use crate::translate::{TranslateRequest, Translator};
use crate::updater::{check_github_latest, is_newer, CURRENT_VERSION};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::Instant;
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, SetBkColor, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, FW_NORMAL, HBRUSH, HDC, HFONT,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, TBM_SETPOS, TBM_SETRANGEMAX,
    TBM_SETRANGEMIN,
};
const TBM_GETPOS: u32 = 0x0400; // Win32 WM_USER (CommCtrl.h TBM_GETPOS)
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT,
};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, GetWindowTextW, IsWindow, LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, TrackPopupMenu,
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON, ES_AUTOHSCROLL, ES_MULTILINE,
    ES_PASSWORD, ES_READONLY, IDI_APPLICATION, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_YESNO,
    MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SW_SHOW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_HOTKEY, WM_HSCROLL, WM_LBUTTONDBLCLK,
    WM_RBUTTONUP, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST,
    WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_APPLY_TRANSLATION: u32 = WM_APP + 2;
pub const WM_HIDE_ZONE: u32 = WM_APP + 3;
pub const WM_HIDE_ALL: u32 = WM_APP + 4;
pub const WM_SHOW_BALLOON: u32 = WM_APP + 5;
pub const WM_REQUEST_EXIT: u32 = WM_APP + 6;
pub const WM_APPLY_VISUALS: u32 = WM_APP + 7;
pub const WM_RELOAD_HOTKEYS: u32 = WM_APP + 8;

/// Poison-safe mutex lock helper (never panics even if another thread panicked while holding the lock).
pub fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// UI-thread-only reference-counted dialog context slot (`Rc<T>` behind an `AtomicPtr<T>`).
///
/// SAFETY INVARIANT: All methods (`set`, `get`, `take`) MUST be called exclusively from the
/// single Win32 UI message-loop thread. Because `get()` clones an `Rc<T>`, destroying the window
/// (`WM_CLOSE` -> `take()`) while a `WM_COMMAND` handler is still on the stack never frees the
/// context prematurely (eliminating re-entrant use-after-free).
pub(super) struct CtxSlot<T>(AtomicPtr<T>);

unsafe impl<T> Sync for CtxSlot<T> {}

impl<T> CtxSlot<T> {
    pub(super) const fn new() -> Self {
        Self(AtomicPtr::new(std::ptr::null_mut()))
    }

    pub(super) fn set(&self, val: T) {
        let raw = Rc::into_raw(Rc::new(val)) as *mut T;
        let prev = self.0.swap(raw, Ordering::SeqCst);
        if !prev.is_null() {
            unsafe {
                drop(Rc::from_raw(prev as *const T));
            }
        }
    }

    pub(super) fn get(&self) -> Option<Rc<T>> {
        let ptr = self.0.load(Ordering::SeqCst) as *const T;
        if ptr.is_null() {
            return None;
        }
        unsafe {
            Rc::increment_strong_count(ptr);
            Some(Rc::from_raw(ptr))
        }
    }

    pub(super) fn take(&self) {
        let prev = self.0.swap(std::ptr::null_mut(), Ordering::SeqCst);
        if !prev.is_null() {
            unsafe {
                drop(Rc::from_raw(prev as *const T));
            }
        }
    }
}

static UPDATE_CHECK_BUSY: AtomicBool = AtomicBool::new(false);
static API_TEST_BUSY: AtomicBool = AtomicBool::new(false);

// Global Hotkeys (Ctrl+Alt+...)
pub const HK_PAUSE: i32 = 1;
pub const HK_EXIT: i32 = 2;
pub const HK_HISTORY: i32 = 3;
pub const HK_QUICKCHAT: i32 = 4;
pub const HK_DUB: i32 = 5;
pub const HK_PANEL: i32 = 6;
pub const HK_HEIST: i32 = 7;
pub const HK_REGION: i32 = 8;
pub const HK_SNIP: i32 = 9;

// Menu Command IDs
pub(crate) const CMD_PANEL: usize = 1001;
pub(crate) const CMD_QUICKCHAT: usize = 1002;
const CMD_HEIST: usize = 1003;
const CMD_HISTORY: usize = 1004;
const CMD_DIAG: usize = 1005;
const CMD_WIREFRAME: usize = 1006;
const CMD_TEST: usize = 1007;
pub(crate) const CMD_PAUSE: usize = 1008;
const CMD_EXIT: usize = 1009;
pub(crate) const CMD_SNIP: usize = 1010;
const CMD_SETUP_WIZARD: usize = 1011;
const CMD_CHECK_UPDATE: usize = 1012;
const CMD_STARTUP_TOGGLE: usize = 1013;
const CMD_BUG_REPORT: usize = 1014;
const CMD_VISUAL_SETTINGS: usize = 1015;
const CMD_STREAM_OUTPUT: usize = 1016;
const CMD_OPEN_STREAM_DIR: usize = 1017;
const CMD_GAMEPAD_TOGGLE: usize = 1018;
const CMD_OPEN_LOGS: usize = 1019;

pub(crate) const CMD_DUB_TOGGLE: usize = 1020;
const CMD_DUB_LOCAL: usize = 1021;
const CMD_DUB_PIPER: usize = 1022;
const CMD_DUB_NEURAL: usize = 1023;
const CMD_DUB_DUCK: usize = 1024;
const CMD_DUB_SKIP_OBJ: usize = 1025;
const CMD_DUB_TEST: usize = 1026;

const CMD_ZONE_BASE: usize = 1040; // +0..4
const CMD_PICK_ZONE_BASE: usize = 1045; // +0..4
const CMD_RESET_MONITOR: usize = 1055;

const CMD_ENG_AUTO: usize = 1050;
const CMD_ENG_ONLINE: usize = 1051;
const CMD_ENG_OLLAMA: usize = 1052;
const CMD_ENG_OLLAMA_ONLY: usize = 1053;
const CMD_EDIT_ZONES: usize = 1054;
const CMD_API_SETTINGS: usize = 1056;
const CMD_GLOSSARY: usize = 1057;
const CMD_NOTES: usize = 1058;
const CMD_SESSION: usize = 1059;

const CMD_FONT_S: usize = 1060;
const CMD_FONT_M: usize = 1061;
const CMD_FONT_L: usize = 1062;
const CMD_COVER: usize = 1063;
const CMD_ALTTAB: usize = 1064;
const CMD_AUTOEXIT: usize = 1065;
const CMD_HUDBOX: usize = 1066;
const CMD_UPSCALE: usize = 1067;
const CMD_HIGHC: usize = 1068;
const CMD_CINEMATIC: usize = 1069;
const CMD_CAP_AUTO: usize = 1070;
const CMD_CAP_DXGI: usize = 1071;
const CMD_CAP_GDI: usize = 1072;
const CMD_MASK_PLAYERS: usize = 1073;
const CMD_THEME_WHITE: usize = 1074;
const CMD_THEME_YELLOW: usize = 1075;
const CMD_THEME_HC: usize = 1076;
const CMD_HK_CTRL_ALT: usize = 1077;
const CMD_HK_CTRL_SHIFT: usize = 1078;
const CMD_HK_ALT_SHIFT: usize = 1079;

const CMD_MOD_STATUS: usize = 1080;
const CMD_MOD_ONLINE: usize = 1081;
const CMD_MOD_STORY: usize = 1082;
const CMD_CREATE_SHORTCUTS: usize = 1083;
const CMD_DYNAMIC_HOLD: usize = 1084;
const CMD_BACKUP_ZIP: usize = 1085;
const CMD_RESTORE_ZIP: usize = 1086;
const CMD_UILANG_TR: usize = 1087;
const CMD_UILANG_EN: usize = 1088;
const CMD_TWO_LINE_SUB: usize = 1089;
const CMD_PROF_STORY: usize = 1090;
const CMD_PROF_ONLINE: usize = 1091;
const CMD_PROF_PRIVACY: usize = 1092;
const CMD_GAME_GTA5: usize = 1093;
const CMD_GAME_RDR2: usize = 1094;
const CMD_GAME_ANY: usize = 1095;
const CMD_DUAL_PASS_OCR: usize = 1096;
const CMD_CLIPBOARD_WATCH: usize = 1097;
const CMD_TRACK_WINDOW: usize = 1098;
const CMD_STT_TOGGLE: usize = 1099;

const CMD_LANG_BASE: usize = 1100; // +0..TARGET_LANGS.len()
const CMD_FONT_FACE_BASE: usize = 1120; // +0..FONT_FAMILIES.len()
const CMD_HK_TOGGLE_BASE: usize = 1140; // +0..HOTKEY_KEYS.len()
const CMD_SRC_OCR_BASE: usize = 1160; // +0..installed OCR langs
const CMD_LANGPACK_BASE: usize = 1180; // +0..16 community lang/*.json packs

static LAST_CLIP_WRITTEN_SEQ: AtomicU32 = AtomicU32::new(0);

pub fn last_clipboard_written_seq() -> u32 {
    LAST_CLIP_WRITTEN_SEQ.load(Ordering::SeqCst)
}

pub fn get_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let res = (|| {
            let h = GetClipboardData(13u32).ok()?;
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while len < 4096 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0));
            Some(s)
        })();
        let _ = CloseClipboard();
        res
    }
}

fn pick_json_file_dialog(owner: HWND, save: bool) -> Option<PathBuf> {
    let mut file_buf = vec![0u16; 520];
    if save {
        for (i, u) in "sozluk_paketi.json".encode_utf16().enumerate() {
            file_buf[i] = u;
        }
    }
    let filter: Vec<u16> = "JSON Sözlük (*.json)\0*.json\0Tüm Dosyalar (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = HSTRING::from(if save {
        "Sözlük Paketini Dışa Aktar (.json)"
    } else {
        "Topluluk Sözlüğü Seç & Birleştir (.json)"
    });
    let def_ext = HSTRING::from("json");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: if save {
            OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT
        } else {
            OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST
        },
        ..Default::default()
    };
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn).as_bool()
        } else {
            GetOpenFileNameW(&mut ofn).as_bool()
        }
    };
    if !ok {
        return None;
    }
    let nul = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..nul]);
    if path_str.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

static LANG_PACK: OnceLock<RwLock<HashMap<String, &'static str>>> = OnceLock::new();

fn lang_pack_store() -> &'static RwLock<HashMap<String, &'static str>> {
    LANG_PACK.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Loads a community UI language pack from `<base_dir>/lang/<code>.json` (English -> translated).
pub fn load_ui_lang_pack(base_dir: &Path, code: &str) -> bool {
    let clean = code.trim().trim_end_matches(".json");
    if clean.is_empty() || clean.contains(['/', '\\', '.']) {
        return false;
    }
    let path = base_dir.join("lang").join(format!("{clean}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<HashMap<String, String>>(&raw) else {
        return false;
    };
    let mut map: HashMap<String, &'static str> = HashMap::with_capacity(parsed.len());
    for (k, v) in parsed {
        let vt = v.trim();
        if !k.is_empty() && !vt.is_empty() {
            let leaked: &'static str = Box::leak(vt.to_string().into_boxed_str());
            map.insert(k, leaked);
        }
    }
    if let Ok(mut guard) = lang_pack_store().write() {
        *guard = map;
        return true;
    }
    false
}

/// Lists available community language pack codes (`lang/*.json`, excluding `template.json`).
pub fn list_ui_lang_packs(base_dir: &Path) -> Vec<String> {
    let dir = base_dir.join("lang");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut packs: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                return None;
            }
            let stem = p.file_stem()?.to_str()?.to_string();
            if stem.eq_ignore_ascii_case("template") {
                None
            } else {
                Some(stem)
            }
        })
        .collect();
    packs.sort();
    packs.truncate(16);
    packs
}

fn t(lang: UiLang, tr_s: &'static str, en_s: &'static str) -> &'static str {
    match lang {
        UiLang::Tr => tr_s,
        UiLang::En => en_s,
        UiLang::Pack => lang_pack_store()
            .read()
            .ok()
            .and_then(|g| g.get(en_s).copied())
            .unwrap_or(en_s),
    }
}

fn ui_lang(state: &SharedState) -> UiLang {
    lock_safe(&state.config).ui_lang
}

fn modifier_bits(m: HotkeyModifier) -> HOT_KEY_MODIFIERS {
    match m {
        HotkeyModifier::CtrlAlt => HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0),
        HotkeyModifier::CtrlShift => HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_SHIFT.0),
        HotkeyModifier::AltShift => HOT_KEY_MODIFIERS(MOD_ALT.0 | MOD_SHIFT.0),
    }
}

fn pick_zip_file_dialog(owner: HWND) -> Option<PathBuf> {
    let mut file_buf = vec![0u16; 520];
    let filter: Vec<u16> = "ZIP Yedek (*.zip)\0*.zip\0Tüm Dosyalar (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = HSTRING::from("Ayar Yedeği (.zip) Seç");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let nul = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..nul]);
    if path_str.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

pub struct SharedState {
    pub base_dir: PathBuf,
    pub tray_hwnd: AtomicIsize,
    pub config: Mutex<AppConfig>,
    pub paused: Mutex<bool>,
    pub ocr_lang: String,
    pub ocr_is_english: bool,
    pub last_ocr_ms: Mutex<u128>,
    pub last_stt_status: Mutex<String>,
    pub subtitle_show_seq: AtomicU64,
    pub voice_hide_at: Mutex<Option<(Instant, u64)>>,
    pub capture_backend: Mutex<String>,
    pub exclusive_fullscreen_active: AtomicBool,
    pub exclusive_fullscreen_warned: AtomicBool,
    pub scanner_restarts: AtomicU32,
    pub translator: Translator,
    pub dub: DubEngine,
    pub history: Mutex<TranslationHistory>,
    pub cooldowns: Mutex<CooldownManager>,
    pub session: Mutex<SessionTracker>,
    pub stream_out: Mutex<StreamOutput>,
    pub pending_ui_events: Mutex<Vec<UiEvent>>,
}

pub enum UiEvent {
    ShowZone {
        key: String,
        text: String,
        speaker_rgb: Option<u32>,
    },
    HideZone {
        key: String,
    },
    HideAll,
    Balloon {
        title: String,
        body: String,
    },
}

pub fn set_clipboard_text(text: &str) -> bool {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * 2;
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(hmem);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, bytes);
                let _ = GlobalUnlock(hmem);
                let _ = SetClipboardData(13u32, windows::Win32::Foundation::HANDLE(hmem.0));
                let _ = CloseClipboard();
                LAST_CLIP_WRITTEN_SEQ.store(GetClipboardSequenceNumber(), Ordering::SeqCst);
                return true;
            }
        }
        let _ = CloseClipboard();
        false
    }
}

pub fn open_url(url: &str) {
    let op = HSTRING::from("open");
    let target = HSTRING::from(url);
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );
    }
}

pub fn enable_dark_titlebar(hwnd: HWND) {
    let val: i32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &val as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub fn show_info_box(title: &str, body: &str, is_error: bool) {
    let t = HSTRING::from(title);
    let b = HSTRING::from(body);
    unsafe {
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_OK
                | if is_error {
                    MB_ICONERROR
                } else {
                    MB_ICONINFORMATION
                },
        );
    }
}

pub fn load_app_icon() -> windows::Win32::UI::WindowsAndMessaging::HICON {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        // Win32 MAKEINTRESOURCEW(1): embedded icon resource ID 1 from assets/app.rc
        LoadIconW(hinst, PCWSTR(std::ptr::without_provenance(1)))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default()
    }
}

pub fn run_setup_wizard(state: &SharedState) {
    let lang = ui_lang(state);
    let piper_dir = state.base_dir.join("piper_models");
    let piper_count = std::fs::read_dir(&piper_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("onnx"))
                .count()
        })
        .unwrap_or(0);
    let ollama_ok = state.translator.is_ollama_likely_online();
    let backend = lock_safe(&state.capture_backend).clone();
    let startup = is_run_at_startup();

    let body = if matches!(lang, UiLang::En) {
        format!(
            "=== SETUP & SYSTEM CHECK (v{CURRENT_VERSION}) ===\n\n\
             1. Windows OCR (en-US) : {} ({})\n\
             2. Screen Capture      : {backend}\n\
             3. Piper Local AI TTS  : {} model(s) installed (optional)\n\
             4. Ollama Local AI     : {} (optional, 0 VRAM)\n\
             5. Windows Startup     : {}\n\n\
             TIP: If the en-US OCR pack is missing, click 'Yes' to open\n\
             Windows Language Settings and install English (United States).",
            if state.ocr_is_english {
                "INSTALLED ✓"
            } else {
                "MISSING (Recommended)"
            },
            state.ocr_lang,
            piper_count,
            if ollama_ok { "READY ✓" } else { "Offline" },
            if startup { "Enabled" } else { "Disabled" }
        )
    } else {
        format!(
            "=== KURULUM & SİSTEM KONTROLÜ (v{CURRENT_VERSION}) ===\n\n\
             1. Windows OCR (en-US) : {} ({})\n\
             2. Ekran Yakalama      : {backend}\n\
             3. Piper Yerel AI Ses  : {} model yüklü (opsiyonel)\n\
             4. Ollama Yerel AI     : {} (opsiyonel, 0 VRAM)\n\
             5. Windows Başlangıç   : {}\n\n\
             İPUCU: en-US OCR paketi kurulu değilse 'Evet'e tıklayarak\n\
             Windows Dil Ayarlarını açabilirsiniz (İngilizce ABD ekleyin).",
            if state.ocr_is_english {
                "KURULU ✓"
            } else {
                "EKSİK (Önerilir)"
            },
            state.ocr_lang,
            piper_count,
            if ollama_ok { "HAZIR ✓" } else { "Kapalı" },
            if startup { "Açık" } else { "Kapalı" }
        )
    };
    let title = HSTRING::from(t(
        lang,
        "GTA 5 Online TR — Kurulum Sihirbazı",
        "GTA 5 Online TR — Setup Wizard",
    ));
    let b = HSTRING::from(body);
    let res = unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(b.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNO | MB_ICONINFORMATION,
        )
    };
    if res.0 == 6 {
        open_url("ms-settings:regionlanguage");
    }
}

fn dialog_font() -> HFONT {
    static FONT: once_cell::sync::Lazy<isize> = once_cell::sync::Lazy::new(|| unsafe {
        let face = HSTRING::from("Segoe UI");
        CreateFontW(
            -15,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
        .0 as isize
    });
    HFONT(*FONT as *mut _)
}

fn dialog_dark_brush() -> HBRUSH {
    static BRUSH: once_cell::sync::Lazy<isize> =
        once_cell::sync::Lazy::new(|| unsafe { CreateSolidBrush(COLORREF(0x001B1818)).0 as isize });
    HBRUSH(*BRUSH as *mut _)
}

unsafe fn apply_dialog_font(ctrl: HWND) {
    SendMessageW(
        ctrl,
        WM_SETFONT,
        WPARAM(dialog_font().0 as usize),
        LPARAM(1),
    );
}

unsafe fn handle_dark_ctlcolor(wparam: WPARAM) -> LRESULT {
    let hdc = HDC(wparam.0 as *mut _);
    SetTextColor(hdc, COLORREF(0x00F5F4F4));
    SetBkColor(hdc, COLORREF(0x001B1818));
    LRESULT(dialog_dark_brush().0 as isize)
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn create_edit_box(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    initial: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> HWND {
    let wi = HSTRING::from(initial);
    let ctrl = CreateWindowExW(
        Default::default(),
        w!("EDIT"),
        PCWSTR(wi.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_BORDER
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        x,
        y,
        w,
        h,
        parent,
        None,
        hinst,
        None,
    )
    .unwrap_or_default();
    apply_dialog_font(ctrl);
    ctrl
}

pub(super) unsafe fn read_edit_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 1024];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn create_label(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    let wt = HSTRING::from(text);
    if let Ok(lbl) = CreateWindowExW(
        Default::default(),
        w!("STATIC"),
        PCWSTR(wt.as_ptr()),
        WS_CHILD | WS_VISIBLE,
        x,
        y,
        w,
        h,
        parent,
        None,
        hinst,
        None,
    ) {
        apply_dialog_font(lbl);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn create_button(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    id: usize,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    let wt = HSTRING::from(text);
    if let Ok(b) = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        PCWSTR(wt.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
        x,
        y,
        w,
        h,
        parent,
        windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _),
        hinst,
        None,
    ) {
        apply_dialog_font(b);
    }
}
